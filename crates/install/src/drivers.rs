//! The two drivers Setup offers to add, which stay their makers' own:
//! each has its own line in Windows' list of installed apps, and other
//! programs may use them too.

use crate::registry::{Hive, Key};

/// Whether PawnIO is on this PC already.
pub fn pawnio_is_there() -> bool {
    Key { hive: Hive::LocalMachine, path: r"SYSTEM\CurrentControlSet\Services\PawnIO".to_string() }.exists()
}

/// Whether usbip-win2 is on this PC already, whichever version.
pub fn usbip_is_there() -> bool {
    Key { hive: Hive::LocalMachine, path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{199505b0-b93d-4521-a8c7-897818e0205a}_is1".to_string() }.exists()
}

/// What each installer is told so that it works without a window of its own.
pub const PAWNIO_ARGUMENTS: &[&str] = &["-install", "-silent"];
pub const USBIP_ARGUMENTS: &[&str] = &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/TYPE=compact", "/TASKS=vcredist"];

const USBIP_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{199505b0-b93d-4521-a8c7-897818e0205a}_is1";

/// A driver someone else made that Breakerbox can use: whether it is on
/// this PC, and whether Breakerbox can add or remove it from here.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub key: &'static str,
    pub name: &'static str,
    /// What Breakerbox uses it for.
    pub what: &'static str,
    pub there: bool,
    /// Its own installer was left beside Breakerbox by Setup.
    pub can_add: bool,
    pub can_remove: bool,
}

/// The extra drivers, for the About page. Razer's is only listed when
/// it is there: it comes with Razer Synapse and goes with it.
pub fn extras(dir: &std::path::Path) -> Vec<Extra> {
    let service = |name: &str| Key { hive: Hive::LocalMachine, path: format!(r"SYSTEM\CurrentControlSet\Services\{name}") }.exists();
    let kept = |file: &str| dir.join(file).is_file();
    let (pawnio, usbip) = (pawnio_is_there(), usbip_is_there());
    let mut all = vec![
        Extra { key: "pawnio", name: "PawnIO", what: "Processor temperature, memory lights and motherboard fans.", there: pawnio, can_add: !pawnio && kept(crate::PAWNIO_SETUP_FILE), can_remove: pawnio && (kept(crate::PAWNIO_SETUP_FILE) || removal("pawnio").is_some()) },
        Extra { key: "usbip", name: "usbip-win2", what: "Microphone effects and sound channels.", there: usbip, can_add: !usbip && kept(crate::USBIP_SETUP_FILE), can_remove: usbip && removal("usbip").is_some() },
    ];
    if service("RzCommon") {
        all.push(Extra { key: "razer", name: "Razer's device drivers", what: "Came with Razer Synapse, and go when Synapse is uninstalled.", there: true, can_add: false, can_remove: false });
    }
    all
}

/// The program and words that take a driver off this PC, from Windows'
/// own list of installed apps.
fn removal(key: &str) -> Option<(String, String)> {
    let path = match key {
        "usbip" => USBIP_KEY.to_string(),
        "pawnio" => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO".to_string(),
        _ => return None,
    };
    command(&Key { hive: Hive::LocalMachine, path }.text("UninstallString")?)
}

/// A line as Windows keeps it, taken apart: the program, and what it is told.
fn command(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    let (program, told) = match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => line.split_at(line.to_ascii_lowercase().find(".exe")? + 4),
    };
    (!program.is_empty()).then(|| (program.to_string(), told.trim().to_string()))
}

/// Whether Windows finds a file signed by a publisher it trusts, and
/// unchanged since. Asked before a driver's installer left beside
/// Breakerbox is run with Windows' permission: in a folder of the
/// user's own, any program could have put another file there. Nothing
/// is fetched from the internet for the check.
pub fn signed(file: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::WinTrust::{WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WinVerifyTrust};
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: both structs are zeroed and then given their sizes and the
    // path, which outlives both calls; the state Windows keeps between
    // them is closed by the second.
    unsafe {
        let mut about: WINTRUST_FILE_INFO = std::mem::zeroed();
        about.cbStruct = std::mem::size_of::<WINTRUST_FILE_INFO>() as u32;
        about.pcwszFilePath = wide.as_ptr();
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut about;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let window = windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        let found = WinVerifyTrust(window.cast(), &mut action, (&raw mut data).cast());
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(window.cast(), &mut action, (&raw mut data).cast());
        found == 0
    }
}

