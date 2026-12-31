//! The processor's temperature from the processor itself, through PawnIO,
//! the signed driver Setup offers, and its own official modules for Intel
//! and AMD (`IntelMSR.bin` and `AMDFamily17.bin`, carried unchanged). Only
//! ever a read: no value is written to the processor.
//!
//! Where the numbers are: Intel's is in its Software Developer's Manual
//! (volume 4, the thermal registers); AMD's is known from the Linux
//! kernel's own reader (k10temp, GPL-2.0-or-later, read 2026-12-27). The
//! code is Breakerbox's own.

/// Intel: how hot the processor may get, how far below that it is as a
/// whole, and how far each core is.
const INTEL_TOP: u64 = 0x1A2;
const INTEL_WHOLE: u64 = 0x1B1;
const INTEL_CORE: u64 = 0x19C;
/// AMD, from Zen on: the temperature its own fan control goes by.
const AMD_TEMPERATURE: u64 = 0x0005_9800;

/// The way to the processor: one number read at a time.
pub trait Door: Send {
    /// What the module's `function` gives for this number.
    fn ask(&mut self, function: &str, number: u64) -> Option<u64>;
    /// The same, asked on every core in turn.
    fn ask_each_core(&mut self, function: &str, number: u64) -> Vec<u64> {
        self.ask(function, number).into_iter().collect()
    }
}

/// Which processor this is, as it says itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Which {
    pub maker: String,
    pub family: u32,
    pub name: String,
    /// Intel: it has one reading for the whole of it (every one since 2011).
    pub whole: bool,
}

impl Which {
    pub fn is_intel(&self) -> bool {
        self.maker == "GenuineIntel"
    }

    pub fn is_amd(&self) -> bool {
        self.maker == "AuthenticAMD"
    }

    /// Asks the processor. Any program may.
    #[cfg(target_arch = "x86_64")]
    pub fn here() -> Which {
        use std::arch::x86_64::__cpuid;
        let text = |parts: &[u32]| String::from_utf8_lossy(&parts.iter().flat_map(|part| part.to_le_bytes()).collect::<Vec<u8>>()).trim_matches(['\0', ' ']).to_string();
        let (first, more) = (__cpuid(0), __cpuid(0x8000_0000).eax);
        let version = __cpuid(1).eax;
        let short = (version >> 8) & 0xF;
        Which {
            maker: text(&[first.ebx, first.edx, first.ecx]),
            family: if short == 0xF { short + ((version >> 20) & 0xFF) } else { short },
            name: if more >= 0x8000_0004 { text(&(2..=4).map(|part| __cpuid(0x8000_0000 + part)).flat_map(|part| [part.eax, part.ebx, part.ecx, part.edx]).collect::<Vec<u32>>()) } else { String::new() },
            whole: first.eax >= 6 && __cpuid(6).eax & (1 << 6) != 0,
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn here() -> Which {
        Which::default()
    }
}

/// A temperature a processor can have.
fn believable(celsius: f32) -> Option<f32> {
    (celsius > 0.0 && celsius <= 125.0).then_some(celsius)
}

/// Intel gives how far below its highest temperature it is, in whole
/// degrees, and that highest temperature apart.
fn intel(top: u64, status: u64) -> Option<f32> {
    let (top, below) = ((top >> 16) & 0xFF, (status >> 16) & 0x7F);
    // One that names no highest temperature can't be read this way.
    if !(60..=125).contains(&top) {
        return None;
    }
    believable(top as f32 - below as f32)
}

/// AMD gives eighths of a degree, on one of two scales, and a few early
/// Ryzens report hotter than they are (AMD's own correction for them).
fn amd(reading: u64, name: &str) -> Option<f32> {
    const HOTTER: [(&str, f32); 6] = [("Ryzen 5 1600X", 20.0), ("Ryzen 7 1700X", 20.0), ("Ryzen 7 1800X", 20.0), ("Ryzen 7 2700X", 10.0), ("Ryzen Threadripper 19", 27.0), ("Ryzen Threadripper 29", 27.0)];
    let mut celsius = ((reading >> 21) & 0x7FF) as f32 * 0.125;
    if reading & (1 << 19) != 0 || (reading >> 16) & 3 == 3 {
        celsius -= 49.0;
    }
    let hotter = HOTTER.iter().find(|(known, _)| name.contains(known)).map_or(0.0, |(_, by)| *by);
    believable(celsius - hotter)
}

/// The temperature, read through `door`.
pub fn read(door: &mut dyn Door, which: &Which) -> Option<f32> {
    if which.is_amd() {
        return amd(door.ask("ioctl_read_smn", AMD_TEMPERATURE)?, &which.name);
    }
    let top = door.ask("ioctl_read_msr", INTEL_TOP)?;
    if which.whole {
        return intel(top, door.ask("ioctl_read_msr", INTEL_WHOLE)?);
    }
    // The hottest core; each says whether its reading is good.
    door.ask_each_core("ioctl_read_msr", INTEL_CORE).into_iter().filter(|status| status & (1 << 31) != 0).filter_map(|status| intel(top, status)).max_by(f32::total_cmp)
}

/// PawnIO's own signed module for this processor, unchanged, or why there is none.
fn module(which: &Which) -> Result<&'static [u8], String> {
    if which.is_intel() {
        Ok(include_bytes!("../../../third_party/pawnio/modules/IntelMSR.bin"))
    } else if which.is_amd() && (0x17..=0x1A).contains(&which.family) {
        Ok(include_bytes!("../../../third_party/pawnio/modules/AMDFamily17.bin"))
    } else {
        Err(format!("Breakerbox doesn't know how to read this processor ({}).", if which.name.is_empty() { &which.maker } else { &which.name }))
    }
}

/// Opens PawnIO for this processor. `Err` says in plain words what is missing.
pub fn open(which: &Which) -> Result<Box<dyn Door>, String> {
    let module = module(which)?;
    #[cfg(windows)]
    {
        real::Driver::open(module, which.is_amd()).map(|driver| Box::new(driver) as Box<dyn Door>)
    }
    #[cfg(not(windows))]
    {
        let _ = module;
        Err("PawnIO is for Windows.".to_string())
    }
}

#[cfg(windows)]
pub(crate) mod real {
    use super::Door;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThread, ReleaseMutex, SetThreadAffinityMask, WaitForSingleObject};

