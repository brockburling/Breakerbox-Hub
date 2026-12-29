//! Background blur through NVIDIA's video effects, where the PC has
//! them installed (an RTX card and NVIDIA's own runtime, which Camera
//! Hub and NVIDIA Broadcast install). Breakerbox ships none of it: the
//! runtime is found where NVIDIA put it and loaded when first needed.
//! Written from NVIDIA's published headers (MIT).

use crate::Frame;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::core::{HSTRING, PCSTR};

/// NVIDIA's picture, as its header lays it out.
#[repr(C)]
struct Image {
    width: u32,
    height: u32,
    pitch: i32,
    pixel_format: i32,
    component_type: i32,
    pixel_bytes: u8,
    component_bytes: u8,
    num_components: u8,
    planar: u8,
    gpu_mem: u8,
    colorspace: u8,
    reserved: [u8; 2],
    pixels: *mut c_void,
    delete_ptr: *mut c_void,
    delete_proc: Option<unsafe extern "C" fn(*mut c_void)>,
    buffer_bytes: u64,
}

impl Image {
    fn empty() -> Image {
        // SAFETY: all zeroes is NVIDIA's own "no picture yet".
        unsafe { std::mem::zeroed() }
    }
}

const FORMAT_A: i32 = 2;
const FORMAT_BGR: i32 = 5;
const FORMAT_RGBA: i32 = 6;
const FORMAT_YUV420: i32 = 10;
/// Brightness first, then the two colors side by side.
const LAYOUT_NV12: u32 = 7;
/// The kind of color webcams use (the older sums, black at 16 and white
/// at 235), colors measured between dots.
const COLORS_NV12: u8 = 0x08;
const TYPE_U8: i32 = 1;
const CHUNKY: u32 = 0;
const ON_CPU: u32 = 0;
const ON_GPU: u32 = 1;

type Effect = *mut c_void;
type Stream = *mut c_void;
type Status = i32;

/// The calls used, found in NVIDIA's two libraries.
struct Calls {
    image_init: unsafe extern "C" fn(*mut Image, u32, u32, i32, *mut c_void, i32, i32, u32, u32) -> Status,
    image_alloc: unsafe extern "C" fn(*mut Image, u32, u32, i32, i32, u32, u32, u32) -> Status,
    image_dealloc: unsafe extern "C" fn(*mut Image),
    image_transfer: unsafe extern "C" fn(*const Image, *mut Image, f32, Stream, *mut Image) -> Status,
    error_text: Option<unsafe extern "C" fn(Status) -> *const c_char>,
    create: unsafe extern "C" fn(*const c_char, *mut Effect) -> Status,
    destroy: unsafe extern "C" fn(Effect),
    set_u32: unsafe extern "C" fn(Effect, *const c_char, u32) -> Status,
    set_f32: unsafe extern "C" fn(Effect, *const c_char, f32) -> Status,
    set_image: unsafe extern "C" fn(Effect, *const c_char, *mut Image) -> Status,
    set_string: unsafe extern "C" fn(Effect, *const c_char, *const c_char) -> Status,
    set_stream: unsafe extern "C" fn(Effect, *const c_char, Stream) -> Status,
    load: unsafe extern "C" fn(Effect) -> Status,
    run: unsafe extern "C" fn(Effect, i32) -> Status,
    stream_create: unsafe extern "C" fn(*mut Stream) -> Status,
    stream_destroy: unsafe extern "C" fn(Stream) -> Status,
    /// Newer runtimes keep what they remember between pictures in a
    /// state the caller holds.
    allocate_state: Option<unsafe extern "C" fn(Effect, *mut *mut c_void) -> Status>,
    deallocate_state: Option<unsafe extern "C" fn(Effect, *mut c_void) -> Status>,
    set_states: Option<unsafe extern "C" fn(Effect, *const c_char, *mut *mut c_void) -> Status>,
}

/// `Program Files`, as Windows itself says.
fn program_files() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: Windows hands back a zero-ended path, which is copied and
    // then freed the way Windows says to.
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let path = found.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(found.0 as *const _));
        path.map(PathBuf::from)
    }
}

