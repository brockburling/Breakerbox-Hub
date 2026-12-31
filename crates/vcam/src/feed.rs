//! Breakerbox Hub's end of the picture block: opened once the camera
//! has made it (which it does when a program first uses the camera).

use crate::shared::{BLOCK_BYTES, Block};
use crate::shared::{CAMERA_NAME, CLASS_ID_TEXT, Format};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::MediaFoundation::{
    IMFVirtualCamera, MF_VERSION, MFSTARTUP_FULL, MFStartup, MFVirtualCameraAccess, MFVirtualCameraAccess_CurrentUser, MFVirtualCameraLifetime, MFVirtualCameraLifetime_Session, MFVirtualCameraType, MFVirtualCameraType_SoftwareCameraSource,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Memory::{FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile};
use windows::core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, s, w};

/// Breakerbox Camera offered to other programs, for as long as this is
/// kept. The library must be registered with Windows first.
pub struct Offered(Option<IMFVirtualCamera>);

/// Whether this Windows adds cameras to its own camera service, as
/// Windows 11 does. Without it, the camera is one that programs load.
pub fn windows_makes_cameras() -> bool {
    make_camera().is_some()
}

/// Windows' own call that makes a camera out of a program, as its header
/// (mfvirtualcamera.h) gives it.
type MakeCamera = unsafe extern "system" fn(MFVirtualCameraType, MFVirtualCameraLifetime, MFVirtualCameraAccess, PCWSTR, PCWSTR, *const GUID, u32, *mut *mut core::ffi::c_void) -> HRESULT;

/// That call, looked up when it is needed: Windows 10 doesn't have it, and
/// a program that asks for it outright doesn't start there at all.
fn make_camera() -> Option<MakeCamera> {
    // SAFETY: Windows' own library from Windows' own folder, by zero-ended
    // names; the address is given the type its header gives the call.
    unsafe {
        let library = LoadLibraryExW(w!("mfsensorgroup.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let address = GetProcAddress(library, s!("MFCreateVirtualCamera"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, MakeCamera>(address))
    }
}

impl Offered {
    pub fn start() -> Result<Offered, String> {
        let Some(make) = make_camera() else {
            // Windows 10: in the list for as long as the switch is on,
            // Breakerbox Hub running or not.
            crate::show::list()?;
            return Ok(Offered(None));
        };
        let said = |what: &str, err: windows::core::Error| format!("{what}: {}", err.message());
        // SAFETY: plain calls into Windows with zero-ended texts.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|err| said("Windows' media part wouldn't start", err))?;
            let (name, class) = (HSTRING::from(CAMERA_NAME), HSTRING::from(CLASS_ID_TEXT));
            let mut made = std::ptr::null_mut();
            make(
                MFVirtualCameraType_SoftwareCameraSource,
                // Gone again when Breakerbox Hub closes.
                MFVirtualCameraLifetime_Session,
                MFVirtualCameraAccess_CurrentUser,
                PCWSTR(name.as_ptr()),
                PCWSTR(class.as_ptr()),
                std::ptr::null(),
                0,
                &mut made,
            )
            .ok()
            .map_err(|err| said("Windows wouldn't make the camera", err))?;
            if made.is_null() {
                return Err("Windows wouldn't make the camera.".to_string());
            }
            let camera = IMFVirtualCamera::from_raw(made);
            camera.Start(None::<&windows::Win32::Media::MediaFoundation::IMFAsyncCallback>).map_err(|err| said("Windows wouldn't start the camera", err))?;
            Ok(Offered(Some(camera)))
        }
    }
}

impl Drop for Offered {
    fn drop(&mut self) {
        // SAFETY: ours, taken away as Windows asks.
        unsafe {
            match &self.0 {
                Some(camera) => {
                    let _ = camera.Remove();
                }
                None => {
                    let _ = crate::show::unlist();
                }
            }
        }
    }
}

pub struct Feed {
    block: Block,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    handle: HANDLE,
}

// SAFETY: the view and handle are only let go of in `Drop`; the block
// itself may be used from any thread.
unsafe impl Send for Feed {}
unsafe impl Sync for Feed {}

/// Leaves the size and smoothness the user chose where the camera reads
/// it. The camera takes it up the next time a program opens it.
pub fn leave_format(format: Format) -> std::io::Result<()> {
    let shared = std::env::var_os("ProgramData").ok_or_else(|| std::io::Error::other("no shared folder"))?;
    let folder = std::path::Path::new(&shared).join(Format::FOLDER);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join(Format::FILE), format.text())
}

/// Takes that away again, and its folder if nothing else is in it.
pub fn forget_format() {
    if let Some(shared) = std::env::var_os("ProgramData") {
        let folder = std::path::Path::new(&shared).join(Format::FOLDER);
        let _ = std::fs::remove_file(folder.join(Format::FILE));
        let _ = std::fs::remove_dir(folder);
    }
}

impl Feed {
    /// The block, if the camera has made it. `None` while no program
    /// has used Breakerbox Camera since Windows started its service.
    pub fn open() -> Option<Feed> {
        // The name every session sees, or the session's own (where the
        // camera was made inside an ordinary program, as a test does).
        let names = crate::shared::block_names();
        // SAFETY: a zero-ended name; the view is as big as the block
        // and kept until `Drop`.
        unsafe {
            let handle = names.iter().find_map(|name| OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &HSTRING::from(name.as_str())).ok())?;
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, BLOCK_BYTES);
            if view.Value.is_null() {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Feed { block: Block::at(view.Value.cast()), view, handle })
        }
    }

    /// How many pictures programs have asked the camera for so far.
    pub fn asks(&self) -> u32 {
        self.block.asks()
    }

    /// Sends one NV12 picture.
    pub fn write(&self, wide: u32, high: u32, nv12: &[u8]) -> bool {
        self.block.write(wide, high, nv12)
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        // SAFETY: ours, and not used again.
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs Windows 11"]
    fn windows_11_has_the_call_that_makes_a_camera_on_this_pc() {
        assert!(make_camera().is_some());
    }
}