    /// PawnIO's control codes (its device type, buffered, any access).
    const LOAD: u32 = (41394 << 16) | (0x821 << 2);
    const EXECUTE: u32 = (41394 << 16) | (0x841 << 2);
    /// A function's name takes this many bytes, zero filled.
    const NAME: usize = 32;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Driver {
        driver: HANDLE,
        /// AMD's reading goes by way of the PCI bus: every program that
        /// does this takes this lock of Windows' around it. Null for Intel.
        lock: HANDLE,
    }

    // SAFETY: plain Windows handles, usable from any one thread at a
    // time, which `&mut self` on every call sees to.
    unsafe impl Send for Driver {}

    impl Driver {
        pub fn open(module: &[u8], over_pci: bool) -> Result<Driver, String> {
            Driver::open_under(module, over_pci.then_some(r"Global\Access_PCI"))
        }

        /// With the lock of Windows' that every program doing the same takes, by name.
        pub fn open_under(module: &[u8], lock: Option<&str>) -> Result<Driver, String> {
            // SAFETY: opens PawnIO's device by its documented name and
            // hands it the module's bytes with their true length; the lock
            // is made by name with no special rights.
            unsafe {
                let driver = CreateFileW(wide(r"\\?\GLOBALROOT\Device\PawnIO").as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
                if driver == INVALID_HANDLE_VALUE {
                    return Err(format!("PawnIO isn't installed, or wouldn't open ({}).", std::io::Error::last_os_error()));
                }
                let lock = lock.map_or(std::ptr::null_mut(), |lock| CreateMutexW(std::ptr::null(), 0, wide(lock).as_ptr()));
                let opened = Driver { driver, lock };
                let mut returned = 0u32;
                if DeviceIoControl(driver, LOAD, module.as_ptr().cast(), module.len() as u32, std::ptr::null_mut(), 0, &mut returned, std::ptr::null_mut()) == 0 {
                    return Err(format!("PawnIO wouldn't take its module for this processor ({}).", std::io::Error::last_os_error()));
                }
                Ok(opened)
            }
        }

        /// Takes the lock for several questions in a row. `false`: another program has it.
        pub fn hold(&mut self) -> bool {
            // SAFETY: a live lock handle, or none.
            self.lock.is_null() || matches!(unsafe { WaitForSingleObject(self.lock, 200) }, WAIT_OBJECT_0 | WAIT_ABANDONED)
        }

        pub fn release(&mut self) {
            if !self.lock.is_null() {
                // SAFETY: given back by the thread that took it.
                unsafe { ReleaseMutex(self.lock) };
            }
        }

        /// One of the module's functions, the lock already held: its
        /// answer, or nothing for one that has none. `None` when refused.
        pub fn call(&mut self, function: &str, numbers: &[u64], answers: bool) -> Option<u64> {
            let mut input = vec![0u8; NAME + numbers.len() * 8];
            let length = function.len().min(NAME - 1);
            input[..length].copy_from_slice(&function.as_bytes()[..length]);
            for (place, number) in numbers.iter().enumerate() {
                input[NAME + place * 8..NAME + place * 8 + 8].copy_from_slice(&number.to_le_bytes());
            }
            let (mut output, mut returned) = (0u64, 0u32);
            let room = if answers { 8 } else { 0 };
            // SAFETY: both buffers are alive for the call and passed with their true lengths.
            let done = unsafe { DeviceIoControl(self.driver, EXECUTE, input.as_ptr().cast::<c_void>(), input.len() as u32, (&mut output as *mut u64).cast::<c_void>(), room, &mut returned, std::ptr::null_mut()) };
            (done != 0 && returned == room).then_some(output)
        }
    }