/// Where NVIDIA's video effects are installed, if they are.
pub fn folder() -> Option<PathBuf> {
    let programs = program_files()?;
    // Any program can change what this says, and Breakerbox runs with
    // Windows' permission: only a folder that takes that permission to
    // write in is loaded from.
    let named = std::env::var_os("NV_VIDEO_EFFECTS_PATH").map(PathBuf::from).filter(|folder| breakerbox_core::within(folder, &programs));
    let usual = programs.join("NVIDIA Corporation").join("NVIDIA Video Effects");
    named.into_iter().chain([usual]).find(|folder| folder.join("NVVideoEffects.dll").is_file() && folder.join("NVCVImage.dll").is_file())
}

/// Whether background blur can be offered on this PC.
pub fn installed() -> bool {
    folder().is_some()
}

fn library(path: &std::path::Path) -> Result<HMODULE, String> {
    // Its own folder is searched for what it needs in turn.
    // SAFETY: a zero-ended path that lives through the call.
    unsafe { LoadLibraryExW(&HSTRING::from(path.as_os_str()), None, LOAD_WITH_ALTERED_SEARCH_PATH) }.map_err(|err| format!("{} wouldn't load: {}", path.display(), err.message()))
}

/// One call's address, as whatever kind of call the caller says it is.
///
/// # Safety
/// `T` must be the `extern "C"` function type NVIDIA's header gives for
/// `name`.
unsafe fn found<T: Copy>(library: HMODULE, name: &CStr) -> Option<T> {
    // SAFETY: a zero-ended name; the address is only turned into the
    // function type the caller vouches for, which is pointer-sized.
    unsafe {
        let address = GetProcAddress(library, PCSTR(name.as_ptr().cast()))?;
        Some(std::mem::transmute_copy::<unsafe extern "system" fn() -> isize, T>(&address))
    }
}

/// # Safety
/// As `found`.
unsafe fn needed<T: Copy>(library: HMODULE, name: &CStr) -> Result<T, String> {
    // SAFETY: passed on.
    unsafe { found(library, name) }.ok_or_else(|| format!("NVIDIA's video effects here lack {}.", name.to_string_lossy()))
}

/// Background blur, set up for one picture size. Made, used and let go
/// of on one thread.
pub struct Blur {
    calls: Calls,
    stream: Stream,
    mask_effect: Effect,
    blur_effect: Effect,
    state: *mut c_void,
    source: Image,
    mask: Image,
    blurred: Image,
    spare: Image,
    size: (u32, u32),
}

