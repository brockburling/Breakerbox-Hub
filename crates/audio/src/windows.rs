//! Windows' own list of sound devices.

use crate::{Flow, Level};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ};

/// One program's sound on one device.
pub struct Session {
    pub process: u32,
    /// The program's file, as Windows writes it (`\Device\HarddiskVolume3\...`).
    pub file: Option<String>,
    meter: windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation,
    control: windows::Win32::Media::Audio::IAudioSessionControl2,
}

impl Session {
    /// Whether it has sound open and running right now, silent or not. A read.
    pub fn active(&self) -> bool {
        // SAFETY: a plain call into Windows on something it gave us.
        unsafe { self.control.GetState().is_ok_and(|state| state == windows::Win32::Media::Audio::AudioSessionStateActive) }
    }

    /// How loud it is right now, 0 to 1. A read.
    pub fn loud(&self) -> f32 {
        // SAFETY: a plain call into Windows on something it gave us.
        unsafe { self.meter.GetPeakValue().unwrap_or(0.0) }
    }
}

/// One device's level, as Windows' own mixer shows it.
pub struct Meter(windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation);

impl Meter {
    /// How loud what plays on it is right now, 0 to 1. A read.
    pub fn loud(&self) -> f32 {
        // SAFETY: a plain call into Windows on something it gave us.
        unsafe { self.0.GetPeakValue().unwrap_or(0.0) }
    }
}

/// The program's file out of Windows' own name for a session:
/// "{device}|\Device\...\Game.exe%b{...}|1%b1234".
fn file_in(session: &str) -> Option<String> {
    let rest = session.split_once('|')?.1;
    let file = rest.split("%b").next()?;
    (file.starts_with('\\') && file.len() > 1).then(|| file.to_string())
}

pub struct Endpoint {
    pub name: String,
    /// Windows' own name for it, which stays the same.
    pub id: String,
    pub flow: Flow,
    /// Whether it is the one Windows uses unless a program picks another.
    pub default: bool,
    device: IMMDevice,
}

fn said(what: &str, err: windows::core::Error) -> String {
    format!("{what}: {}", err.message())
}

/// Windows' own name for a device. The text is Windows' to lend and ours
/// to give back: these lists are asked for every two seconds for days on end.
fn id_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: a plain call into Windows; the text it hands over ends in a
    // zero, is copied, and is then freed once, the way Windows says to.
    unsafe {
        let text = device.GetId().ok()?;
        let copied = text.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(text.0 as *const _));
        copied
    }
}

impl Endpoint {
    /// Gives the device the name Windows shows first for it ("Speakers"
    /// in "Speakers (Game)"), the way "Rename" in Windows' sound
    /// settings does. Needs Windows' permission.
    /// Whether Windows may put its own effects on this device ("Audio
    /// enhancements" in its settings: Voice Clarity on a microphone).
    /// `None` where Windows doesn't say, which means it may.
    pub fn windows_effects(&self) -> Option<bool> {
        use windows::Win32::Media::Audio::PKEY_AudioEndpoint_Disable_SysFx;
        use windows::Win32::System::Com::STGM_READ;
        // SAFETY: plain calls into Windows on a device it gave us; the value is a number.
        unsafe {
            let store = self.device.OpenPropertyStore(STGM_READ).ok()?;
            let value = store.GetValue(&PKEY_AudioEndpoint_Disable_SysFx).ok()?;
            let inner = &value.Anonymous.Anonymous;
            (inner.vt == windows::Win32::System::Variant::VT_UI4).then(|| inner.Anonymous.ulVal == 0)
        }
    }