    impl Door for Driver {
        fn ask(&mut self, function: &str, number: u64) -> Option<u64> {
            let mut input = [0u8; NAME + 8];
            let length = function.len().min(NAME - 1);
            input[..length].copy_from_slice(&function.as_bytes()[..length]);
            input[NAME..].copy_from_slice(&number.to_le_bytes());
            let (mut output, mut returned) = (0u64, 0u32);
            // SAFETY: both buffers are alive for the call and passed with
            // their true lengths; the lock is waited for (never long: the
            // fans wait for this) and given back around the one call.
            let done = unsafe {
                if !self.lock.is_null() && !matches!(WaitForSingleObject(self.lock, 200), WAIT_OBJECT_0 | WAIT_ABANDONED) {
                    return None;
                }
                let done = DeviceIoControl(self.driver, EXECUTE, input.as_ptr().cast::<c_void>(), input.len() as u32, (&mut output as *mut u64).cast::<c_void>(), 8, &mut returned, std::ptr::null_mut());
                if !self.lock.is_null() {
                    ReleaseMutex(self.lock);
                }
                done
            };
            (done != 0 && returned == 8).then_some(output)
        }

        fn ask_each_core(&mut self, function: &str, number: u64) -> Vec<u64> {
            let cores = std::thread::available_parallelism().map_or(1, usize::from).min(64);
            let mut all = Vec::new();
            for core in 0..cores {
                // SAFETY: this thread's own choice of cores, put back right after.
                let before = unsafe { SetThreadAffinityMask(GetCurrentThread(), 1 << core) };
                if before == 0 {
                    continue;
                }
                all.extend(self.ask(function, number));
                unsafe { SetThreadAffinityMask(GetCurrentThread(), before) };
            }
            all
        }
    }