impl Blur {
    /// Loads NVIDIA's runtime and its models for pictures of this size.
    /// Takes a few seconds the first time.
    ///
    /// Boxed: NVIDIA is told where the pictures are, so they must stay
    /// where they were made.
    pub fn new(width: u32, height: u32) -> Result<Box<Blur>, String> {
        let folder = folder().ok_or("NVIDIA's video effects aren't installed on this PC.")?;
        let (images, effects) = (library(&folder.join("NVCVImage.dll"))?, library(&folder.join("NVVideoEffects.dll"))?);
        // SAFETY: each name is given the function type NVIDIA's header
        // gives it.
        let calls = unsafe {
            Calls {
                image_init: needed(images, c"NvCVImage_Init")?,
                image_alloc: needed(images, c"NvCVImage_Alloc")?,
                image_dealloc: needed(images, c"NvCVImage_Dealloc")?,
                image_transfer: needed(images, c"NvCVImage_Transfer")?,
                error_text: found(images, c"NvCV_GetErrorStringFromCode"),
                create: needed(effects, c"NvVFX_CreateEffect")?,
                destroy: needed(effects, c"NvVFX_DestroyEffect")?,
                set_u32: needed(effects, c"NvVFX_SetU32")?,
                set_f32: needed(effects, c"NvVFX_SetF32")?,
                set_image: needed(effects, c"NvVFX_SetImage")?,
                set_string: needed(effects, c"NvVFX_SetString")?,
                set_stream: needed(effects, c"NvVFX_SetCudaStream")?,
                load: needed(effects, c"NvVFX_Load")?,
                run: needed(effects, c"NvVFX_Run")?,
                stream_create: needed(effects, c"NvVFX_CudaStreamCreate")?,
                stream_destroy: needed(effects, c"NvVFX_CudaStreamDestroy")?,
                allocate_state: found(effects, c"NvVFX_AllocateState"),
                deallocate_state: found(effects, c"NvVFX_DeallocateState"),
                set_states: found(effects, c"NvVFX_SetStateObjectHandleArray"),
            }
        };
        let models = CString::new(folder.join("models").to_string_lossy().into_owned()).map_err(|_| "NVIDIA's folder has a name that can't be passed on.")?;
        let mut blur = Box::new(Blur {
            calls,
            stream: std::ptr::null_mut(),
            mask_effect: std::ptr::null_mut(),
            blur_effect: std::ptr::null_mut(),
            state: std::ptr::null_mut(),
            source: Image::empty(),
            mask: Image::empty(),
            blurred: Image::empty(),
            spare: Image::empty(),
            size: (width, height),
        });
        // SAFETY: NVIDIA's calls, in the order its guide gives, with
        // pointers that live in `blur` for as long as the effects do.
        // Whatever was made is let go of by `Drop` if a step fails.
        unsafe {
            let c = &blur.calls;
            let ok = |what: &str, status: Status| said(c.error_text, what, status);
            ok("starting the graphics card's work", (c.stream_create)(&mut blur.stream))?;
            ok("making room for the picture", (c.image_alloc)(&mut blur.source, width, height, FORMAT_BGR, TYPE_U8, CHUNKY, ON_GPU, 1))?;
            ok("making room for the outline", (c.image_alloc)(&mut blur.mask, width, height, FORMAT_A, TYPE_U8, CHUNKY, ON_GPU, 1))?;
            ok("making room for the blurred picture", (c.image_alloc)(&mut blur.blurred, width, height, FORMAT_BGR, TYPE_U8, CHUNKY, ON_GPU, 1))?;
            // Finding the person.
            ok("setting up person finding", (c.create)(c"GreenScreen".as_ptr(), &mut blur.mask_effect))?;
            ok("pointing at NVIDIA's models", (c.set_string)(blur.mask_effect, c"ModelDir".as_ptr(), models.as_ptr()))?;
            // 1: the quicker of its two ways.
            ok("choosing the quick way", (c.set_u32)(blur.mask_effect, c"Mode".as_ptr(), 1))?;
            ok("setting up person finding", (c.set_stream)(blur.mask_effect, c"CudaStream".as_ptr(), blur.stream))?;
            ok("setting up person finding", (c.set_image)(blur.mask_effect, c"SrcImage0".as_ptr(), &mut blur.source))?;
            ok("setting up person finding", (c.set_image)(blur.mask_effect, c"DstImage0".as_ptr(), &mut blur.mask))?;
            ok("loading person finding", (c.load)(blur.mask_effect))?;
            if let Some(allocate) = c.allocate_state {
                ok("setting up person finding", allocate(blur.mask_effect, &mut blur.state))?;
            }
            // Blurring what isn't the person.
            ok("setting up the blur", (c.create)(c"BackgroundBlur".as_ptr(), &mut blur.blur_effect))?;
            ok("setting up the blur", (c.set_stream)(blur.blur_effect, c"CudaStream".as_ptr(), blur.stream))?;
            ok("setting up the blur", (c.set_image)(blur.blur_effect, c"SrcImage0".as_ptr(), &mut blur.source))?;
            ok("setting up the blur", (c.set_image)(blur.blur_effect, c"SrcImage1".as_ptr(), &mut blur.mask))?;
            ok("setting up the blur", (c.set_image)(blur.blur_effect, c"DstImage0".as_ptr(), &mut blur.blurred))?;
            ok("loading the blur", (c.load)(blur.blur_effect))?;
        }
        Ok(blur)
    }

