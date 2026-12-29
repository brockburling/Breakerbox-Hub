//! Windows' background services, as far as Breakerbox needs them: finding
//! the ones a vendor app leaves running, and stopping and starting one
//! when the user has asked for that.

/// The programs of iCUE's that go on running with iCUE closed and can
/// still reach Corsair's devices, as the process list names them.
pub const ICUE_HOLDING: [&str; 2] = ["corsair.service", "corsairdevicecontrolservice"];

/// The program a service runs, named as Windows' process list names it:
/// the file's name without `.exe`, in lower case. `command` is what
/// Windows keeps for the service: the program's path, in quotes or not,
/// and whatever is passed to it.
pub fn program_of(command: &str) -> String {
    let command = command.trim();
    let path = match command.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or(""),
        // Without quotes the path can hold spaces: it ends with `.exe`.
        None => match command.to_ascii_lowercase().find(".exe") {
            Some(end) => &command[..end + 4],
            None => command.split_whitespace().next().unwrap_or(""),
        },
    };
    let file = path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_string()
}

/// Makers' lighting programs that go on running as Windows services and
/// can change the PC's lights behind Breakerbox's back, each with words
/// one of its services is known by (in its name, its title or its
/// program's file name, lower case). Only ASUS's, Corsair's and
/// Logitech's have been seen on a real PC.
const LIGHTING: [(&str, &[&str]); 15] = [
    ("ASUS", &["armoury", "rog live", "aura"]),
    // The same service ships with ASUS's, G.Skill's and others' apps.
    ("ASUS and others", &["lightingservice"]),
    ("MSI", &["mystic", "lightkeeper", "msi center", "msi_center", "msi central", "msi.central", "dragon center", "dragoncenter"]),
    ("Gigabyte", &["rgbfusion", "rgb fusion", "gigabyte control center"]),
    ("ASRock", &["polychrome", "asrrgb", "asrock rgb"]),
    ("Razer", &["razer chroma", "rzsdk", "razer synapse"]),
    ("SteelSeries", &["steelseries"]),
    ("Cooler Master", &["masterplus", "cooler master"]),
    ("NZXT", &["nzxt"]),
    ("Lian Li", &["l-connect", "lconnect"]),
    ("Thermaltake", &["tt rgb", "ttrgb", "thermaltake"]),
    ("ADATA", &["xpg prime", "xpg_prime", "xpgprime", "adata rgb"]),
    ("Dell", &["alienware command center", "awcc", "alienfx"]),
    // Seen on a PC with G HUB: it drives Windows' own lighting for Logitech.
    ("Logitech", &["lamparray"]),
    // iCUE's two that can still reach its devices with iCUE closed; its
    // updater and the rest are left out.
    ("Corsair", &["corsair.service", "corsairdevicecontrol"]),
];

/// Whose lighting program a service belongs to, if it is one. `program`
/// is the file's name as `program_of` gives it.
pub fn lighting_maker(name: &str, title: &str, program: &str) -> Option<&'static str> {
    let known_by = [name.to_lowercase(), title.to_lowercase(), program.to_lowercase()];
    // The shared service first: its name holds no maker's.
    let shared = &LIGHTING[1];
    std::iter::once(shared)
        .chain(LIGHTING.iter())
        .find(|(_, words)| words.iter().any(|word| known_by.iter().any(|text| text.contains(word))))
        .map(|(maker, _)| *maker)
}

/// The words a maker's lighting programs are known by, for closing its
/// app along with its services. Nothing for a maker that isn't listed.
pub fn lighting_words(maker: &str) -> &'static [&'static str] {
    LIGHTING.iter().find(|(named, _)| *named == maker).map_or(&[], |(_, words)| words)
}

/// Whether a running program may be closed for one of `words` (lower
/// case): its name holds one of them, and it is neither Breakerbox nor
/// an anti-cheat program, whatever the words say.
pub fn may_close(program: &str, words: &[&str]) -> bool {
    const NEVER: [&str; 9] = ["breakerbox", "vgc", "vgtray", "vgk", "easyanticheat", "beservice", "bedaisy", "faceit", "eac_"];
    let name = program.to_lowercase();
    !NEVER.iter().any(|never| name.contains(never)) && words.iter().any(|word| !word.is_empty() && name.contains(word))
}

#[cfg(windows)]
pub use on_windows::{Service, all, close_programs, find, start, stop};