    /// Tells Windows to keep its own effects off this device, so that
    /// what Breakerbox sends is what programs get. Windows keeps the
    /// setting; it needs Windows' permission, like a new name.
    pub fn windows_effects_off(&self) -> Result<(), String> {
        use windows::Win32::Media::Audio::PKEY_AudioEndpoint_Disable_SysFx;
        use windows::Win32::System::Com::STGM_READWRITE;
        use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
        use windows::Win32::System::Variant::VT_UI4;
        let value = std::mem::ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_UI4, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { ulVal: 1 } }) },
        });
        // SAFETY: plain calls into Windows on a device it gave us; the value is a number.
        unsafe {
            let store = self.device.OpenPropertyStore(STGM_READWRITE).map_err(|err| said("the device's settings couldn't be opened for changing", err))?;
            store.SetValue(&PKEY_AudioEndpoint_Disable_SysFx, &*value).map_err(|err| said("Windows' effects couldn't be switched off", err))?;
            store.Commit().map_err(|err| said("the setting couldn't be kept", err))
        }
    }

    /// The first part of its name as Windows shows it ("Mic In" in
    /// "Mic In (Elgato Wave:3)"): what `rename` changes.
    pub fn own_name(&self) -> Option<String> {
        use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_DeviceDesc;
        // SAFETY: a plain read from Windows on a device it gave us.
        unsafe { self.device.OpenPropertyStore(STGM_READ).and_then(|store| store.GetValue(&PKEY_Device_DeviceDesc)).ok().map(|value| value.to_string()).filter(|name| !name.is_empty()) }
    }

    /// The programs that have opened this device, by their number in
    /// Windows, and whether sound is flowing to or from each right now.
    pub fn listeners(&self) -> Result<Vec<(u32, bool)>, String> {
        use windows::Win32::Media::Audio::{AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2};
        use windows::core::Interface;
        let mut found: Vec<(u32, bool)> = Vec::new();
        // SAFETY: plain calls into Windows; every pointer handed over lives through its call.
        unsafe {
            let sessions = self.device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|manager| manager.GetSessionEnumerator()).map_err(|err| said("couldn't ask who uses the device", err))?;
            for place in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(place).and_then(|session| session.cast::<IAudioSessionControl2>()) else { continue };
                if let Ok(number) = session.GetProcessId() {
                    found.push((number, session.GetState().is_ok_and(|state| state == AudioSessionStateActive)));
                }
            }
        }
        Ok(found)
    }

    pub fn rename(&self, name: &str) -> Result<(), String> {
        use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_DeviceDesc;
        use windows::Win32::System::Com::STGM_READWRITE;
        use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
        use windows::Win32::System::Variant::VT_LPWSTR;
        let mut wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // Never cleared the usual way: the text is ours, not Windows' to free.
        let value = std::mem::ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_LPWSTR, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { pwszVal: windows::core::PWSTR(wide.as_mut_ptr()) } }),
            },
        });
        // SAFETY: plain calls into Windows on a device it gave us; `wide` outlives them.
        unsafe {
            let store = self.device.OpenPropertyStore(STGM_READWRITE).map_err(|err| said("the device's name couldn't be opened for changing", err))?;
            store.SetValue(&PKEY_Device_DeviceDesc, &*value).map_err(|err| said("the device's name couldn't be changed", err))?;
            store.Commit().map_err(|err| said("the device's new name couldn't be kept", err))
        }
    }
}

/// Every sound device that is switched on and plugged in.
pub fn endpoints() -> Result<Vec<Endpoint>, String> {
    // SAFETY: plain calls into Windows; every pointer handed over lives
    // through its call.
    unsafe {
        // Already set up on this thread is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| said("couldn't ask Windows for sound devices", err))?;
        let mut found = Vec::new();
        for (kind, flow) in [(eRender, Flow::Plays), (eCapture, Flow::Records)] {
            let list = all.EnumAudioEndpoints(kind, DEVICE_STATE_ACTIVE).map_err(|err| said("couldn't list sound devices", err))?;
            // None is a fine answer: a PC with nothing to play through.
            let usual = all.GetDefaultAudioEndpoint(kind, eConsole).ok().and_then(|device| id_of(&device));
            for index in 0..list.GetCount().unwrap_or(0) {
                let Ok(device) = list.Item(index) else { continue };
                let id = id_of(&device).unwrap_or_default();
                let name = device.OpenPropertyStore(STGM_READ).and_then(|store| store.GetValue(&PKEY_Device_FriendlyName)).map(|value| value.to_string()).unwrap_or_default();
                let default = usual.as_deref() == Some(id.as_str());
                found.push(Endpoint { name, id, flow, default, device });
            }
        }
        Ok(found)
    }
}

