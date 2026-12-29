//! A VST3 sound effect, loaded from its file and given sound to work on.
//! VST3 is Steinberg's way for a program to host effects other people
//! make. Breakerbox ships none of Steinberg's files: what a plugin's
//! file offers and how each call is laid out is written out here from
//! the published interface (the VST 3 SDK's `pluginterfaces`, which
//! Steinberg licenses for this use). Windows only for now.
//!
//! A plugin is loaded on one thread and stays there with its own
//! screen (`Plugin`, `Controls`); its sound half goes to the thread the
//! sound is on (`Sound`). Its settings are its own bytes, read and
//! given back as it wrote them.

/// One of VST3's sixteen-byte names for an interface or a class, from
/// the four numbers its documents give, laid out as Windows has them.
pub const fn uid(a: u32, b: u32, c: u32, d: u32) -> [u8; 16] {
    let (a, c, d) = (a.to_le_bytes(), c.to_be_bytes(), d.to_be_bytes());
    let (high, low) = (((b >> 16) as u16).to_le_bytes(), (b as u16).to_le_bytes());
    [a[0], a[1], a[2], a[3], high[0], high[1], low[0], low[1], c[0], c[1], c[2], c[3], d[0], d[1], d[2], d[3]]
}

pub const FUNKNOWN: [u8; 16] = uid(0x0000_0000, 0x0000_0000, 0xC000_0000, 0x0000_0046);
pub const IPLUGIN_FACTORY: [u8; 16] = uid(0x7A4D_811C, 0x5211_4A1F, 0xAED9_D2EE, 0x0B43_BF9F);
pub const ICOMPONENT: [u8; 16] = uid(0xE831_FF31, 0xF2D5_4301, 0x928E_BBEE, 0x2569_7802);
pub const IAUDIO_PROCESSOR: [u8; 16] = uid(0x4204_3F99, 0xB7DA_453C, 0xA569_E79D, 0x9AAE_C33D);
pub const IHOST_APPLICATION: [u8; 16] = uid(0x58E5_95CC, 0xDB2D_4969, 0x8B6A_AF8C, 0x36A6_64E5);
pub const IEDIT_CONTROLLER: [u8; 16] = uid(0xDCD7_BBE3, 0x7742_448D, 0xA874_AACC, 0x979C_759E);
pub const ICONNECTION_POINT: [u8; 16] = uid(0x70A4_156F, 0x6E6E_4026, 0x9891_48BF, 0xAA60_D8D1);
pub const ICOMPONENT_HANDLER: [u8; 16] = uid(0x93A0_BEA3, 0x0BD0_45DB, 0x8E89_0B0C, 0xC1E4_6AC6);
pub const IPARAMETER_CHANGES: [u8; 16] = uid(0xA477_9663, 0x0BB6_4A56, 0xB443_84A8, 0x466F_EB9D);
pub const IPARAM_VALUE_QUEUE: [u8; 16] = uid(0x0126_3A18, 0xED07_4F6F, 0x98C9_D356, 0x4686_F9BA);
pub const IBSTREAM: [u8; 16] = uid(0xC3BF_6EA2, 0x3099_4752, 0x9B6B_F990, 0x1EE3_3E9B);

/// What a plugin says about one of its controls.
#[repr(C)]
pub struct ParameterInfo {
    pub id: u32,
    pub title: [u16; 128],
    pub short_title: [u16; 128],
    pub units: [u16; 128],
    pub steps: i32,
    pub usual: f64,
    pub unit: i32,
    pub flags: i32,
}

/// A plugin's screen: where it is and how big, in dots.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// What a plugin's file says about one thing it can make.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClassInfo {
    pub cid: [u8; 16],
    pub cardinality: i32,
    pub category: [u8; 32],
    pub name: [u8; 64],
}

/// What a plugin says about one of its ways in or out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BusInfo {
    pub media: i32,
    pub direction: i32,
    pub channels: i32,
    pub name: [u16; 128],
    pub kind: i32,
    pub flags: u32,
}

/// How sound will be handed over: told once, before any is.
#[repr(C)]
pub struct ProcessSetup {
    pub mode: i32,
    pub sample_size: i32,
    pub most_frames: i32,
    pub rate: f64,
}

/// One way in or out for one round: its channels, each a row of numbers.
#[repr(C)]
pub struct AudioBus {
    pub channels: i32,
    pub silent: u64,
    pub buffers: *mut *mut f32,
}

/// One round of sound.
#[repr(C)]
pub struct ProcessData {
    pub mode: i32,
    pub sample_size: i32,
    pub frames: i32,
    pub inputs_count: i32,
    pub outputs_count: i32,
    pub inputs: *mut AudioBus,
    pub outputs: *mut AudioBus,
    pub changes_in: *mut std::ffi::c_void,
    pub changes_out: *mut std::ffi::c_void,
    pub events_in: *mut std::ffi::c_void,
    pub events_out: *mut std::ffi::c_void,
    pub context: *mut std::ffi::c_void,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Controls, Plugin, Sound};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_layouts_are_as_vst3_gives_them_on_a_64_bit_pc() {
        // The first number's bytes turned round, the second in two halves each turned round, the rest as written.
        assert_eq!(IPLUGIN_FACTORY, [0x1C, 0x81, 0x4D, 0x7A, 0x11, 0x52, 0x1F, 0x4A, 0xAE, 0xD9, 0xD2, 0xEE, 0x0B, 0x43, 0xBF, 0x9F]);
        assert_eq!(FUNKNOWN, [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
        assert_eq!((std::mem::size_of::<ClassInfo>(), std::mem::size_of::<BusInfo>(), std::mem::size_of::<ParameterInfo>()), (116, 276, 792));
        if std::mem::size_of::<usize>() == 8 {
            assert_eq!((std::mem::size_of::<ProcessSetup>(), std::mem::size_of::<AudioBus>(), std::mem::size_of::<ProcessData>()), (24, 24, 80));
        }
    }
}