#[cfg(windows)]
mod on_windows {
    use super::program_of;
    use std::io;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_NOT_ACTIVE, GetLastError};
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, ControlService, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
        QUERY_SERVICE_CONFIGW, QueryServiceConfigW, QueryServiceStatus, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_CONTROL_STOP, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
        SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32, StartServiceW,
    };

    /// One of Windows' services.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Service {
        /// Windows' own name for it, which stopping and starting go by.
        pub name: String,
        /// The name shown in Windows' list of services.
        pub title: String,
        /// Its program, as the process list names it.
        pub program: String,
        pub running: bool,
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Ends every running program `may_close` allows for `words`, and
    /// says how many. One Windows won't let this program end is passed over.
    pub fn close_programs(words: &[&str]) -> io::Result<usize> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
        use windows_sys::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_TERMINATE, TerminateProcess};
        let mut closed = 0;
        // SAFETY: Windows' own list of programs, read entry by entry into a
        // struct of the size it is told; every handle opened is closed.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let long = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..long]);
                if entry.th32ProcessID != GetCurrentProcessId() && super::may_close(&name, words) {
                    let program = OpenProcess(PROCESS_TERMINATE, 0, entry.th32ProcessID);
                    if !program.is_null() {
                        if TerminateProcess(program, 0) != 0 {
                            closed += 1;
                        }
                        CloseHandle(program);
                    }
                }
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        Ok(closed)
    }

    /// Text Windows wrote, up to its closing zero. A null pointer is "".
    unsafe fn text(from: *const u16) -> String {
        if from.is_null() {
            return String::new();
        }
        // SAFETY: Windows closes these strings with a zero.
        unsafe {
            let mut length = 0;
            while *from.add(length) != 0 {
                length += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(from, length))
        }
    }

    /// A handle on Windows' list of services, or on one service, closed
    /// when it goes.
    struct Handle(SC_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: ours, and not used again.
            unsafe { CloseServiceHandle(self.0) };
        }
    }

    fn manager() -> io::Result<Handle> {
        // SAFETY: the local list of services, opened only to look.
        let manager = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) };
        if manager.is_null() { Err(io::Error::last_os_error()) } else { Ok(Handle(manager)) }
    }

    fn open(manager: &Handle, name: &str, rights: u32) -> io::Result<Handle> {
        // SAFETY: a zero-ended name.
        let service = unsafe { OpenServiceW(manager.0, wide(name).as_ptr(), rights) };
        if service.is_null() { Err(io::Error::last_os_error()) } else { Ok(Handle(service)) }
    }

    /// What Windows keeps as the service's program and what it passes it.
    fn command_of(manager: &Handle, name: &str) -> Option<String> {
        let service = open(manager, name, SERVICE_QUERY_CONFIG).ok()?;
        let mut needed = 0u32;
        // SAFETY: with no buffer the call only says how much room is
        // needed; the room is made of u64s so the struct in it sits where
        // it should, and is at least as large as asked for.
        unsafe {
            QueryServiceConfigW(service.0, std::ptr::null_mut(), 0, &mut needed);
            if needed == 0 {
                return None;
            }
            let mut room = vec![0u64; (needed as usize).div_ceil(8)];
            let config = room.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
            if QueryServiceConfigW(service.0, config, needed, &mut needed) == 0 {
                return None;
            }
            Some(text((*config).lpBinaryPathName))
        }
    }

    /// The services whose program is one of `programs` (as the process
    /// list names them, in lower case). Only looks: nothing is changed.
    pub fn find(programs: &[&str]) -> io::Result<Vec<Service>> {
        Ok(all()?.into_iter().filter(|service| programs.contains(&service.program.as_str())).collect())
    }

    /// Every service Windows has that runs a program of its own. Only
    /// looks: nothing is changed.
    pub fn all() -> io::Result<Vec<Service>> {
        let manager = manager()?;
        let (mut needed, mut count, mut resume) = (0u32, 0u32, 0u32);
        // SAFETY: first how much room the whole list needs, then the list.
        // The room is made of u64s so the entries sit where they should.
        let room = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                std::ptr::null_mut(),
                0,
                &mut needed,
                &mut count,
                &mut resume,
                std::ptr::null(),
            );
            if GetLastError() != ERROR_MORE_DATA {
                return Err(io::Error::last_os_error());
            }
            // A little over, in case a service appears in between.
            let size = needed + 4096;
            let mut room = vec![0u64; (size as usize).div_ceil(8)];
            resume = 0;
            let listed = EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                room.as_mut_ptr().cast::<u8>(),
                size,
                &mut needed,
                &mut count,
                &mut resume,
                std::ptr::null(),
            );
            if listed == 0 {
                return Err(io::Error::last_os_error());
            }
            room
        };
        let entries = room.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
        let mut found = Vec::new();
        for index in 0..count as usize {
            // SAFETY: `count` entries were written at the start of `room`,
            // and their strings lie inside it.
            let (name, title, running) = unsafe {
                let entry = &*entries.add(index);
                (text(entry.lpServiceName), text(entry.lpDisplayName), entry.ServiceStatusProcess.dwCurrentState == SERVICE_RUNNING)
            };
            let Some(command) = command_of(&manager, &name) else { continue };
            let program = program_of(&command);
            found.push(Service { name, title, program, running });
        }
        Ok(found)
    }

    fn state_of(service: &Handle) -> io::Result<u32> {
        // SAFETY: an all-zero struct is what the call fills in.
        unsafe {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            if QueryServiceStatus(service.0, &mut status) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(status.dwCurrentState)
        }
    }

    fn wait_for(service: &Handle, wanted: u32, limit: Duration, what: &str) -> io::Result<()> {
        let started = Instant::now();
        while state_of(service)? != wanted {
            if started.elapsed() > limit {
                return Err(io::Error::new(io::ErrorKind::TimedOut, format!("the service didn't {what} in time")));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    /// Asks a service to stop and waits until it has. Fine if it wasn't
    /// running. Needs Windows' permission.
    pub fn stop(name: &str, limit: Duration) -> io::Result<()> {
        let manager = manager()?;
        let service = open(&manager, name, SERVICE_STOP | SERVICE_QUERY_STATUS)?;
        // SAFETY: an all-zero struct is what the call fills in.
        let asked = unsafe {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut status)
        };
        if asked == 0 {
            let why = io::Error::last_os_error();
            if why.raw_os_error() != Some(ERROR_SERVICE_NOT_ACTIVE as i32) {
                return Err(why);
            }
        }
        wait_for(&service, SERVICE_STOPPED, limit, "stop")
    }

    /// Starts a service and waits until it is running. Fine if it already
    /// was. Needs Windows' permission.
    pub fn start(name: &str, limit: Duration) -> io::Result<()> {
        let manager = manager()?;
        let service = open(&manager, name, SERVICE_START | SERVICE_QUERY_STATUS)?;
        // SAFETY: started with nothing passed to it.
        if unsafe { StartServiceW(service.0, 0, std::ptr::null()) } == 0 {
            let why = io::Error::last_os_error();
            if why.raw_os_error() != Some(ERROR_SERVICE_ALREADY_RUNNING as i32) {
                return Err(why);
            }
        }
        wait_for(&service, SERVICE_RUNNING, limit, "start")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makers_lighting_service_is_known_and_other_services_are_not() {
        assert_eq!(lighting_maker("LightingService", "LightingService", "lightingservice"), Some("ASUS and others"));
        assert_eq!(lighting_maker("ArmouryCrateService", "ARMOURY CRATE Service", "armourycrate.service"), Some("ASUS"));
        assert_eq!(lighting_maker("ROG Live Service", "ROG Live Service", "roglivesservice"), Some("ASUS"));
        assert_eq!(lighting_maker("Mystic_Light_Service", "Mystic_Light_Service", "mystic_light_service"), Some("MSI"));
        assert_eq!(lighting_maker("LightKeeperService", "LightKeeperService", "lightkeeperservice"), Some("MSI"));
        assert_eq!(lighting_maker("Razer Chroma SDK Service", "Razer Chroma SDK Service", "rzsdkservice"), Some("Razer"));
        assert_eq!(lighting_maker("AsrPolychromeRGB", "ASRock Polychrome RGB", "asrpolychromergb"), Some("ASRock"));
        assert_eq!(lighting_maker("logi_lamparray_service", "Logitech LampArray Service", "logi_lamparray_service.amd64"), Some("Logitech"));
        assert_eq!(lighting_maker("WavelinkSEService", "Elgato Wave Link standalone enabler", "wavelinkseservice"), None);
        assert_eq!(lighting_maker("msiserver", "Windows Installer", "msiexec"), None);
        // Not lighting: the maker's other services, Windows' own, iCUE's.
        assert_eq!(lighting_maker("AsusCertService", "AsusCertService", "asuscertservice"), None);
        assert_eq!(lighting_maker("asComSvc", "ASUS Com Service", "atkexcomsvc"), None);
        assert_eq!(lighting_maker("Audiosrv", "Windows Audio", "svchost"), None);
        assert_eq!(lighting_maker("CorsairService", "Corsair Service", "corsair.service"), Some("Corsair"));
        assert_eq!(lighting_maker("CorsairDeviceControlService", "Corsair Device Control Service", "corsairdevicecontrolservice"), Some("Corsair"));
        assert_eq!(lighting_maker("iCUEUpdateService", "Corsair iCUE Update Service", "icueupdateservice"), None);
        assert_eq!(lighting_maker("CorsairCpuIdService", "Corsair CpuIdService", "corsaircpuidservice"), None);
        assert_eq!(lighting_maker("NVDisplay.ContainerLocalSystem", "NVIDIA Display Container LS", "nvdisplay.container"), None);
    }

    #[test]
    fn a_services_program_is_named_as_the_process_list_names_it() {
        assert_eq!(program_of(r#""C:\Program Files\Corsair\Corsair iCUE5 Software\Corsair.Service.exe""#), "corsair.service");
        assert_eq!(
            program_of(r"C:\Program Files\Corsair\Corsair Device Control Service\bin\CorsairDeviceControlService.exe -run"),
            "corsairdevicecontrolservice",
            "no quotes, spaces in the folder, and something after the program"
        );
        assert_eq!(program_of(r"C:\WINDOWS\system32\svchost.exe -k netsvcs -p"), "svchost");
        assert_eq!(program_of(r#""C:\Tools\Thing.EXE" --flag "C:\other\x.exe""#), "thing");
        assert_eq!(program_of(r"C:\İstanbul Araçları\Thing.exe -x"), "thing", "letters that change length in lower case");
        assert_eq!(program_of(""), "");
    }
}
