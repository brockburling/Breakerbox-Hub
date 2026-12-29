//! What is behind the person, blurred or replaced: by NVIDIA's effects
//! on the graphics card where they are installed and work, and by
//! Breakerbox's own (`person.rs`) on any other PC.

use crate::nvidia::Blur;
use crate::person::Finder;

/// Set up for one picture size. Made, used and let go of on one thread.
pub enum Behind {
    Nvidia(Box<Blur>),
    Own(Box<Finder>),
}

/// Whether to pass NVIDIA's effects by, to try our own on a PC that has them.
fn own_only() -> bool {
    std::env::var_os("BREAKERBOX_OWN_BLUR").is_some()
}

impl Behind {
    pub fn new(wide: u32, high: u32) -> Result<Behind, String> {
        if !own_only()
            && crate::nvidia::installed()
            && let Ok(blur) = Blur::new(wide, high)
        {
            return Ok(Behind::Nvidia(blur));
        }
        Ok(Behind::Own(Box::new(Finder::new(wide, high)?)))
    }

    pub fn size(&self) -> (u32, u32) {
        match self {
            Behind::Nvidia(blur) => blur.size(),
            Behind::Own(finder) => finder.size(),
        }
    }

    /// Blurs everything in an NV12 picture but the person. `strength` runs from 0 to 1.
    pub fn blur(&mut self, nv12: &mut [u8], wide: u32, high: u32, strength: f32) -> Result<(), String> {
        if let Behind::Nvidia(blur) = self {
            if blur.run_nv12(nv12, wide, high, strength).is_ok() {
                return Ok(());
            }
            *self = Behind::Own(Box::new(Finder::new(wide, high)?));
        }
        match self {
            Behind::Own(finder) => finder.run_nv12(nv12, wide, high, strength),
            Behind::Nvidia(_) => Ok(()),
        }
    }

    /// Puts a picture, NV12 of the same size, behind the person.
    pub fn replace(&mut self, nv12: &mut [u8], wide: u32, high: u32, background: &[u8]) -> Result<(), String> {
        if let Behind::Nvidia(blur) = self {
            if blur.run_picture_nv12(nv12, wide, high, background).is_ok() {
                return Ok(());
            }
            *self = Behind::Own(Box::new(Finder::new(wide, high)?));
        }
        match self {
            Behind::Own(finder) => finder.run_picture_nv12(nv12, wide, high, background),
            Behind::Nvidia(_) => Ok(()),
        }
    }
}