    /// The picture size this was set up for.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Blurs everything in the picture but the person. `strength` runs
    /// from 0 to 1.
    pub fn run(&mut self, frame: &mut Frame, strength: f32) -> Result<(), String> {
        if (frame.width, frame.height) != self.size || frame.rgba.len() < (frame.width * frame.height * 4) as usize {
            return Err("The picture changed size.".to_string());
        }
        // SAFETY: `ours` describes the frame's own bytes, which live
        // through these calls; the rest are the pictures made in `new`.
        unsafe {
            let c = &self.calls;
            let text = c.error_text;
            let mut ours = Image::empty();
            said(text, "handing over the picture", (c.image_init)(&mut ours, frame.width, frame.height, (frame.width * 4) as i32, frame.rgba.as_mut_ptr().cast(), FORMAT_RGBA, TYPE_U8, CHUNKY, ON_CPU))?;
            said(text, "handing over the picture", (c.image_transfer)(&ours, &mut self.source, 1.0, self.stream, &mut self.spare))?;
            if let (Some(set_states), false) = (c.set_states, self.state.is_null()) {
                said(text, "finding the person", set_states(self.mask_effect, c"State".as_ptr(), &mut self.state))?;
            }
            said(text, "finding the person", (c.run)(self.mask_effect, 0))?;
            said(text, "blurring", (c.set_f32)(self.blur_effect, c"Strength".as_ptr(), strength.clamp(0.0, 1.0)))?;
            said(text, "blurring", (c.run)(self.blur_effect, 0))?;
            said(text, "taking the picture back", (c.image_transfer)(&self.blurred, &mut ours, 1.0, self.stream, &mut self.spare))?;
        }
        // Every dot solid, whatever came back in the fourth byte.
        self.solid(frame);
        Ok(())
    }

    /// The same, for a picture in NV12 (the brightness of every dot,
    /// then the color of every two-by-two square, no gaps): the graphics
    /// card turns it into colors and back, which costs the processor
    /// next to nothing.
    pub fn run_nv12(&mut self, nv12: &mut [u8], wide: u32, high: u32, strength: f32) -> Result<(), String> {
        if (wide, high) != self.size || nv12.len() < (wide * high * 3 / 2) as usize {
            return Err("The picture changed size.".to_string());
        }
        // SAFETY: `ours` describes the caller's own bytes, which live
        // through these calls; the rest are the pictures made in `new`.
        unsafe {
            let c = &self.calls;
            let text = c.error_text;
            let mut ours = Image::empty();
            said(text, "handing over the picture", (c.image_init)(&mut ours, wide, high, wide as i32, nv12.as_mut_ptr().cast(), FORMAT_YUV420, TYPE_U8, LAYOUT_NV12, ON_CPU))?;
            ours.colorspace = COLORS_NV12;
            said(text, "handing over the picture", (c.image_transfer)(&ours, &mut self.source, 1.0, self.stream, &mut self.spare))?;
            if let (Some(set_states), false) = (c.set_states, self.state.is_null()) {
                said(text, "finding the person", set_states(self.mask_effect, c"State".as_ptr(), &mut self.state))?;
            }
            said(text, "finding the person", (c.run)(self.mask_effect, 0))?;
            said(text, "blurring", (c.set_f32)(self.blur_effect, c"Strength".as_ptr(), strength.clamp(0.0, 1.0)))?;
            said(text, "blurring", (c.run)(self.blur_effect, 0))?;
            said(text, "taking the picture back", (c.image_transfer)(&self.blurred, &mut ours, 1.0, self.stream, &mut self.spare))?;
        }
        Ok(())
    }

    /// Puts a picture behind the person in place of what is there.
    /// Both are NV12 of the size this was set up for; the background is
    /// left as it is. The person is found on the graphics card; the two
    /// are mixed here, dot by dot, by how much of each dot is the person.
    pub fn run_picture_nv12(&mut self, nv12: &mut [u8], wide: u32, high: u32, background: &[u8]) -> Result<(), String> {
        let dots = (wide * high) as usize;
        if (wide, high) != self.size || nv12.len() < dots * 3 / 2 || background.len() < dots * 3 / 2 {
            return Err("The picture changed size.".to_string());
        }
        let mut outline = vec![0u8; dots];
        // SAFETY: `ours` and `theirs` describe the caller's bytes and
        // `outline`'s, which live through these calls; the rest are the
        // pictures made in `new`.
        unsafe {
            let c = &self.calls;
            let text = c.error_text;
            let mut ours = Image::empty();
            said(text, "handing over the picture", (c.image_init)(&mut ours, wide, high, wide as i32, nv12.as_mut_ptr().cast(), FORMAT_YUV420, TYPE_U8, LAYOUT_NV12, ON_CPU))?;
            ours.colorspace = COLORS_NV12;
            said(text, "handing over the picture", (c.image_transfer)(&ours, &mut self.source, 1.0, self.stream, &mut self.spare))?;
            if let (Some(set_states), false) = (c.set_states, self.state.is_null()) {
                said(text, "finding the person", set_states(self.mask_effect, c"State".as_ptr(), &mut self.state))?;
            }
            said(text, "finding the person", (c.run)(self.mask_effect, 0))?;
            let mut theirs = Image::empty();
            said(text, "taking the outline back", (c.image_init)(&mut theirs, wide, high, wide as i32, outline.as_mut_ptr().cast(), FORMAT_A, TYPE_U8, CHUNKY, ON_CPU))?;
            said(text, "taking the outline back", (c.image_transfer)(&self.mask, &mut theirs, 1.0, self.stream, &mut self.spare))?;
        }
        mix_nv12(nv12, background, &outline, wide as usize, high as usize);
        Ok(())
    }

