//! What needs Windows' shell objects: shortcuts (the Start menu's and the
//! Desktop's) and the "choose a folder" box.

use crate::wide;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellLinkW, SIGDN_FILESYSPATH, ShellLink};
use windows::core::{Interface, PCWSTR};

/// Runs something that needs Windows' shell objects (COM) on this thread.
fn with_shell<T>(work: impl FnOnce() -> windows::core::Result<T>) -> io::Result<T> {
    // SAFETY: starting and ending COM on this thread are paired: it is
    // ended only if this call is the one that got it started.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = work();
        if started.is_ok() {
            CoUninitialize();
        }
        result.map_err(io::Error::other)
    }
}

/// Makes a shortcut to a program, with the program's own icon.
pub fn create(link: &Path, target: &Path, description: &str) -> io::Result<()> {
    let (link, program, description) = (wide(link), wide(target), wide(description));
    let folder = wide(target.parent().unwrap_or(Path::new("")));
    with_shell(|| {
        // SAFETY: every string is zero-ended and outlives the calls.
        unsafe {
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shortcut.SetPath(PCWSTR(program.as_ptr()))?;
            shortcut.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
            shortcut.SetDescription(PCWSTR(description.as_ptr()))?;
            shortcut.SetIconLocation(PCWSTR(program.as_ptr()), 0)?;
            shortcut.cast::<IPersistFile>()?.Save(PCWSTR(link.as_ptr()), true)
        }
    })
}

/// The program a shortcut points at.
pub fn target(link: &Path) -> io::Result<PathBuf> {
    let link = wide(link);
    with_shell(|| {
        // SAFETY: a zero-ended name, and a buffer passed with its length.
        unsafe {
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shortcut.cast::<IPersistFile>()?.Load(PCWSTR(link.as_ptr()), STGM_READ)?;
            let mut path = [0u16; 1024];
            shortcut.GetPath(&mut path, std::ptr::null_mut(), 0)?;
            let end = path.iter().position(|&unit| unit == 0).unwrap_or(path.len());
            Ok(PathBuf::from(String::from_utf16_lossy(&path[..end])))
        }
    })
}

/// Shows Windows' own "choose a folder" box. `None` when the user backs
/// out of it.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    let title = wide(title);
    with_shell(|| {
        // SAFETY: the title is zero-ended and outlives the box; the path
        // Windows hands back is copied, then freed the way Windows says.
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.SetTitle(PCWSTR(title.as_ptr()))?;
            dialog.Show(None)?;
            let chosen = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let mut length = 0;
            while *chosen.0.add(length) != 0 {
                length += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(chosen.0, length));
            CoTaskMemFree(Some(chosen.0 as *const core::ffi::c_void));
            Ok(PathBuf::from(path))
        }
    })
    .ok()
}