    impl Drop for Driver {
        fn drop(&mut self) {
            // SAFETY: closes the handles this owns, once.
            unsafe {
                CloseHandle(self.driver);
                if !self.lock.is_null() {
                    CloseHandle(self.lock);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A made-up processor: what it has at each number, and what was asked of it.
    #[derive(Default)]
    struct MadeUp {
        has: BTreeMap<u64, Vec<u64>>,
        asked: Vec<(String, u64)>,
    }

    impl Door for MadeUp {
        fn ask(&mut self, function: &str, number: u64) -> Option<u64> {
            self.asked.push((function.to_string(), number));
            self.has.get(&number)?.first().copied()
        }
        fn ask_each_core(&mut self, function: &str, number: u64) -> Vec<u64> {
            self.asked.push((function.to_string(), number));
            self.has.get(&number).cloned().unwrap_or_default()
        }
    }

    fn intel_one(whole: bool) -> Which {
        Which { maker: "GenuineIntel".into(), family: 6, name: "13th Gen Intel(R) Core(TM) i7-13700K".into(), whole }
    }

    #[test]
    fn an_intel_processor_is_as_far_below_its_highest_as_it_says() {
        // 100 at most, 58 below that now. The other bits say other things.
        let mut door = MadeUp { has: BTreeMap::from([(INTEL_TOP, vec![0x0064_1400]), (INTEL_WHOLE, vec![0x883A_2802])]), ..MadeUp::default() };
        assert_eq!(read(&mut door, &intel_one(true)), Some(42.0));
        assert!(door.asked.iter().all(|(function, _)| function == "ioctl_read_msr"), "something other than a read was asked for: {:?}", door.asked);
        // At its highest, and one that allows 115.
        assert_eq!(intel(0x0064_0000, 0x8800_0000), Some(100.0));
        assert_eq!(intel(0x0073_0000, 0x8814_0000), Some(95.0));
    }

    #[test]
    fn an_older_intel_goes_by_its_hottest_core() {
        let mut door = MadeUp { has: BTreeMap::from([(INTEL_TOP, vec![0x0062_0000]), (INTEL_CORE, vec![0x8830_0000, 0x8821_0000, 0x0000_0000, 0x882A_0000])]), ..MadeUp::default() };
        // The third says its own reading is no good: it isn't taken for 98 degrees.
        assert_eq!(read(&mut door, &intel_one(false)), Some(98.0 - 33.0));
    }

    #[test]
    fn what_makes_no_sense_is_no_temperature() {
        assert_eq!(intel(0, 0x883A_0000), None, "no highest temperature");
        assert_eq!(intel(0x0040_0000, 0x887F_0000), None, "below freezing point");
        let mut nothing = MadeUp::default();
        assert_eq!(read(&mut nothing, &intel_one(true)), None);
        assert_eq!(amd(0, ""), None);
    }

    #[test]
    fn a_ryzen_is_read_on_either_scale_and_early_ones_put_right() {
        // 52.5 degrees as eighths, plain and on the scale that starts 49 lower.
        let plain = (52.5f32 / 0.125) as u64;
        assert_eq!(amd(plain << 21, "AMD Ryzen 9 5900X 12-Core Processor"), Some(52.5));
        let lower = ((52.5f32 + 49.0) / 0.125) as u64;
        assert_eq!(amd(lower << 21 | 1 << 19, "AMD Ryzen 7 7800X3D 8-Core Processor"), Some(52.5));
        assert_eq!(amd(lower << 21 | 3 << 16, "AMD Ryzen 7 7800X3D 8-Core Processor"), Some(52.5));
        assert_eq!(amd(((72.5f32) / 0.125) as u64 * (1 << 21), "AMD Ryzen 7 1800X Eight-Core Processor"), Some(52.5));
        let ryzen = Which { maker: "AuthenticAMD".into(), family: 0x19, name: "AMD Ryzen 7 7800X3D 8-Core Processor".into(), whole: false };
        let mut door = MadeUp { has: BTreeMap::from([(AMD_TEMPERATURE, vec![plain << 21])]), ..MadeUp::default() };
        assert_eq!(read(&mut door, &ryzen), Some(52.5));
        assert_eq!(door.asked, [("ioctl_read_smn".to_string(), AMD_TEMPERATURE)]);
    }

    #[test]
    fn each_processor_gets_its_own_module_and_an_unknown_one_none() {
        let of = |maker: &str, family: u32| module(&Which { maker: maker.into(), family, ..Which::default() }).ok();
        let (intel, amd) = (of("GenuineIntel", 6).expect("Intel's"), of("AuthenticAMD", 0x1A).expect("AMD's"));
        assert!(!intel.is_empty() && !amd.is_empty() && intel != amd);
        assert!(of("AuthenticAMD", 0x15).is_none(), "older than Zen: another module, and not known here");
        assert!(of("SomebodyElse", 6).is_none());
    }

    #[test]
    fn this_processor_says_who_it_is() {
        let here = Which::here();
        assert!(!here.maker.is_empty() && here.family > 0, "{here:?}");
    }
}
