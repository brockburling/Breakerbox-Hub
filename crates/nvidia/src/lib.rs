//! The small wire inside an NVIDIA graphics card that its lights'
//! controller sits on (I2C), reached through NVAPI: the library NVIDIA's
//! driver puts in Windows' own folder. Breakerbox ships none of NVIDIA's
//! files. The calls NVIDIA documents in its public header are tried first
//! (`NvAPI_I2CRead`, `NvAPI_I2CWrite` and the ones for finding the card).
//! On an RTX 4080 those answer "not supported" (2026-12-22), so
//! the library's two further calls for the same wire are used then:
//! `NvAPI_I2CReadEx` and `NvAPI_I2CWriteEx`. NVIDIA's header doesn't list
//! them; that they exist, their numbers and their one extra argument are
//! known from the open project OpenRGB, which reaches cards' lights the
//! same way. A driver update could take them away: then the lights are
//! simply not found.

pub mod ene;
pub mod fans;
pub mod keeper;

use std::ffi::c_void;

/// One read or write on the card's wire, laid out as NVAPI's
/// `NV_I2C_INFO_V3` (its header packs to 8 bytes, which is what C does by
/// itself here).
#[repr(C)]
#[derive(Debug)]
pub struct Transfer {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    /// The device's address, moved up one bit, as NVAPI wants it.
    address: u8,
    register: *mut u8,
    register_len: u32,
    data: *mut u8,
    data_len: u32,
    /// "Deprecated, must be set to" this.
    speed: u32,
    speed_khz: u32,
    port: u8,
    port_is_set: u32,
}

/// NVAPI's `NVAPI_I2C_SPEED_DEPRECATED`.
const SPEED_DEPRECATED: u32 = 0xFFFF;
/// NVAPI's `NVAPI_I2C_SPEED_DEFAULT`: whatever the wire runs at now.
const SPEED_DEFAULT: u32 = 0;

/// The version NVAPI checks a `Transfer` against: its size, and 3.
pub const fn transfer_version() -> u32 {
    std::mem::size_of::<Transfer>() as u32 | (3 << 16)
}

impl Transfer {
    /// A transfer with the device at `address` (7 bits) on `port`, for
    /// the one register byte and the data given.
    fn new(port: u8, address: u8, register: &mut u8, data: &mut [u8]) -> Transfer {
        Transfer {
            version: transfer_version(),
            display_mask: 0,
            is_ddc_port: 0,
            address: address << 1,
            register,
            register_len: 1,
            data: data.as_mut_ptr(),
            data_len: data.len() as u32,
            speed: SPEED_DEPRECATED,
            speed_khz: SPEED_DEFAULT,
            port,
            port_is_set: 1,
        }
    }
}

/// A graphics card NVAPI lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    handle: *mut c_void,
    /// The chip: maker and model, as PCI numbers them.
    pub device: u32,
    /// Who built the card and which model, the same way. The low half is
    /// the builder (0x1043 is ASUS).
    pub subsystem: u32,
}

impl Card {
    /// The PCI number of the company that built the card.
    pub fn builder(&self) -> u16 {
        (self.subsystem & 0xFFFF) as u16
    }
}

/// PCI's number for ASUS.
pub const ASUS: u16 = 0x1043;

#[cfg(windows)]
pub use windows::{CardWire, Nvapi};

#[cfg(windows)]
mod windows {
    use super::{Card, Transfer};
    use std::ffi::c_void;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

    // The numbers NVAPI's public `nvapi_interface.h` gives these calls.
    const INITIALIZE: u32 = 0x0150_E828;
    const ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
    const GET_PCI_IDENTIFIERS: u32 = 0x2DDF_B66E;
    const I2C_READ: u32 = 0x2FDE_12C5;
    const I2C_WRITE: u32 = 0xE812_EB07;
    // Not in the public header (see the top of this file).
    const I2C_READ_EX: u32 = 0x4D7B_0709;
    const I2C_WRITE_EX: u32 = 0x283A_C65A;
    /// NVAPI's "requested feature is not supported in the selected GPU".
    const NOT_SUPPORTED: i32 = -104;

