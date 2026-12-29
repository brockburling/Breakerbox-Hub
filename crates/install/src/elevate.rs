//! Windows' permission: whether a folder needs it, and running a program
//! with it.

use crate::wide;
use std::io;
use std::path::Path;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Whether this program is running with Windows' permission to change the
/// whole PC.
pub fn is_elevated() -> bool {
    // SAFETY: the token handle is closed before returning; the struct is
    // passed with its size.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        CloseHandle(token);
        read != 0 && elevation.TokenIsElevated != 0
    }
}

/// Whether this program may write in `dir` as it is running now. The
/// folder needn't exist yet: the nearest one above it that does is tried.
/// Nothing is left behind.
pub fn can_write_in(dir: &Path) -> bool {
    let Some(existing) = dir.ancestors().find(|folder| folder.is_dir()) else { return false };
    let trial = existing.join(format!(".breakerbox-setup-{}", std::process::id()));
    let made = std::fs::create_dir(&trial).is_ok();
    let _ = std::fs::remove_dir(&trial);
    made
}

/// Starts a program with Windows' permission (Windows asks the user)
/// and doesn't wait for it. An error if the user said no.
pub fn start_elevated(program: &Path, arguments: &str) -> io::Result<()> {
    let (verb, program, arguments) = (wide("runas"), wide(program), wide(arguments));
    // SAFETY: as in `run_elevated`; no process handle is asked for, so
    // there is none to close.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let mut run: SHELLEXECUTEINFOW = std::mem::zeroed();
        run.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        run.lpVerb = verb.as_ptr();
        run.lpFile = program.as_ptr();
        run.lpParameters = arguments.as_ptr();
        run.nShow = SW_SHOWNORMAL;
        let done = if ShellExecuteExW(&mut run) == 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
        if started.is_ok() {
            CoUninitialize();
        }
        done
    }
}

/// Starts a program with Windows' permission (Windows asks the user), and
/// waits for it. Gives back the program's exit code; an error if the user
/// said no.
pub fn run_elevated(program: &Path, arguments: &str) -> io::Result<u32> {
    let (verb, program, arguments) = (wide("runas"), wide(program), wide(arguments));
    // SAFETY: the struct is zeroed, sized and filled with zero-ended
    // strings that outlive the call; the process handle is closed.
    // Windows' shell objects (COM) are started on this thread first, as
    // Windows advises for this call, and ended again only if this call
    // is the one that got them started.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let mut run: SHELLEXECUTEINFOW = std::mem::zeroed();
        run.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        run.fMask = SEE_MASK_NOCLOSEPROCESS;
        run.lpVerb = verb.as_ptr();
        run.lpFile = program.as_ptr();
        run.lpParameters = arguments.as_ptr();
        run.nShow = SW_SHOWNORMAL;
        let done = if ShellExecuteExW(&mut run) == 0 || run.hProcess.is_null() {
            Err(io::Error::last_os_error())
        } else {
            WaitForSingleObject(run.hProcess, INFINITE);
            let mut code = 1u32;
            GetExitCodeProcess(run.hProcess, &mut code);
            CloseHandle(run.hProcess);
            Ok(code)
        };
        if started.is_ok() {
            CoUninitialize();
        }
        done
    }
}