impl Endpoint {
    /// Windows' own handle on the device, for the streams.
    pub(crate) fn device(&self) -> &IMMDevice {
        &self.device
    }

    /// Everything that plays on it: which program, where its file is and
    /// how loud it is, all from Windows' own list. No program is opened.
    pub fn sessions(&self) -> Result<Vec<Session>, String> {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2};
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::core::Interface;
        let mut found = Vec::new();
        // SAFETY: plain calls into Windows; the text it hands over is freed once copied.
        unsafe {
            let sessions = self.device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|manager| manager.GetSessionEnumerator()).map_err(|err| said("couldn't ask who uses the device", err))?;
            for place in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(place).and_then(|session| session.cast::<IAudioSessionControl2>()) else { continue };
                let (Ok(process), Ok(meter)) = (session.GetProcessId(), session.cast::<IAudioMeterInformation>()) else { continue };
                let file = session.GetSessionInstanceIdentifier().ok().and_then(|text| {
                    let copied = text.to_string().ok();
                    CoTaskMemFree(Some(text.0 as *const _));
                    copied.and_then(|text| file_in(&text))
                });
                found.push(Session { process, file, meter, control: session });
            }
        }
        Ok(found)
    }

    /// How loud the sound going through it is right now, 0 to 1, as
    /// Windows' own mixer shows it. A read.
    pub fn loud(&self) -> Result<f32, String> {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        // SAFETY: plain calls into Windows on a device it gave us.
        unsafe {
            let meter: IAudioMeterInformation = self.device.Activate(CLSCTX_ALL, None).map_err(|err| said("this device has no level to read", err))?;
            meter.GetPeakValue().map_err(|err| said("its level", err))
        }
    }

    /// Its level, kept open to be read many times a second.
    pub fn meter(&self) -> Option<Meter> {
        // SAFETY: a plain call into Windows on a device it gave us.
        unsafe { self.device.Activate(CLSCTX_ALL, None).ok().map(Meter) }
    }

    /// How loud it is set. A read.
    pub fn level(&self) -> Result<Level, String> {
        let (mut lowest_db, mut highest_db, mut step_db) = (0.0f32, 0.0f32, 0.0f32);
        // SAFETY: every pointer is to a local that outlives the call.
        unsafe {
            let volume: IAudioEndpointVolume = self.device.Activate(CLSCTX_ALL, None).map_err(|err| said("this device has no volume of its own", err))?;
            volume.GetVolumeRange(&mut lowest_db, &mut highest_db, &mut step_db).map_err(|err| said("its range", err))?;
            Ok(Level {
                lowest_db,
                highest_db,
                step_db,
                now_db: volume.GetMasterVolumeLevel().map_err(|err| said("its level", err))?,
                now: volume.GetMasterVolumeLevelScalar().map_err(|err| said("its level", err))?,
                muted: volume.GetMute().map_err(|err| said("whether it is muted", err))?.as_bool(),
            })
        }
    }

    /// Sets how loud it is, 0 to 1 as Windows' own slider has it.
    pub fn set_level(&self, level: f32) -> Result<(), String> {
        // SAFETY: plain calls with values.
        unsafe {
            let volume: IAudioEndpointVolume = self.device.Activate(CLSCTX_ALL, None).map_err(|err| said("this device has no volume of its own", err))?;
            volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()).map_err(|err| said("the device refused", err))
        }
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        // SAFETY: plain calls with values.
        unsafe {
            let volume: IAudioEndpointVolume = self.device.Activate(CLSCTX_ALL, None).map_err(|err| said("this device has no volume of its own", err))?;
            volume.SetMute(muted, std::ptr::null()).map_err(|err| said("the device refused", err))
        }
    }
}