    type Query = unsafe extern "C" fn(u32) -> *const c_void;
    type Initialize = unsafe extern "C" fn() -> i32;
    type EnumGpus = unsafe extern "C" fn(*mut [*mut c_void; 64], *mut u32) -> i32;
    type PciIdentifiers = unsafe extern "C" fn(*mut c_void, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;
    type I2c = unsafe extern "C" fn(*mut c_void, *mut Transfer) -> i32;
    type I2cEx = unsafe extern "C" fn(*mut c_void, *mut Transfer, *mut u32) -> i32;
    /// `NvAPI_GPU_GetThermalSettings`, which is in NVIDIA's public header.
    const GET_THERMAL: u32 = 0xE364_0A56;
    /// Its `NV_GPU_THERMAL_SETTINGS`, second layout: how many sensors,
    /// then for each its controller, lowest, highest, reading now and
    /// what it measures.
    #[repr(C)]
    struct Thermal {
        version: u32,
        count: u32,
        sensors: [[i32; 5]; 3],
    }
    type GetThermal = unsafe extern "C" fn(*mut c_void, u32, *mut Thermal) -> i32;
    type FansStatus = unsafe extern "C" fn(*mut c_void, *mut crate::fans::Status) -> i32;
    type FansControl = unsafe extern "C" fn(*mut c_void, *mut crate::fans::Control) -> i32;

    /// NVAPI, loaded from Windows' own folder and started.
    pub struct Nvapi {
        enum_gpus: EnumGpus,
        pci: PciIdentifiers,
        read: I2c,
        write: I2c,
        read_ex: Option<I2cEx>,
        write_ex: Option<I2cEx>,
        fans_status: Option<FansStatus>,
        fans_control: Option<FansControl>,
        fans_set: Option<FansControl>,
        thermal: Option<GetThermal>,
    }

    impl Nvapi {
        /// `None` when NVIDIA's driver isn't installed, or its library
        /// doesn't have the calls or won't start.
        pub fn load() -> Option<Nvapi> {
            let name: Vec<u16> = "nvapi64.dll".encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: loads the named library from System32 only, and
            // asks it for its documented way in. Each pointer it hands
            // back is checked before it is turned into a call of the
            // shape NVIDIA's header gives it.
            unsafe {
                let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if library.is_null() {
                    return None;
                }
                let query: Query = std::mem::transmute(GetProcAddress(library, c"nvapi_QueryInterface".as_ptr().cast())?);
                let find = |id: u32| {
                    let call = query(id);
                    (!call.is_null()).then_some(call)
                };
                let initialize: Initialize = std::mem::transmute(find(INITIALIZE)?);
                let nvapi = Nvapi {
                    enum_gpus: std::mem::transmute::<*const c_void, EnumGpus>(find(ENUM_PHYSICAL_GPUS)?),
                    pci: std::mem::transmute::<*const c_void, PciIdentifiers>(find(GET_PCI_IDENTIFIERS)?),
                    read: std::mem::transmute::<*const c_void, I2c>(find(I2C_READ)?),
                    write: std::mem::transmute::<*const c_void, I2c>(find(I2C_WRITE)?),
                    read_ex: find(I2C_READ_EX).map(|call| std::mem::transmute::<*const c_void, I2cEx>(call)),
                    write_ex: find(I2C_WRITE_EX).map(|call| std::mem::transmute::<*const c_void, I2cEx>(call)),
                    fans_status: find(crate::fans::GET_STATUS).map(|call| std::mem::transmute::<*const c_void, FansStatus>(call)),
                    fans_control: find(crate::fans::GET_CONTROL).map(|call| std::mem::transmute::<*const c_void, FansControl>(call)),
                    fans_set: find(crate::fans::SET_CONTROL).map(|call| std::mem::transmute::<*const c_void, FansControl>(call)),
                    thermal: find(GET_THERMAL).map(|call| std::mem::transmute::<*const c_void, GetThermal>(call)),
                };
                (initialize() == 0).then_some(nvapi)
            }
        }

        /// The NVIDIA cards in this PC.
        pub fn cards(&self) -> Vec<Card> {
            let mut handles = [std::ptr::null_mut(); 64];
            let mut count = 0;
            // SAFETY: the list has the 64 places NVAPI's header says it
            // may fill; the numbers are plain ones it writes.
            unsafe {
                if (self.enum_gpus)(&mut handles, &mut count) != 0 {
                    return Vec::new();
                }
                handles[..(count as usize).min(64)]
                    .iter()
                    .filter_map(|&handle| {
                        let (mut device, mut subsystem, mut revision, mut ext) = (0, 0, 0, 0);
                        ((self.pci)(handle, &mut device, &mut subsystem, &mut revision, &mut ext) == 0).then_some(Card { handle, device, subsystem })
                    })
                    .collect()
            }
        }

        /// The card's own temperature, in degrees Celsius: the hottest
        /// of the sensors it lists. Only a read.
        pub fn temperature(&self, card: &Card) -> Option<f32> {
            let mut thermal = Thermal { version: std::mem::size_of::<Thermal>() as u32 | (2 << 16), count: 0, sensors: [[0; 5]; 3] };
            // SAFETY: the structure is the size its version says; 15 asks for every sensor.
            let status = unsafe { (self.thermal?)(card.handle, 15, &mut thermal) };
            (status == 0).then_some(())?;
            thermal.sensors[..(thermal.count as usize).min(3)].iter().map(|sensor| sensor[3]).max().filter(|celsius| (1..150).contains(celsius)).map(|celsius| celsius as f32)
        }

        /// The card's own fans as they are now. Only a read. `Err` is
        /// NVAPI's own number (or -104 where this driver has no such call).
        pub fn fans(&self, card: &Card) -> Result<Vec<crate::fans::Fan>, i32> {
            let (Some(status), Some(control)) = (self.fans_status, self.fans_control) else { return Err(NOT_SUPPORTED) };
            let (mut now, mut set) = (crate::fans::Status::new(), crate::fans::Control::new());
            // SAFETY: each is the size and shape its own version number
            // says, which NVAPI checks before it writes into it.
            unsafe {
                match (status(card.handle, &mut now), control(card.handle, &mut set)) {
                    (0, 0) => Ok(crate::fans::read(&now, &set)),
                    (0, wrong) | (wrong, _) => Err(wrong),
                }
            }
        }

        /// Sets every fan of the card to one speed, in percent, or with
        /// `None` hands them back to the card's own judgment. What the
        /// card has is read first and only the speed and who decides it
        /// are changed.
        pub fn set_fans(&self, card: &Card, percent: Option<u8>) -> Result<(), i32> {
            let (Some(control), Some(change)) = (self.fans_control, self.fans_set) else { return Err(NOT_SUPPORTED) };
            let mut set = crate::fans::Control::new();
            // SAFETY: as in `fans`.
            unsafe {
                match control(card.handle, &mut set) {
                    0 => {}
                    wrong => return Err(wrong),
                }
                set.decide(percent);
                match change(card.handle, &mut set) {
                    0 => Ok(()),
                    wrong => Err(wrong),
                }
            }
        }

        /// Reads `data.len()` bytes from `register` of the device at
        /// `address` on the card's wire number `port`. `Err` is NVAPI's
        /// own number for what went wrong.
        pub fn read(&self, card: &Card, port: u8, address: u8, register: u8, data: &mut [u8]) -> Result<(), i32> {
            let mut register = register;
            let mut transfer = Transfer::new(port, address, &mut register, data);
            // SAFETY: the transfer points at one byte and at `data`, both
            // alive for the call, with their true lengths.
            match unsafe { one(self.read, self.read_ex, card, &mut transfer) } {
                0 => Ok(()),
                status => Err(status),
            }
        }

        /// Writes `data` to `register` of the device at `address` on the
        /// card's wire number `port`.
        pub fn write(&self, card: &Card, port: u8, address: u8, register: u8, data: &[u8]) -> Result<(), i32> {
            let mut register = register;
            let mut copy = data.to_vec();
            let mut transfer = Transfer::new(port, address, &mut register, &mut copy);
            // SAFETY: as for `read`; NVAPI only reads the copy.
            match unsafe { one(self.write, self.write_ex, card, &mut transfer) } {
                0 => Ok(()),
                status => Err(status),
            }
        }
    }

    /// The device at one address on one of a card's wires.
    pub struct CardWire {
        pub nvapi: std::sync::Arc<Nvapi>,
        pub card: Card,
        pub port: u8,
        pub address: u8,
    }

    impl crate::ene::Wire for CardWire {
        fn read(&mut self, command: u8, data: &mut [u8]) -> Result<(), i32> {
            self.nvapi.read(&self.card, self.port, self.address, command, data)
        }
        fn write(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
            self.nvapi.write(&self.card, self.port, self.address, command, data)
        }
    }

    /// One transfer: by the documented call, and by the further one when
    /// the card says the documented one isn't supported.
    ///
    /// # Safety
    /// `transfer` must point at live buffers of the lengths it gives.
    unsafe fn one(plain: I2c, further: Option<I2cEx>, card: &Card, transfer: &mut Transfer) -> i32 {
        // SAFETY: the caller's promise covers both calls; the extra
        // argument is a plain number the library may write to.
        unsafe {
            match (plain(card.handle, transfer), further) {
                (NOT_SUPPORTED, Some(further)) => {
                    let mut extra = 0u32;
                    further(card.handle, transfer, &mut extra)
                }
                (status, _) => status,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transfer_is_laid_out_as_nvapi_expects_on_a_64_bit_pc() {
        assert_eq!(std::mem::size_of::<Transfer>(), 64);
        assert_eq!(std::mem::offset_of!(Transfer, register), 16);
        assert_eq!(std::mem::offset_of!(Transfer, data), 32);
        assert_eq!(std::mem::offset_of!(Transfer, port), 52);
        assert_eq!(std::mem::offset_of!(Transfer, port_is_set), 56);
        assert_eq!(transfer_version(), 0x0003_0040);
    }

    #[test]
    fn a_transfer_carries_the_address_moved_up_one_bit() {
        let (mut register, mut data) = (0xA0, [0u8; 1]);
        let transfer = Transfer::new(1, 0x67, &mut register, &mut data);
        assert_eq!((transfer.address, transfer.port, transfer.port_is_set, transfer.register_len, transfer.data_len), (0xCE, 1, 1, 1, 1));
        assert_eq!((transfer.speed, transfer.is_ddc_port), (0xFFFF, 0));
    }

    #[test]
    fn the_cards_builder_is_the_low_half_of_its_subsystem() {
        let card = Card { handle: std::ptr::null_mut(), device: 0x2704_10DE, subsystem: 0x88BF_1043 };
        assert_eq!(card.builder(), ASUS);
    }
}