/// Adds a driver with its own installer, the one Setup left beside
/// Breakerbox. Windows asks first. Says whether the PC wants a restart.
pub fn add_extra(key: &str, dir: &std::path::Path) -> Result<bool, String> {
    let (file, told) = match key {
        "pawnio" => (crate::PAWNIO_SETUP_FILE, PAWNIO_ARGUMENTS),
        "usbip" => (crate::USBIP_SETUP_FILE, USBIP_ARGUMENTS),
        _ => return Err("Breakerbox can't add that one.".into()),
    };
    let installer = dir.join(file);
    if !installer.is_file() {
        return Err("Its installer isn't beside Breakerbox. Run Breakerbox Hub Setup again to put it there.".into());
    }
    if !signed(&installer) {
        return Err("Its installer has been changed since Setup put it there, so it wasn't run. Run Breakerbox Hub Setup again.".into());
    }
    match crate::run_elevated(&installer, &told.join(" ")) {
        Ok(0) => Ok(key == "usbip"),
        Ok(3010) => Ok(true),
        Ok(code) => Err(format!("Its installer stopped with number {code}.")),
        Err(error) => Err(format!("It wasn't installed: {error}")),
    }
}

/// Takes a driver off this PC with its own uninstaller. Windows asks first.
pub fn remove_extra(key: &str, dir: &std::path::Path) -> Result<(), String> {
    let kept = dir.join(crate::PAWNIO_SETUP_FILE);
    let (program, told) = if key == "pawnio" && kept.is_file() && signed(&kept) {
        (kept.to_string_lossy().into_owned(), "-uninstall -silent".to_string())
    } else {
        let (program, told) = removal(key).ok_or("Its uninstaller wasn't found. Remove it from Windows' list of installed apps.")?;
        // usbip-win2's is told to work without windows of its own; any other is left as its maker set it.
        let told = if key == "usbip" { format!("{told} /VERYSILENT /SUPPRESSMSGBOXES /NORESTART").trim().to_string() } else { told };
        (program, told)
    };
    match crate::run_elevated(std::path::Path::new(&program), &told) {
        Ok(0 | 3010) => Ok(()),
        Ok(code) => Err(format!("Its uninstaller stopped with number {code}.")),
        Err(error) => Err(format!("It wasn't removed: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_from_windows_list_is_taken_apart() {
        assert_eq!(command(r#""C:\Program Files\USBip\unins000.exe""#), Some((r"C:\Program Files\USBip\unins000.exe".into(), String::new())));
        assert_eq!(command(r#""C:\Program Files\PawnIO\PawnIO_setup.exe" -uninstall"#), Some((r"C:\Program Files\PawnIO\PawnIO_setup.exe".into(), "-uninstall".into())));
        assert_eq!(command(r"C:\Tools\remove.exe /quiet"), Some((r"C:\Tools\remove.exe".into(), "/quiet".into())));
        assert_eq!(command("MsiExec /X{1234}"), None);
    }

    #[test]
    fn only_a_file_a_trusted_publisher_signed_counts_as_signed() {
        let dir = std::env::temp_dir().join(format!("breakerbox-signed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("not signed.exe");
        std::fs::write(&plain, b"MZ and nothing more").unwrap();
        assert!(!signed(&plain) && !signed(&dir.join("not there.exe")));
        // Windows' own programs are signed (through a catalog, which this check doesn't read) or not at all here;
        // a driver's installer carries its signature inside, as PawnIO's does when it is in this folder.
        let carried = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/pawnio/PawnIO_setup.exe");
        if carried.is_file() {
            assert!(signed(&carried), "PawnIO's installer is signed");
            let mut changed = std::fs::read(&carried).unwrap();
            let middle = changed.len() / 2;
            changed[middle] ^= 0xFF;
            let other = dir.join("changed.exe");
            std::fs::write(&other, changed).unwrap();
            assert!(!signed(&other), "one byte changed, and the signature no longer holds");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_driver_is_only_added_from_an_installer_that_is_there_and_untouched() {
        let dir = std::env::temp_dir().join(format!("breakerbox-extras-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(add_extra("pawnio", &dir).unwrap_err().contains("isn't beside Breakerbox"));
        std::fs::write(dir.join(crate::PAWNIO_SETUP_FILE), b"not PawnIO's installer").unwrap();
        assert!(add_extra("pawnio", &dir).unwrap_err().contains("has been changed"), "never run with Windows' permission");
        assert!(add_extra("something", &dir).is_err());
        let all = extras(&dir);
        assert!(all.iter().any(|one| one.key == "pawnio") && all.iter().any(|one| one.key == "usbip") && all.iter().all(|one| !(one.can_add && one.there)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