/// The devices Windows uses unless a program picks another, by id: its
/// three choices in turn, for sounds in general, for music and films,
/// and for calls.
pub fn usual(flow: Flow) -> Result<[Option<String>; 3], String> {
    use windows::Win32::Media::Audio::{eCommunications, eMultimedia};
    let kind = match flow {
        Flow::Plays => eRender,
        Flow::Records => eCapture,
    };
    // SAFETY: plain calls into Windows.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| said("couldn't ask Windows for sound devices", err))?;
        // None is a fine answer: nothing of that kind is plugged in.
        Ok([eConsole, eMultimedia, eCommunications].map(|role| all.GetDefaultAudioEndpoint(kind, role).ok().and_then(|device| id_of(&device))))
    }
}

/// Makes the device with this id the usual one, for one of Windows'
/// three choices (0 sounds in general, 1 music and films, 2 calls).
///
/// Windows has no documented way for a program to do this. This is the
/// way its own Sound settings use (the "policy config" object), known
/// from open projects that switch sound devices (SoundSwitch,
/// AudioDeviceCmdlets): its layout has been the same since Windows 7,
/// but Microsoft promises nothing about it.
pub fn set_usual(id: &str, choice: usize) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR};
    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const ITS_WAY_IN: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    // "Set the usual device" is the eleventh call after the three every such object starts with.
    const SET_USUAL: usize = 13;
    if choice > 2 {
        return Err("There are only three choices.".to_string());
    }
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // SAFETY: the object is asked for by its own name and used as open
    // projects use it: a table of calls, of which the third releases it
    // and the fourteenth takes an id and a choice. `wide` ends in a zero
    // and lives through the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let policy: IUnknown = CoCreateInstance(&POLICY, None, CLSCTX_ALL).map_err(|err| said("Windows gave no way to set the usual device", err))?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        policy.query(&ITS_WAY_IN, &mut raw).ok().map_err(|err| said("Windows gave no way to set the usual device", err))?;
        if raw.is_null() {
            return Err("Windows gave no way to set the usual device.".to_string());
        }
        let table = *raw.cast::<*const [usize; SET_USUAL + 1]>();
        let set: unsafe extern "system" fn(*mut c_void, PCWSTR, u32) -> HRESULT = std::mem::transmute((*table)[SET_USUAL]);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute((*table)[2]);
        let done = set(raw, PCWSTR(wide.as_ptr()), choice as u32);
        release(raw);
        done.ok().map_err(|err| said("Windows wouldn't change the usual device", err))
    }
}

/// Has one running program play into the output with this id (as
/// `Endpoint::id` gives it) whenever it doesn't choose an output
/// itself; `None` gives the program back to Windows' usual output.
/// Windows remembers the choice for that program, as its own Volume
/// mixer page does.
///
/// Windows has no documented way for a program to do this. This is the
/// way its own Sound settings use (the "audio policy config" factory),
/// known from open projects (EarTrumpet, SoundSwitch): the layout used
/// here is the one from Windows 10 21H2 and Windows 11, and Microsoft
/// promises nothing about it.
pub fn set_program_output(process: u32, output: Option<&str>) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::Win32::System::WinRT::RoGetActivationFactory;
    use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface};
    const FACTORY: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
    // After the six calls every such object starts with come nineteen
    // others; then "set", "get" and "clear all".
    const SET: usize = 25;
    // Windows wants the id wrapped the way it names device interfaces.
    let id = output.map(|id| HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")));
    // SAFETY: the factory is asked for by its own name and number, and
    // used as the open projects use it: a table of calls, of which the
    // third releases it and the twenty-sixth takes a program's number,
    // the direction (0, playing), the choice (0 or 1) and the id as a
    // Windows string (none at all to clear). The strings live through
    // the calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let name = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        let mut raw: *mut c_void = std::ptr::null_mut();
        let factory: IUnknown = RoGetActivationFactory(&name).map_err(|err| said("Windows gave no way to choose a program's output", err))?;
        factory.query(&FACTORY, &mut raw).ok().map_err(|err| said("Windows gave no way to choose a program's output", err))?;
        if raw.is_null() {
            return Err("Windows gave no way to choose a program's output.".to_string());
        }
        let table = *raw.cast::<*const [usize; SET + 1]>();
        let set: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT = std::mem::transmute((*table)[SET]);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute((*table)[2]);
        let handle: *mut c_void = id.as_ref().map_or(std::ptr::null_mut(), |id| std::mem::transmute_copy(id));
        let mut done = Ok(());
        for choice in 0..2 {
            done = done.and(set(raw, process, 0, choice, handle).ok());
        }
        // The third choice is the one voice chat asks for ("communications").
        // Left on another device, a program that uses it would keep playing
        // there; a Windows that won't take it here is no failure.
        let _ = set(raw, process, 0, 2, handle);
        release(raw);
        done.map_err(|err| said("Windows wouldn't change that program's output", err))
    }
}

