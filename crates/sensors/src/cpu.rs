//! The processor's temperature. On an AMD Ryzen through AMD's own Ryzen
//! Master Monitoring SDK when the user has installed it: Breakerbox ships
//! none of AMD's files, but loads the library from where AMD's installer
//! put it and asks it the one question, the way the SDK's headers and
//! sample describe. Otherwise, and on every Intel, through PawnIO
//! (`pawnio.rs`).

use crate::Source;
use crate::pawnio::{self, Door, Which};
use breakerbox_core::Reading;
use std::time::{Duration, Instant};

/// AMD asks that its library is questioned once a second at most.
const LEAST_BETWEEN: Duration = Duration::from_secs(1);

/// A temperature the library gave, if it said the call worked and the
/// number is one a processor can have.
fn plausible(result: i32, celsius: f64) -> Option<f32> {
    (result == 0 && celsius.is_finite() && celsius > 0.0 && celsius <= 150.0).then_some(celsius as f32)
}

/// Where AMD's library is, given the folder its installer recorded.
fn library_in(installed: &str) -> String {
    format!(r"{}\bin\Platform.dll", installed.trim_end_matches(['\\', '/']))
}

/// Keeps the questions apart: asked again too soon, the last answer is
/// given.
struct Paced {
    least: Duration,
    last: Option<(Instant, Option<f32>)>,
}

impl Paced {
    fn new(least: Duration) -> Paced {
        Paced { least, last: None }
    }

    fn get(&mut self, now: Instant, ask: impl FnOnce() -> Option<f32>) -> Option<f32> {
        if let Some((at, answer)) = self.last
            && now.saturating_duration_since(at) < self.least
        {
            return answer;
        }
        let answer = ask();
        self.last = Some((now, answer));
        answer
    }
}

/// The way the temperature is had on this PC.
enum Way {
    #[cfg(windows)]
    Kit(amd::Library),
    Driver(Box<dyn Door>, Which),
}

impl Way {
    fn open() -> Result<Way, String> {
        let which = Which::here();
        #[cfg(windows)]
        if which.is_amd()
            && let Ok(library) = amd::Library::open()
        {
            return Ok(Way::Kit(library));
        }
        pawnio::open(&which).map(|door| Way::Driver(door, which))
    }

    fn temperature(&mut self) -> Option<f32> {
        match self {
            #[cfg(windows)]
            Way::Kit(library) => library.temperature(),
            Way::Driver(door, which) => pawnio::read(door.as_mut(), which),
        }
    }
}

/// The processor's temperature. The way to it is opened the first time it
/// is read, on the thread that reads it, and let go when this is dropped.
pub struct Cpu {
    way: Option<Way>,
    tried: bool,
    /// Why there is no reading, once that is known.
    problem: Option<String>,
    paced: Paced,
}

impl Cpu {
    /// Costs nothing until it is first read.
    pub fn new() -> Cpu {
        Cpu {
            way: None,
            tried: false,
            problem: None,
            paced: Paced::new(LEAST_BETWEEN),
        }
    }

    /// Why the processor's temperature can't be had, if it can't.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    fn ask(&mut self) -> Option<f32> {
        if !self.tried {
            self.tried = true;
            match Way::open() {
                Ok(way) => self.way = Some(way),
                Err(why) => self.problem = Some(why),
            }
        }
        let way = self.way.as_mut()?;
        self.paced.get(Instant::now(), || way.temperature())
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Cpu::new()
    }
}

impl Source for Cpu {
    fn read(&mut self) -> Vec<Reading> {
        self.ask().map(|celsius| Reading { id: "cpu".to_string(), label: "Processor".to_string(), celsius }).into_iter().collect()
    }
}

#[cfg(windows)]
mod amd {
    //! AMD's library, as its headers lay it out: `GetPlatform()` gives the
    //! platform; the platform gives the device manager; the manager gives
    //! the processor; the processor fills in `CPUParameters`.
    use super::{library_in, plausible};
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

    /// A C++ object: its first field points at its table of functions.
    type Object = *mut *const *const c_void;

    /// The function at one place in an object's table.
    unsafe fn slot(object: Object, place: usize) -> *const c_void {
        unsafe { *(*object).add(place) }
    }

    // Places in the tables, counted from the SDK's headers. The Microsoft
    // compiler puts two functions of one name the other way round, so
    // the two `GetDevice` are told apart by asking the result what it is.
    const PLATFORM_INIT: usize = 0;
    const PLATFORM_UNINIT: usize = 1;
    const PLATFORM_DEVICE_MANAGER: usize = 2;
    const MANAGER_GET_DEVICE: [usize; 2] = [3, 2];
    const DEVICE_GET_TYPE: usize = 7;
    const CPU_GET_PARAMETERS: usize = 17;
    /// `dtCPU` in the headers.
    const PROCESSOR: i32 = 0;
    /// Where `dTemperature` is in `CPUParameters`: after the mode (4
    /// bytes, padded to 8), the frequency data (a length padded to 8 and
    /// four pointers) and three other numbers of 8 bytes.
    const TEMPERATURE_AT: usize = 8 + 40 + 24;

    /// `CPUParameters` and room to spare, lined up for 8-byte numbers.
    #[repr(C, align(8))]
    struct Parameters([u8; 1024]);

    pub struct Library {
        module: HMODULE,
        platform: Object,
        processor: Object,
    }