    fn solid(&self, frame: &mut Frame) {
        for dot in frame.rgba.as_chunks_mut::<4>().0 {
            dot[3] = 255;
        }
    }
}

/// Mixes two NV12 pictures of one size: where `outline` is 255 the
/// first stays, where it is 0 the second shows, and in between a share
/// of each. The colors, kept once for every two-by-two square, go by
/// the square's first dot.
pub fn mix_nv12(front: &mut [u8], behind: &[u8], outline: &[u8], wide: usize, high: usize) {
    let dots = wide * high;
    let mixed = |ours: u8, theirs: u8, share: u8| ((u32::from(ours) * u32::from(share) + u32::from(theirs) * u32::from(255 - share) + 127) / 255) as u8;
    for at in 0..dots {
        front[at] = mixed(front[at], behind[at], outline[at]);
    }
    for row in 0..high / 2 {
        for column in 0..wide / 2 {
            let share = outline[row * 2 * wide + column * 2];
            let at = dots + row * wide + column * 2;
            front[at] = mixed(front[at], behind[at], share);
            front[at + 1] = mixed(front[at + 1], behind[at + 1], share);
        }
    }
}

fn said(error_text: Option<unsafe extern "C" fn(Status) -> *const c_char>, what: &str, status: Status) -> Result<(), String> {
    if status == 0 {
        return Ok(());
    }
    // SAFETY: NVIDIA gives back a zero-ended text of its own, or null.
    let why = error_text.map(|text| unsafe { text(status) }).filter(|text| !text.is_null()).map(|text| unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned());
    Err(match why {
        Some(why) => format!("NVIDIA's video effects failed while {what}: {why} ({status})."),
        None => format!("NVIDIA's video effects failed while {what} ({status})."),
    })
}

impl Drop for Blur {
    fn drop(&mut self) {
        // SAFETY: each thing is let go of once, by the call that goes
        // with the one that made it; what was never made is skipped.
        unsafe {
            let c = &self.calls;
            if let (Some(deallocate), false, false) = (c.deallocate_state, self.state.is_null(), self.mask_effect.is_null()) {
                deallocate(self.mask_effect, self.state);
            }
            for effect in [self.blur_effect, self.mask_effect] {
                if !effect.is_null() {
                    (c.destroy)(effect);
                }
            }
            for image in [&mut self.source, &mut self.mask, &mut self.blurred, &mut self.spare] {
                (c.image_dealloc)(image);
            }
            if !self.stream.is_null() {
                (c.stream_destroy)(self.stream);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_pictures_are_mixed_by_the_outline() {
        // Four dots by two: the left half is the person, the right half isn't.
        let (wide, high) = (4, 2);
        let mut front = vec![200u8; 8];
        front.extend([100u8; 4]);
        let mut behind = vec![50u8; 8];
        behind.extend([180u8; 4]);
        let outline = [255, 255, 0, 0, 255, 255, 0, 0];
        mix_nv12(&mut front, &behind, &outline, wide, high);
        assert_eq!(front, [200, 200, 50, 50, 200, 200, 50, 50, 100, 100, 180, 180]);
        // Half and half lands between the two.
        let mut front = vec![200u8; 12];
        mix_nv12(&mut front, &[100u8; 12], &[128u8; 8], wide, high);
        assert!(front.iter().all(|dot| (149..=151).contains(dot)), "{front:?}");
    }
}