/// The output Windows has been told to use for one running program
/// (as `set_program_output` tells it), by the output's id; `None` when
/// the program follows Windows' usual output, or Windows won't say.
/// A read, through the same undocumented door as `set_program_output`.
pub fn program_output(process: u32) -> Option<String> {
    program_output_as(process, 0)
}

/// The same for the choice voice chat asks for ("communications"),
/// which Windows keeps apart from the usual one.
pub fn program_voice_output(process: u32) -> Option<String> {
    program_output_as(process, 2)
}

fn program_output_as(process: u32, choice: i32) -> Option<String> {
    use std::ffi::c_void;
    use windows::Win32::System::WinRT::RoGetActivationFactory;
    use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface};
    const FACTORY: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
    // The call after "set".
    const GET: usize = 26;
    // SAFETY: as in `set_program_output`; the twenty-seventh call takes a
    // program's number, the direction (0, playing), the choice (0) and a
    // place to put a Windows string, which is ours to free: it is taken
    // into an `HSTRING`, which frees it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let name = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
        let mut raw: *mut c_void = std::ptr::null_mut();
        let factory: IUnknown = RoGetActivationFactory(&name).ok()?;
        factory.query(&FACTORY, &mut raw).ok().ok()?;
        if raw.is_null() {
            return None;
        }
        let table = *raw.cast::<*const [usize; GET + 1]>();
        let get: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut *mut c_void) -> HRESULT = std::mem::transmute((*table)[GET]);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute((*table)[2]);
        let mut said: *mut c_void = std::ptr::null_mut();
        let done = get(raw, process, 0, choice, &mut said);
        release(raw);
        if done.is_err() || said.is_null() {
            return None;
        }
        let said: HSTRING = std::mem::transmute(said);
        // Wrapped as Windows names device interfaces: the id is the part between the marks.
        let whole = said.to_string_lossy();
        let id = whole.strip_prefix(r"\\?\SWD#MMDEVAPI#").and_then(|rest| rest.split('#').next()).unwrap_or(&whole).to_string();
        (!id.is_empty()).then_some(id)
    }
}

/// The programs that have sound open on any output right now: each
/// one's number in Windows and its file's name ("Discord.exe"). A read.
/// The names come from Windows' list of running programs, so no program
/// is opened to ask it: a game its anti-cheat guards is named like any
/// other (League of Legends was missing here, 2026-12-25, when each
/// program was opened for its name).
pub fn programs_playing() -> Result<Vec<(u32, String)>, String> {
    use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2};
    use windows::core::Interface;
    let mut numbers: Vec<u32> = Vec::new();
    // SAFETY: plain calls into Windows; every pointer handed over lives
    // through its call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| said("couldn't ask Windows for sound devices", err))?;
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|err| said("couldn't list sound devices", err))?;
        for index in 0..list.GetCount().unwrap_or(0) {
            // A device that won't say is passed over.
            let Ok(device) = list.Item(index) else { continue };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            for place in 0..sessions.GetCount().unwrap_or(0) {
                let number = sessions.GetSession(place).and_then(|session| session.cast::<IAudioSessionControl2>()).and_then(|session| session.GetProcessId());
                if let Ok(number) = number
                    && number != 0
                    && !numbers.contains(&number)
                {
                    numbers.push(number);
                }
            }
        }
    }
    let running = programs_running()?;
    Ok(numbers.into_iter().filter_map(|number| running.iter().find(|(has, _)| *has == number).cloned()).collect())
}

