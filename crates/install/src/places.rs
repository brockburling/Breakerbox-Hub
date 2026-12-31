//! Every place an install touches.

use crate::registry::{Hive, Key};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesCommon, FOLDERID_ProgramFilesX86, FOLDERID_Programs, FOLDERID_PublicDesktop, FOLDERID_RoamingAppData,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath,
};
use windows::core::GUID;

/// Breakerbox's line in Windows' list of installed apps.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Breakerbox Hub";
/// Its line up to 0.22, when it was plain "Breakerbox".
pub const OLD_UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Breakerbox";
/// The user's own list of programs Windows starts at sign-in.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Who an install is for. One made with Windows' permission is for every
/// user of the PC; one made without is for the user who made it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    ThisUser,
    AllUsers,
}

/// Every place an install touches. The real ones come from `real`; tests
/// name their own.
#[derive(Clone, PartialEq, Debug)]
pub struct Places {
    /// The install folder.
    pub dir: PathBuf,
    pub scope: Scope,
    /// Breakerbox's line in Windows' list of installed apps.
    pub uninstall_key: Key,
    /// The Start menu folder the shortcut goes in.
    pub start_menu: PathBuf,
    /// The Desktop folder, when a shortcut is wanted there.
    pub desktop: Option<PathBuf>,
    /// The start-up list "Start with Windows" writes to (the uninstaller
    /// clears Breakerbox's line from it).
    pub run: Key,
    /// Where Breakerbox keeps the user's settings.
    pub settings_dir: PathBuf,
    /// The running Breakerbox to talk to: `main` for the real one.
    pub instance: String,
}

/// One of Windows' own folders.
fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: Windows hands back a zero-ended path, which is copied and
    // then freed the way Windows says to.
    unsafe {
        let found = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(io::Error::other)?;
        let mut length = 0;
        while *found.0.add(length) != 0 {
            length += 1;
        }
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(found.0, length));
        CoTaskMemFree(Some(found.0 as *const core::ffi::c_void));
        Ok(PathBuf::from(path))
    }
}

/// `Program Files`, where programs for every user go.
pub fn program_files() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_ProgramFiles)
}

/// `Common Files`, where programs put what they share: plugins, say.
/// Asked of Windows itself: what `CommonProgramFiles` says can be changed
/// without Windows' permission.
pub fn common_files() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_ProgramFilesCommon)
}

/// The folders for programs, asked of Windows itself for the same reason.
pub fn program_folders() -> Vec<PathBuf> {
    [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86].into_iter().filter_map(|folder| known_folder(folder).ok()).collect()
}

/// The folder and version of a Breakerbox that Setup installed earlier,
/// if there is one: this user's first, then the whole PC's.
pub fn installed_at() -> Option<(PathBuf, String)> {
    [Hive::CurrentUser, Hive::LocalMachine].into_iter().find_map(|hive| {
        let key = Key { hive, path: UNINSTALL_KEY.to_string() };
        let dir = key.text("InstallLocation").filter(|dir| !dir.is_empty())?;
        Some((PathBuf::from(dir), key.text("DisplayVersion").unwrap_or_default()))
    })
}

/// The folder of an install made under the old name, if there is one.
pub fn old_install_at() -> Option<PathBuf> {
    [Hive::CurrentUser, Hive::LocalMachine].into_iter().find_map(|hive| {
        let key = Key { hive, path: OLD_UNINSTALL_KEY.to_string() };
        key.text("InstallLocation").filter(|dir| !dir.is_empty()).map(PathBuf::from)
    })
}

impl Places {
    /// The real places for an install into `dir`.
    pub fn real(dir: &Path, scope: Scope, desktop_shortcut: bool) -> io::Result<Places> {
        let (hive, start_menu, desktop) = match scope {
            Scope::ThisUser => (Hive::CurrentUser, &FOLDERID_Programs, &FOLDERID_Desktop),
            Scope::AllUsers => (Hive::LocalMachine, &FOLDERID_CommonPrograms, &FOLDERID_PublicDesktop),
        };
        Ok(Places {
            dir: dir.to_path_buf(),
            scope,
            uninstall_key: Key { hive, path: UNINSTALL_KEY.to_string() },
            start_menu: known_folder(start_menu)?,
            desktop: if desktop_shortcut { Some(known_folder(desktop)?) } else { None },
            // Starting with Windows is each user's own choice.
            run: Key { hive: Hive::CurrentUser, path: RUN_KEY.to_string() },
            settings_dir: known_folder(&FOLDERID_RoamingAppData)?.join(breakerbox_core::NAME),
            instance: "main".to_string(),
        })
    }
}