    // SAFETY: used by one thread at a time; the library has no tie to
    // the thread that loaded it beyond being asked in turn.
    unsafe impl Send for Library {}

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The folder AMD's installer says it put the SDK in.
    fn installed() -> Option<String> {
        let (key, value) = (wide(r"Software\AMD\RyzenMasterMonitoringSDK"), wide("InstallationPath"));
        let mut text = [0u16; 520];
        let mut bytes = std::mem::size_of_val(&text) as u32;
        // SAFETY: zero-ended names, and a buffer passed with its size.
        let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut bytes) };
        if read != 0 {
            return None;
        }
        let length = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..length])).filter(|folder| !folder.is_empty())
    }

    impl Library {
        /// `None` when the SDK isn't installed, won't start (it wants
        /// Windows' permission, or the processor isn't one it knows), or
        /// has no processor to offer.
        pub fn open() -> Result<Library, String> {
            let file = library_in(&installed().ok_or("AMD's Ryzen Master Monitoring SDK isn't installed")?);
            let path = wide(&file);
            // SAFETY: a zero-ended path; the library is freed on every
            // way out that doesn't keep it. The calls follow the SDK's
            // headers: each object's table is read at the places named
            // above, with the arguments those functions take.
            unsafe {
                // What the library itself needs is looked for beside it
                // and in Windows' own folder, nowhere else.
                let module = LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
                if module.is_null() {
                    return Err(format!("AMD's library couldn't be loaded from {file} ({})", std::io::Error::last_os_error()));
                }
                let found = (|| -> Result<Library, String> {
                    let get_platform: unsafe extern "C" fn() -> Object =
                        std::mem::transmute(GetProcAddress(module, c"GetPlatform".as_ptr().cast()).ok_or("AMD's library isn't the one expected")?);
                    let platform = get_platform();
                    if platform.is_null() {
                        return Err("AMD's library gave nothing to work with".to_string());
                    }
                    let init: unsafe extern "system" fn(Object, *const u8, bool) -> bool = std::mem::transmute(slot(platform, PLATFORM_INIT));
                    if !init(platform, std::ptr::null(), false) {
                        return Err("AMD's library wouldn't start (it may want Windows' permission)".to_string());
                    }
                    let manager_of: unsafe extern "system" fn(Object) -> Object = std::mem::transmute(slot(platform, PLATFORM_DEVICE_MANAGER));
                    let manager = manager_of(platform);
                    let processor = MANAGER_GET_DEVICE.into_iter().find_map(|place| {
                        if manager.is_null() {
                            return None;
                        }
                        let get_device: unsafe extern "system" fn(Object, i32, u32) -> Object = std::mem::transmute(slot(manager, place));
                        let device = get_device(manager, PROCESSOR, 0);
                        if device.is_null() {
                            return None;
                        }
                        let kind: unsafe extern "system" fn(Object) -> i32 = std::mem::transmute(slot(device, DEVICE_GET_TYPE));
                        (kind(device) == PROCESSOR).then_some(device)
                    });
                    match processor {
                        Some(processor) => Ok(Library { module, platform, processor }),
                        None => {
                            let uninit: unsafe extern "system" fn(Object) -> bool = std::mem::transmute(slot(platform, PLATFORM_UNINIT));
                            uninit(platform);
                            Err("AMD's library offered no processor".to_string())
                        }
                    }
                })();
                if found.is_err() {
                    FreeLibrary(module);
                }
                found
            }
        }

        pub fn temperature(&mut self) -> Option<f32> {
            let mut parameters = Parameters([0; 1024]);
            // SAFETY: the processor object came from the library and
            // lives until it is uninitialised; the buffer is larger than
            // the structure the function fills in.
            let result = unsafe {
                let get: unsafe extern "system" fn(Object, *mut Parameters) -> i32 = std::mem::transmute(slot(self.processor, CPU_GET_PARAMETERS));
                get(self.processor, &mut parameters)
            };
            let bytes: [u8; 8] = parameters.0[TEMPERATURE_AT..TEMPERATURE_AT + 8].try_into().ok()?;
            plausible(result, f64::from_le_bytes(bytes))
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            // SAFETY: the platform is told it is done with, then the
            // library is let go; neither is used after.
            unsafe {
                let uninit: unsafe extern "system" fn(Object) -> bool = std::mem::transmute(slot(self.platform, PLATFORM_UNINIT));
                uninit(self.platform);
                FreeLibrary(self.module);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn only_a_believable_temperature_is_passed_on() {
        assert_eq!(plausible(0, 48.5), Some(48.5));
        assert_eq!(plausible(-1, 48.5), None, "the library said it failed");
        assert_eq!(plausible(0, 0.0), None, "a nought is a reading that wasn't filled in");
        assert_eq!(plausible(0, 151.0), None);
        assert_eq!(plausible(0, f64::NAN), None);
    }

    #[test]
    fn the_library_is_looked_for_where_amds_installer_says_it_put_it() {
        assert_eq!(library_in(r"C:\Program Files\AMD\RyzenMasterMonitoringSDK"), r"C:\Program Files\AMD\RyzenMasterMonitoringSDK\bin\Platform.dll");
        assert_eq!(library_in(r"D:\AMD\SDK\"), r"D:\AMD\SDK\bin\Platform.dll");
    }

    #[test]
    fn amds_library_is_asked_once_a_second_at_most() {
        let mut asked = 0;
        let start = Instant::now();
        let mut paced = Paced::new(Duration::from_secs(1));
        let mut ask = |paced: &mut Paced, at: Instant| {
            paced.get(at, || {
                asked += 1;
                Some(40.0 + asked as f32)
            })
        };
        assert_eq!(ask(&mut paced, start), Some(41.0));
        assert_eq!(ask(&mut paced, start + Duration::from_millis(400)), Some(41.0), "too soon: the last answer again");
        assert_eq!(ask(&mut paced, start + Duration::from_millis(1000)), Some(42.0));
        assert_eq!(asked, 2);
    }
}