/// Goes through every program's sound on every output: its number in
/// Windows and the handle on its own volume there (the one Windows'
/// Volume mixer shows).
fn each_programs_volume(mut with: impl FnMut(u32, &windows::Win32::Media::Audio::ISimpleAudioVolume)) -> Result<(), String> {
    use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2, ISimpleAudioVolume};
    use windows::core::Interface;
    // SAFETY: plain calls into Windows; every pointer handed over lives through its call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| said("couldn't ask Windows for sound devices", err))?;
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(|err| said("couldn't list sound devices", err))?;
        for index in 0..list.GetCount().unwrap_or(0) {
            let Ok(device) = list.Item(index) else { continue };
            let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
            for place in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(place) else { continue };
                let (Ok(number), Ok(volume)) = (session.cast::<IAudioSessionControl2>().and_then(|session| session.GetProcessId()), session.cast::<ISimpleAudioVolume>()) else { continue };
                if number != 0 {
                    with(number, &volume);
                }
            }
        }
    }
    Ok(())
}

/// Every program's own volume in Windows right now: its number, how
/// loud (0 to 1) and whether it is muted. A read. A program playing on
/// two outputs is here twice.
pub fn program_levels() -> Result<Vec<(u32, f32, bool)>, String> {
    let mut found = Vec::new();
    each_programs_volume(|number, volume| {
        // SAFETY: plain reads on a handle Windows gave us.
        let (level, muted) = unsafe { (volume.GetMasterVolume(), volume.GetMute()) };
        if let (Ok(level), Ok(muted)) = (level, muted) {
            found.push((number, level, muted.as_bool()));
        }
    })?;
    Ok(found)
}

/// Sets these programs' own volume in Windows (0 to 1), on every
/// output they play on: the same slider Windows' Volume mixer shows,
/// which Windows remembers for the program.
pub fn set_program_level(numbers: &[u32], level: f32) -> Result<(), String> {
    each_programs_volume(|number, volume| {
        if numbers.contains(&number) {
            // SAFETY: a plain call on a handle Windows gave us; no one is told who asked.
            unsafe {
                let _ = volume.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null());
            }
        }
    })
}

/// Every program running right now: its number in Windows and its
/// file's name. A read of Windows' own list; no program is opened.
pub fn programs_running() -> Result<Vec<(u32, String)>, String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    // SAFETY: plain calls into Windows; the list is closed again, and
    // `entry` says its own size as Windows asks.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|err| said("couldn't list the programs that are running", err))?;
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = Vec::new();
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more {
            let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
            if entry.th32ProcessID != 0 && !name.is_empty() {
                found.push((entry.th32ProcessID, name));
            }
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        Ok(found)
    }
}

/// Tells Windows the thread this is called on carries live sound, so
/// it is run on time even while a game has every processor busy (what
/// every sound program asks for: Windows' "Pro Audio" class). It lasts
/// until the thread ends. Without it, a busy PC lets the thread wait,
/// and the sound breaks up. Among sound threads it asks for the first
/// turn, as Windows' sound drivers do. Where that service won't have it,
/// it gets the highest priority a program can give a thread itself.
pub fn sound_thread() {
    use windows::Win32::System::Threading::{AVRT_PRIORITY_CRITICAL, AvSetMmThreadCharacteristicsW, AvSetMmThreadPriority, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    let mut index = 0u32;
    // SAFETY: a plain call into Windows about this thread; a no is lived with.
    unsafe {
        let _ = match AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut index) {
            Ok(joined) => AvSetMmThreadPriority(joined, AVRT_PRIORITY_CRITICAL),
            Err(_) => SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL),
        };
    }
}

#[cfg(test)]
mod where_sound_goes {
    use super::*;

    #[test]
    fn a_programs_file_is_read_out_of_windows_name_for_its_sound() {
        assert_eq!(file_in(r"{0.0.0.00000000}.{abc}|\Device\HarddiskVolume3\Games\A Game.exe%b{00000000-0000-0000-0000-000000000000}|1%b1234").as_deref(), Some(r"\Device\HarddiskVolume3\Games\A Game.exe"));
        assert_eq!(file_in("{0.0.0.00000000}.{abc}|#%b{1}|1%b0"), None, "Windows' own sounds have no file");
        assert_eq!(file_in("nothing"), None);
    }

    /// On the user's PC only, reads only: every program with sound on each output, where its file is, and how loud it is.
    #[test]
    #[ignore]
    fn who_plays_on_this_pc() {
        let running = programs_running().unwrap();
        for output in endpoints().unwrap().iter().filter(|endpoint| endpoint.flow == crate::Flow::Plays) {
            let sessions = output.sessions().unwrap_or_default();
            let (mut most, mut whole) = (vec![0.0f32; sessions.len()], 0.0f32);
            for _ in 0..30 {
                for (most, session) in most.iter_mut().zip(&sessions) {
                    *most = most.max(session.loud());
                }
                whole = whole.max(output.loud().unwrap_or(0.0));
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            println!("PLAYS {}: loudest {whole:.4}, listeners {:?}", output.name, output.listeners());
            for (session, most) in sessions.iter().zip(most) {
                println!("  {} {} | {most:.4} | {:?}", session.process, running.iter().find(|(number, _)| *number == session.process).map_or("?", |(_, name)| name), session.file);
            }
        }
    }

    /// On the user's PC only, reads only: every output with its level and how loud it is, Windows' usual ones, and each program with sound open with the output it is told to use, its own volume and mute. For "a program has lost its sound".
    #[test]
    #[ignore]
    fn where_sound_goes_on_this_pc() {
        let outputs: Vec<Endpoint> = endpoints().unwrap().into_iter().filter(|endpoint| endpoint.flow == crate::Flow::Plays).collect();
        println!("USUAL {:?}", usual(crate::Flow::Plays));
        let mut loudest = vec![0.0f32; outputs.len()];
        for _ in 0..40 {
            for (place, output) in outputs.iter().enumerate() {
                loudest[place] = loudest[place].max(output.loud().unwrap_or(-1.0));
            }
            std::thread::sleep(std::time::Duration::from_millis(75));
        }
        for (output, loud) in outputs.iter().zip(&loudest) {
            let level = output.level().map(|level| (level.now, level.muted));
            println!("OUTPUT {} | {} | level, muted {level:?} | loudest in 3 s {loud:.4}", output.name, output.id);
        }
        let named = |id: Option<String>| id.map(|id| outputs.iter().find(|output| output.id.eq_ignore_ascii_case(&id)).map_or(format!("GONE {id}"), |output| output.name.clone()));
        let playing = programs_playing().unwrap();
        let levels = program_levels().unwrap();
        for (number, name) in programs_running().unwrap() {
            let sounding = playing.iter().any(|(has, _)| *has == number);
            if sounding || name.to_lowercase().contains("league") || name.to_lowercase().contains("riot") || name.starts_with("Breakerbox") {
                let level: Vec<_> = levels.iter().filter(|(has, _, _)| *has == number).map(|(_, level, muted)| (*level, *muted)).collect();
                println!("PROGRAM {name} {number} | sound open {sounding} | told {:?} voice {:?} | level, muted {level:?}", named(program_output(number)), named(program_voice_output(number)));
            }
        }
    }

    /// On the user's PC only, reads only: every microphone, Windows' usual ones, and each program that has it open.
    #[test]
    #[ignore]
    fn who_listens_on_this_pc() {
        let running = programs_running().unwrap();
        println!("USUAL MICS {:?}", usual(crate::Flow::Records));
        for mic in endpoints().unwrap().iter().filter(|endpoint| endpoint.flow == crate::Flow::Records) {
            let who: Vec<String> = mic.listeners().unwrap_or_default().iter().map(|(number, active)| format!("{} {active}", running.iter().find(|(has, _)| has == number).map_or("?", |(_, name)| name))).collect();
            println!("MIC {} | own name {:?} | {} | {who:?}", mic.name, mic.own_name(), mic.id);
        }
    }
}
