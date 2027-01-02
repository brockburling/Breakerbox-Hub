//! Razer's lit gear. A message is a feature report of 90 bytes (after a
//! leading 0): a class, a command, its data and a check byte.
//!
//! How it is spoken to, and each device's size and mark, are known from
//! the open project OpenRazer (read 2026-12-27, GPL-2.0-or-later); the
//! code is Breakerbox's own. Only the frame shown right now is sent. The
//! messages that store an effect in the device are left out.
//!
//! Razer's mice have their pointer speed, report rate and battery here
//! too (`Mouse`; from the same project, read 2026-12-31).

use crate::{Kind, Lit, Wire, grid};
use std::sync::Mutex;

/// One message at a time, and its answer before the next: a device's
/// lights and a mouse's settings are spoken to by two ways into the same
/// device, and an answer is only the device's last one.
static TALK: Mutex<()> = Mutex::new(());

pub const VENDOR: u16 = 0x1532;
/// The length of its feature report with the leading byte: how the right part of a device is told from the rest.
pub const REPORT: usize = 91;

/// How a device takes a row of colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The newer way, always said to be 71 bytes long.
    Long,
    /// The newer way, said to be as long as it is.
    Short,
    /// The older way, by rows.
    Old,
    /// The older way, for a device with one row.
    OneRow,
}

/// Product number, name, what it is, rows, lights in a row, how it takes them, and the mark its messages carry.
type Row = (u16, &'static str, Kind, u8, u8, Frame, u8);

#[rustfmt::skip]
const KNOWN: &[Row] = &[
    (0x0044, "Mamba Chroma", Kind::Mouse, 1, 15, Frame::OneRow, 0x80),
    (0x0045, "Mamba Chroma", Kind::Mouse, 1, 15, Frame::OneRow, 0x80),
    (0x0046, "Mamba Tournament Edition", Kind::Mouse, 1, 16, Frame::OneRow, 0xFF),
    (0x004C, "Diamondback Chroma", Kind::Mouse, 1, 21, Frame::OneRow, 0xFF),
    (0x0050, "Naga Hex V2", Kind::Mouse, 1, 3, Frame::Old, 0x3F),
    (0x0053, "Naga Chroma", Kind::Mouse, 1, 3, Frame::Long, 0x3F),
    (0x0059, "Lancehead", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x005A, "Lancehead", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x005C, "DeathAdder Elite", Kind::Mouse, 1, 2, Frame::Long, 0x3F),
    (0x0060, "Lancehead Tournament Edition", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x0064, "Basilisk", Kind::Mouse, 1, 2, Frame::Long, 0x3F),
    (0x0065, "Basilisk Essential", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x0068, "Firefly Hyperflux", Kind::Mat, 1, 17, Frame::Long, 0x3F),
    (0x006C, "Mamba Elite", Kind::Mouse, 1, 20, Frame::Short, 0x1F),
    (0x006F, "Lancehead Wireless", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x0070, "Lancehead Wireless", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x0072, "Mamba Wireless", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x0073, "Mamba Wireless", Kind::Mouse, 1, 16, Frame::Long, 0x3F),
    (0x0078, "Viper", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x007A, "Viper Ultimate", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x007B, "Viper Ultimate", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x007C, "DeathAdder V2 Pro", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x007D, "DeathAdder V2 Pro", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x007E, "Mouse Dock", Kind::Other, 1, 1, Frame::Long, 0x3F),
    (0x0084, "DeathAdder V2", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x0085, "Basilisk V2", Kind::Mouse, 1, 2, Frame::Long, 0x1F),
    (0x0086, "Basilisk Ultimate", Kind::Mouse, 1, 14, Frame::Long, 0x1F),
    (0x0088, "Basilisk Ultimate", Kind::Mouse, 1, 14, Frame::Long, 0x1F),
    (0x008A, "Viper Mini", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x008C, "DeathAdder V2 Mini", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x008D, "Naga Left Handed Edition 2020", Kind::Mouse, 1, 3, Frame::Short, 0x1F),
    (0x008F, "Naga Pro", Kind::Mouse, 1, 3, Frame::Short, 0x1F),
    (0x0090, "Naga Pro", Kind::Mouse, 1, 3, Frame::Short, 0x1F),
    (0x0096, "Naga X", Kind::Mouse, 1, 2, Frame::Short, 0x1F),
    (0x0099, "Basilisk V3", Kind::Mouse, 1, 11, Frame::Long, 0x1F),
    (0x00A1, "DeathAdder V2 Lite", Kind::Mouse, 1, 1, Frame::Long, 0x1F),
    (0x00A7, "Naga V2 Pro", Kind::Mouse, 1, 3, Frame::Short, 0x1F),
    (0x00A8, "Naga V2 Pro", Kind::Mouse, 1, 3, Frame::Short, 0x1F),
    (0x00AA, "Basilisk V3 Pro", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00AB, "Basilisk V3 Pro", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00CB, "Basilisk V3 35K", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00CC, "Basilisk V3 Pro 35K", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00CD, "Basilisk V3 Pro 35K", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00D6, "Basilisk V3 Pro 35K Phantom Green Edition", Kind::Mouse, 1, 12, Frame::Long, 0x1F),
    (0x00D7, "Basilisk V3 Pro 35K Phantom Green Edition", Kind::Mouse, 1, 12, Frame::Long, 0x1F),
    (0x00F1, "Mouse Dock V2 Pro", Kind::Other, 1, 8, Frame::Short, 0xFF),
    (0x0203, "BlackWidow Chroma", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0204, "DeathStalker Chroma", Kind::Keyboard, 1, 12, Frame::OneRow, 0xFF),
    (0x0207, "Orbweaver Chroma", Kind::Keyboard, 5, 22, Frame::Old, 0x3F),
    (0x0209, "BlackWidow Tournament Edition Chroma", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0211, "BlackWidow Chroma (Overwatch)", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0214, "BlackWidow Ultimate 2016", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0215, "Core", Kind::Other, 1, 9, Frame::Old, 0xFF),
    (0x0216, "BlackWidow X Chroma", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0217, "BlackWidow X Ultimate", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x021A, "BlackWidow X Tournament Edition Chroma", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x021E, "Ornata Chroma", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x021F, "Ornata", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0221, "BlackWidow Chroma V2", Kind::Keyboard, 6, 22, Frame::Old, 0x3F),
    (0x0226, "Huntsman Elite", Kind::Keyboard, 9, 22, Frame::Long, 0x3F),
    (0x0227, "Huntsman", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0228, "BlackWidow Elite", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x022A, "Cynosa Chroma", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x022B, "Tartarus V2", Kind::Keyboard, 4, 6, Frame::Long, 0x1F),
    (0x022C, "Cynosa Chroma Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0237, "BlackWidow Essential", Kind::Keyboard, 6, 22, Frame::Old, 0xFF),
    (0x0241, "BlackWidow 2019", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0243, "Huntsman Tournament Edition", Kind::Keyboard, 6, 18, Frame::Long, 0x3F),
    (0x0244, "Tartarus Pro", Kind::Keyboard, 1, 21, Frame::Long, 0x1F),
    (0x024E, "BlackWidow V3", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x0257, "Huntsman Mini", Kind::Keyboard, 5, 15, Frame::Long, 0x3F),
    (0x0258, "BlackWidow V3 Mini HyperSpeed", Kind::Keyboard, 5, 16, Frame::Long, 0x1F),
    (0x025A, "BlackWidow V3 Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x025C, "BlackWidow V3 Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x9F),
    (0x025D, "Ornata V2", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x025E, "Cynosa V2", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x0266, "Huntsman V2 Analog", Kind::Keyboard, 8, 22, Frame::Long, 0x1F),
    (0x0269, "Huntsman Mini JP", Kind::Keyboard, 5, 15, Frame::Long, 0x3F),
    (0x026B, "Huntsman V2 Tenkeyless", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x026C, "Huntsman V2", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x0271, "BlackWidow V3 Mini HyperSpeed", Kind::Keyboard, 5, 16, Frame::Long, 0x9F),
    (0x0282, "Huntsman Mini Analog", Kind::Keyboard, 5, 15, Frame::Long, 0x1F),
    (0x0287, "BlackWidow V4", Kind::Keyboard, 8, 23, Frame::Long, 0x1F),
    (0x028D, "BlackWidow V4 Pro", Kind::Keyboard, 8, 23, Frame::Long, 0x1F),
    (0x028F, "Ornata V3", Kind::Keyboard, 1, 10, Frame::Long, 0x1F),
    (0x0290, "DeathStalker V2 Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x9F),
    (0x0292, "DeathStalker V2 Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0293, "BlackWidow V4 X", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x0294, "Ornata V3 X", Kind::Keyboard, 1, 1, Frame::Long, 0x1F),
    (0x0295, "DeathStalker V2", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0296, "DeathStalker V2 Pro TKL", Kind::Keyboard, 6, 17, Frame::Long, 0x9F),
    (0x0298, "DeathStalker V2 Pro TKL", Kind::Keyboard, 6, 17, Frame::Long, 0x3F),
    (0x02A1, "Ornata V3", Kind::Keyboard, 1, 10, Frame::Long, 0x1F),
    (0x02A2, "Ornata V3 X", Kind::Keyboard, 1, 1, Frame::Long, 0x1F),
    (0x02A3, "Ornata V3 Tenkeyless", Kind::Keyboard, 1, 8, Frame::Long, 0x1F),
    (0x02A5, "BlackWidow V4 75%", Kind::Keyboard, 6, 16, Frame::Long, 0x1F),
    (0x02A6, "Huntsman V3 Pro", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x02A7, "Huntsman V3 Pro TKL", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x02B0, "Huntsman V3 Pro Mini", Kind::Keyboard, 5, 15, Frame::Long, 0x1F),
    (0x02B9, "BlackWidow V4 Mini HyperSpeed", Kind::Keyboard, 5, 14, Frame::Long, 0x1F),
    (0x02BA, "BlackWidow V4 Mini HyperSpeed", Kind::Keyboard, 5, 14, Frame::Long, 0x9F),
    (0x02CD, "Joro", Kind::Keyboard, 6, 16, Frame::Long, 0x1F),
    (0x02CF, "Huntsman V3 Pro 8KHz", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x02D2, "BlackWidow V4 Low Profile Tenkeyless HyperSpeed", Kind::Keyboard, 6, 18, Frame::Long, 0x9F),
    (0x02D4, "BlackWidow V4 Low Profile Tenkeyless HyperSpeed", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x02D5, "BlackWidow V4 Tenkeyless HyperSpeed", Kind::Keyboard, 6, 18, Frame::Long, 0x9F),
    (0x02D7, "BlackWidow V4 Tenkeyless HyperSpeed", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x02E3, "Reclusa X Mini 65%", Kind::Keyboard, 5, 16, Frame::Long, 0x1F),
    (0x02EA, "Huntsman V3 HE Magnetic Tenkeyless 8KHz", Kind::Keyboard, 6, 22, Frame::Long, 0x1F),
    (0x0517, "Nommo Chroma", Kind::Other, 2, 24, Frame::Long, 0x3F),
    (0x0518, "Nommo Pro", Kind::Other, 2, 8, Frame::Long, 0x3F),
    (0x0A24, "BlackWidow V3 TK", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x0C00, "Firefly", Kind::Mat, 1, 15, Frame::OneRow, 0xFF),
    (0x0C01, "Goliathus", Kind::Mat, 1, 1, Frame::Long, 0x3F),
    (0x0C02, "Goliathus Extended", Kind::Mat, 1, 1, Frame::Long, 0x3F),
    (0x0C04, "Firefly V2", Kind::Mat, 1, 19, Frame::Long, 0x3F),
    (0x0C05, "Strider Chroma", Kind::Mat, 1, 19, Frame::Long, 0x3F),
    (0x0C06, "Goliathus Chroma 3XL", Kind::Mat, 1, 1, Frame::Long, 0x3F),
    (0x0C08, "Firefly V2 Pro", Kind::Mat, 1, 17, Frame::Long, 0x3F),
    (0x0F07, "Chroma Mug Holder", Kind::Other, 1, 15, Frame::OneRow, 0xFF),
    (0x0F08, "Base Station Chroma", Kind::Other, 1, 15, Frame::Long, 0x3F),
    (0x0F09, "Chroma HDK", Kind::Other, 4, 16, Frame::Long, 0x3F),
    (0x0F0D, "Laptop Stand Chroma", Kind::Other, 1, 16, Frame::Short, 0x1F),
    (0x0F12, "Raptor 27", Kind::Other, 1, 12, Frame::Short, 0x1F),
    (0x0F13, "Lian Li O11 Dynamic - Razer Edition", Kind::Other, 4, 16, Frame::Short, 0x1F),
    (0x0F17, "Tomahawk ATX", Kind::Other, 1, 20, Frame::Short, 0x1F),
    (0x0F19, "Kraken Kitty Edition", Kind::Headset, 1, 4, Frame::Short, 0x1F),
    (0x0F1A, "Core X Chroma", Kind::Other, 1, 16, Frame::Short, 0x1F),
    (0x0F1D, "Mouse Bungee V3 Chroma", Kind::Other, 1, 8, Frame::Short, 0x1F),
    (0x0F20, "Base Station V2 Chroma", Kind::Other, 1, 8, Frame::Short, 0x1F),
    (0x0F21, "Thunderbolt 4 Dock Chroma", Kind::Other, 1, 12, Frame::Short, 0x1F),
    (0x0F28, "Raptor 27 (165Hz)", Kind::Other, 1, 12, Frame::Short, 0x1F),
    (0x0F2B, "Laptop Stand Chroma V2", Kind::Other, 1, 15, Frame::Short, 0x1F),
    // Known from OpenRGB (read 2026-12-30).
    (0x0067, "Naga Trinity", Kind::Mouse, 1, 3, Frame::Long, 0x3F),
    (0x0069, "Mamba Hyperflux", Kind::Mouse, 1, 2, Frame::Long, 0x3F),
    (0x006A, "Abyssus Elite DVa Edition", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x006B, "Abyssus Essential", Kind::Mouse, 1, 1, Frame::Long, 0x3F),
    (0x006E, "DeathAdder Essential", Kind::Mouse, 1, 2, Frame::Long, 0x3F),
    (0x0071, "DeathAdder Essential", Kind::Mouse, 1, 2, Frame::Long, 0x3F),
    (0x0091, "Viper 8KHz", Kind::Mouse, 1, 1, Frame::Long, 0x1F),
    (0x0093, "Naga Classic", Kind::Mouse, 1, 3, Frame::Long, 0x1F),
    (0x0098, "DeathAdder Essential V2", Kind::Mouse, 1, 2, Frame::Long, 0x1F),
    (0x00A3, "Cobra", Kind::Mouse, 1, 1, Frame::Long, 0x1F),
    (0x00A4, "Mouse Dock Pro", Kind::Other, 1, 9, Frame::Long, 0xFF),
    (0x00AF, "Cobra Pro", Kind::Mouse, 1, 11, Frame::Long, 0x1F),
    (0x00B0, "Cobra Pro", Kind::Mouse, 1, 11, Frame::Long, 0x1F),
    (0x00B9, "Basilisk V3 X HyperSpeed", Kind::Mouse, 1, 1, Frame::Long, 0x1F),
    (0x00E2, "Basilisk V4 Pro", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00E3, "Basilisk V4 Pro", Kind::Mouse, 1, 13, Frame::Long, 0x1F),
    (0x00E7, "Naga Pro V3", Kind::Mouse, 1, 3, Frame::Long, 0x1F),
    (0x00E8, "Naga Pro V3", Kind::Mouse, 1, 3, Frame::Long, 0x1F),
    (0x0205, "Blade Stealth (2016)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x020F, "Blade (2016)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0210, "Blade Pro (2016)", Kind::Keyboard, 6, 25, Frame::Old, 0x3F),
    (0x0220, "Blade Stealth (Late 2016)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0224, "Blade (Late 2016)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0225, "Blade Pro (2017)", Kind::Keyboard, 6, 25, Frame::Old, 0x3F),
    (0x022D, "Blade Stealth (2017)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x022F, "Blade Pro (2017 FullHD)", Kind::Keyboard, 6, 25, Frame::Old, 0x3F),
    (0x0232, "Blade Stealth (Late 2017)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0233, "Blade 15 (2018 Advanced)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0234, "Blade Pro (2019)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0239, "Blade Stealth (2019)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x023A, "Blade 15 (2019 Advanced)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x023B, "Blade 15 (2018 Base)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x023F, "Cynosa Lite", Kind::Keyboard, 1, 1, Frame::Long, 0x3F),
    (0x0240, "Blade 15 (2018 Mercury)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0245, "Blade 15 (2019 Mercury)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0246, "Blade 15 (2019 Base)", Kind::Keyboard, 1, 1, Frame::Old, 0x3F),
    (0x024A, "Blade Stealth (Late 2019)", Kind::Keyboard, 1, 1, Frame::Old, 0x3F),
    (0x024C, "Blade Pro (Late 2019)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x024D, "Blade 15 (2019 Studio)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0252, "Blade Stealth (2020)", Kind::Keyboard, 1, 1, Frame::Old, 0x3F),
    (0x0253, "Blade 15 (2020 Advanced)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0255, "Blade 15 (2020 Base)", Kind::Keyboard, 1, 16, Frame::Old, 0x3F),
    (0x0256, "Blade Pro 17 (2020)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0259, "Blade Stealth (Late 2020)", Kind::Keyboard, 1, 16, Frame::Old, 0x3F),
    (0x0268, "Blade (Late 2020)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x026A, "Book 13 (2020)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x026D, "Blade 15 (2021 Advanced)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x026F, "Blade 15 (2021 Base)", Kind::Keyboard, 1, 16, Frame::Old, 0x3F),
    (0x0270, "Blade 14 (2021)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0276, "Blade 15 (Late 2021 Advanced)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x0279, "Blade Pro 17 (2021)", Kind::Keyboard, 6, 16, Frame::Old, 0x3F),
    (0x027A, "Blade 15 (2021 Base)", Kind::Keyboard, 1, 16, Frame::Old, 0x1F),
    (0x028A, "Blade 15 (2022)", Kind::Keyboard, 6, 16, Frame::Old, 0x1F),
    (0x028C, "Blade 14 (2022)", Kind::Keyboard, 6, 16, Frame::Old, 0x1F),
    (0x029D, "Blade 14 (2023)", Kind::Keyboard, 6, 16, Frame::Old, 0x1F),
    (0x02B3, "BlackWidow V4 Pro 75%", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x02B4, "BlackWidow V4 Pro 75%", Kind::Keyboard, 6, 18, Frame::Long, 0x1F),
    (0x02E4, "Huntsman V3 HE Magnetic Mini", Kind::Keyboard, 6, 22, Frame::Long, 0x3F),
    (0x0532, "Leviathan V2", Kind::Other, 2, 9, Frame::Long, 0x1F),
    (0x054A, "Leviathan V2 X", Kind::Other, 1, 14, Frame::Long, 0x1F),
    (0x0560, "Kraken Kitty Black Edition V2", Kind::Headset, 1, 4, Frame::Long, 0x3F),
    (0x056B, "Kraken V4", Kind::Headset, 1, 9, Frame::Long, 0x60),
    (0x056C, "Kraken V4", Kind::Headset, 1, 9, Frame::Long, 0x60),
    (0x0587, "Kraken Kitty V3 Pro", Kind::Headset, 1, 10, Frame::Long, 0x60),
    (0x0588, "Kraken Kitty V3 Pro", Kind::Headset, 1, 10, Frame::Long, 0x60),
    (0x0F03, "Tiamat 7.1 V2", Kind::Headset, 1, 17, Frame::Long, 0x3F),
    (0x0F0E, "Chroma PC Case Lighting Kit", Kind::Other, 2, 16, Frame::Long, 0x3F),
    (0x0F1B, "Seiren Emote", Kind::Other, 4, 16, Frame::Long, 0x3F),
    (0x0F26, "Charging Pad Chroma", Kind::Other, 1, 10, Frame::Long, 0x1F),
    (0x0F52, "Thunderbolt 5 Dock Chroma", Kind::Other, 1, 12, Frame::Long, 0x3F),
];

pub fn known(product: u16) -> bool {
    KNOWN.iter().any(|row| row.0 == product)
}

fn message(mark: u8, class: u8, command: u8, length: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; REPORT];
    // Past the leading 0: status, mark, two for packets left, protocol, length, class, command, then the data.
    (bytes[2], bytes[6], bytes[7], bytes[8]) = (mark, length, class, command);
    bytes[9..9 + data.len()].copy_from_slice(data);
    bytes[89] = bytes[3..89].iter().fold(0, |sum, byte| sum ^ byte);
    bytes
}

/// The few that only take colors light by light in the mode meant for a
/// program that runs them (OpenRGB puts them there): the Firefly
/// Hyperflux, the Chroma Mug Holder and the Charging Pad Chroma.
const BY_PROGRAM_ONLY: [u16; 3] = [0x0068, 0x0F07, 0x0F26];
/// The mode a device is in by itself, and the one in which it waits for its maker's app to say what its keys do.
/// Set while Breakerbox runs a keypad's keys (see `razer_keys`): the keypad is then left in the app's mode on purpose.
pub static KEYS_TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Puts a keypad in the mode in which its keys go through Razer's
/// driver (`taken`), or back in its own. Says whether the keypad agreed.
pub fn keys_mode(wire: &mut dyn Wire, product: u16, taken: bool) -> bool {
    let Some(row) = KNOWN.iter().find(|row| row.0 == product) else { return false };
    KEYS_TAKEN.store(taken, std::sync::atomic::Ordering::Relaxed);
    answered(wire, row.6, 0x00, 0x04, 0x02, &[if taken { PROGRAM_MODE } else { OWN_MODE }, 0]).is_some_and(|(status, _)| status == 2)
}

const OWN_MODE: u8 = 0;
const PROGRAM_MODE: u8 = 3;
/// How often it is looked at which mode a device is in, in thousandths of a second.
const MODE_EVERY: u64 = 3000;

/// Asks a device something and gives what it said: the answer's data,
/// when the device says it has done as asked (2) and the answer is to
/// this very question. `None` for a device that is asleep, says no, or
/// doesn't say in time.
fn asked(wire: &mut dyn Wire, mark: u8, class: u8, command: u8, length: u8, data: &[u8]) -> Option<Vec<u8>> {
    answered(wire, mark, class, command, length, data).filter(|(status, _)| *status == 2).map(|(_, said)| said)
}

/// The same, with how the device says it went: 2 done, 3 failed, 4 no word from a mouse behind a receiver, 5 not something it knows.
fn answered(wire: &mut dyn Wire, mark: u8, class: u8, command: u8, length: u8, data: &[u8]) -> Option<(u8, Vec<u8>)> {
    let _turn = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    wire.set_feature(&message(mark, class, command, length, data)).ok()?;
    // A mouse behind a receiver takes some hundredths of a second: busy (1) or not begun (0) until then.
    for _ in 0..if cfg!(test) { 2 } else { 30 } {
        #[cfg(not(test))]
        std::thread::sleep(std::time::Duration::from_millis(3));
        let answer = wire.get_feature(0, REPORT).ok()?;
        if answer.len() < REPORT || answer[7] != class || answer[8] != command {
            continue;
        }
        match answer[1] {
            0 | 1 => continue,
            status => return Some((status, answer[9..89].to_vec())),
        }
    }
    None
}

/// What was learned about keypads' keys since the program started, for
/// "Copy PC details": whether a keypad keeps what its keys do itself,
/// and what each does now. Only asked, never changed.
static LEARNED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn learned() -> Vec<String> {
    LEARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// Product, name, the sensor's highest speed, the mark its speed messages
/// carry, how its report rate is asked (0: not at all, 1: the usual way,
/// 2: the newer mice's way), that message's mark, and the mark of its
/// battery's messages (0: it has no battery).
type MouseRow = (u16, &'static str, u16, u8, u8, u8, u8);

#[rustfmt::skip]
const MICE: &[MouseRow] = &[
    (0x0024, "Mamba 2012", 6400, 0xFF, 1, 0xFF, 0xFF),
    (0x0025, "Mamba 2012", 6400, 0xFF, 1, 0xFF, 0xFF),
    (0x002F, "Imperator 2012", 6400, 0xFF, 1, 0xFF, 0x00),
    (0x0032, "Ouroboros", 8200, 0xFF, 1, 0xFF, 0xFF),
    (0x0034, "Taipan", 8200, 0xFF, 1, 0xFF, 0x00),
    (0x0039, "Orochi 2013", 6400, 0xFF, 1, 0xFF, 0x00),
    (0x003E, "Naga Epic Chroma", 8200, 0xFF, 1, 0xFF, 0xFF),
    (0x003F, "Naga Epic Chroma", 8200, 0xFF, 1, 0xFF, 0xFF),
    (0x0040, "Naga 2014", 8200, 0xFF, 1, 0xFF, 0x00),
    (0x0043, "DeathAdder Chroma", 10000, 0xFF, 1, 0xFF, 0x00),
    (0x0044, "Mamba Chroma", 16000, 0xFF, 1, 0xFF, 0xFF),
    (0x0045, "Mamba Chroma", 16000, 0xFF, 1, 0xFF, 0xFF),
    (0x0046, "Mamba Tournament Edition", 16000, 0xFF, 0, 0x00, 0x00),
    (0x0048, "Orochi", 8200, 0xFF, 1, 0xFF, 0x00),
    (0x004C, "Diamondback Chroma", 16000, 0xFF, 0, 0x00, 0x00),
    (0x004F, "DeathAdder 2000", 2000, 0xFF, 1, 0xFF, 0x00),
    (0x0050, "Naga Hex V2", 16000, 0x3F, 1, 0x3F, 0x00),
    (0x0053, "Naga Chroma", 16000, 0xFF, 1, 0xFF, 0x00),
    (0x0054, "DeathAdder 3500", 3500, 0xFF, 1, 0xFF, 0x00),
    (0x0059, "Lancehead", 16000, 0x3F, 1, 0x3F, 0x3F),
    (0x005A, "Lancehead", 16000, 0x3F, 1, 0x3F, 0x3F),
    (0x005B, "Abyssus V2", 5000, 0xFF, 1, 0xFF, 0x00),
    (0x005C, "DeathAdder Elite", 16000, 0x3F, 1, 0x3F, 0x00),
    (0x005E, "Abyssus 2000", 2000, 0xFF, 1, 0xFF, 0x00),
    (0x005F, "DeathAdder 2000", 2000, 0xFF, 1, 0xFF, 0x00),
    (0x0060, "Lancehead Tournament Edition", 16000, 0x3F, 1, 0x3F, 0x00),
    (0x0062, "Atheris", 7200, 0x1F, 1, 0x1F, 0x1F),
    (0x0064, "Basilisk", 16000, 0x3F, 1, 0x3F, 0x00),
    (0x0065, "Basilisk Essential", 6400, 0x3F, 1, 0x3F, 0x00),
    (0x0067, "Naga Trinity", 16000, 0xFF, 1, 0xFF, 0x00),
    (0x006A, "Abyssus Elite (D.Va Edition)", 7200, 0xFF, 1, 0xFF, 0x00),
    (0x006B, "Abyssus Essential", 7200, 0xFF, 1, 0xFF, 0x00),
    (0x006C, "Mamba Elite", 16000, 0x1F, 1, 0xFF, 0x00),
    (0x006E, "DeathAdder Essential", 6400, 0xFF, 1, 0xFF, 0x00),
    (0x006F, "Lancehead Wireless", 16000, 0x3F, 1, 0x3F, 0x1F),
    (0x0070, "Lancehead Wireless", 16000, 0x3F, 1, 0x3F, 0x1F),
    (0x0071, "DeathAdder Essential (White Edition)", 6400, 0xFF, 1, 0xFF, 0x00),
    (0x0072, "Mamba Wireless", 16000, 0x3F, 1, 0x3F, 0x3F),
    (0x0073, "Mamba Wireless", 16000, 0x3F, 1, 0x3F, 0x3F),
    (0x0077, "Pro Click", 16000, 0x1F, 1, 0x1F, 0x1F),
    (0x0078, "Viper", 16000, 0xFF, 1, 0xFF, 0x00),
    (0x007A, "Viper Ultimate", 20000, 0xFF, 1, 0xFF, 0xFF),
    (0x007B, "Viper Ultimate", 20000, 0xFF, 1, 0xFF, 0xFF),
    (0x007C, "DeathAdder V2 Pro", 20000, 0x3F, 1, 0x3F, 0x3F),
    (0x007D, "DeathAdder V2 Pro", 20000, 0x3F, 1, 0x3F, 0x3F),
    (0x0080, "Pro Click", 16000, 0x1F, 1, 0x1F, 0x1F),
    (0x0083, "Basilisk X HyperSpeed", 16000, 0xFF, 1, 0xFF, 0xFF),
    (0x0084, "DeathAdder V2", 20000, 0x3F, 1, 0x3F, 0x00),
    (0x0085, "Basilisk V2", 20000, 0x1F, 1, 0x1F, 0x00),
    (0x0086, "Basilisk Ultimate", 20000, 0x1F, 1, 0xFF, 0x1F),
    (0x0088, "Basilisk Ultimate", 20000, 0x1F, 1, 0xFF, 0x1F),
    (0x008A, "Viper Mini", 8500, 0xFF, 1, 0xFF, 0x00),
    (0x008C, "DeathAdder V2 Mini", 8500, 0x3F, 1, 0x3F, 0x00),
    (0x008D, "Naga Left Handed Edition 2020", 20000, 0x1F, 1, 0x1F, 0x00),
    (0x008F, "Naga Pro", 20000, 0x1F, 1, 0x1F, 0x1F),
    (0x0090, "Naga Pro", 20000, 0x1F, 1, 0x1F, 0x1F),
    (0x0091, "Viper 8KHz", 20000, 0xFF, 2, 0x1F, 0x00),
    (0x0094, "Orochi V2", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x0095, "Orochi V2", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x0096, "Naga X", 18000, 0x1F, 1, 0x1F, 0x00),
    (0x0098, "DeathAdder Essential (2021)", 6400, 0xFF, 1, 0xFF, 0x00),
    (0x0099, "Basilisk V3", 26000, 0x1F, 1, 0x1F, 0x00),
    (0x009A, "Pro Click Mini", 12000, 0x1F, 1, 0x1F, 0x1F),
    (0x009C, "DeathAdder V2 X HyperSpeed", 14000, 0x1F, 1, 0x1F, 0x1F),
    (0x009E, "Viper Mini SE", 30000, 0x1F, 2, 0x1F, 0x1F),
    (0x009F, "Viper Mini SE", 30000, 0x1F, 2, 0x1F, 0x1F),
    (0x00A1, "DeathAdder V2 Lite", 8500, 0x1F, 1, 0x1F, 0x00),
    (0x00A3, "Cobra", 8500, 0xFF, 1, 0xFF, 0x00),
    (0x00A5, "Viper V2 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00A6, "Viper V2 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00A7, "Naga V2 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00A8, "Naga V2 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00AA, "Basilisk V3 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00AB, "Basilisk V3 Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00AF, "Cobra Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B0, "Cobra Pro", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B2, "DeathAdder V3", 30000, 0x1F, 2, 0x1F, 0x00),
    (0x00B3, "HyperPolling Wireless Dongle", 30000, 0x1F, 2, 0x1F, 0x1F),
    (0x00B4, "Naga V2 HyperSpeed", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B6, "DeathAdder V3 Pro", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B7, "DeathAdder V3 Pro", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B8, "Viper V3 HyperSpeed", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00B9, "Basilisk V3 X HyperSpeed", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x00BE, "DeathAdder V4 Pro", 45000, 0x1F, 2, 0x1F, 0x1F),
    (0x00BF, "DeathAdder V4 Pro", 45000, 0x1F, 2, 0x1F, 0x1F),
    (0x00C0, "Viper V3 Pro", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00C1, "Viper V3 Pro", 35000, 0x1F, 2, 0x1F, 0x1F),
    (0x00C2, "DeathAdder V3 Pro", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00C3, "DeathAdder V3 Pro", 35000, 0x1F, 2, 0x1F, 0x1F),
    (0x00C4, "DeathAdder V3 HyperSpeed", 26000, 0x1F, 1, 0x1F, 0x1F),
    (0x00C5, "DeathAdder V3 HyperSpeed", 26000, 0x1F, 1, 0x1F, 0x1F),
    (0x00C7, "Pro Click V2 Vertical Edition", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00C8, "Pro Click V2 Vertical Edition", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00CB, "Basilisk V3 35K", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00CC, "Basilisk V3 Pro 35K", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00CD, "Basilisk V3 Pro 35K", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D0, "Pro Click V2", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D1, "Pro Click V2", 30000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D3, "Basilisk Mobile", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D4, "Basilisk Mobile", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D6, "Basilisk V3 Pro 35K Phantom Green Edition", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00D7, "Basilisk V3 Pro 35K Phantom Green Edition", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00DA, "Cobra HyperSpeed", 26000, 0x1F, 1, 0x1F, 0x1F),
    (0x00DB, "Cobra HyperSpeed", 26000, 0x1F, 1, 0x1F, 0x1F),
    (0x00DE, "Viper V3 Pro SE", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00DF, "Viper V3 Pro SE", 35000, 0x1F, 1, 0x1F, 0x1F),
    (0x00E0, "Orochi V2 (2026)", 18000, 0x1F, 1, 0x1F, 0x1F),
    (0x00E5, "Viper V4 Pro", 50000, 0x1F, 2, 0x1F, 0x1F),
    (0x00E6, "Viper V4 Pro", 50000, 0x1F, 2, 0x1F, 0x1F),
];

/// Whether this is a Razer mouse whose settings Breakerbox knows.
pub fn mouse_known(product: u16) -> bool {
    MICE.iter().any(|row| row.0 == product)
}

/// A Razer mouse, for its pointer speed, report rate and battery.
pub struct Mouse {
    wire: Box<dyn Wire>,
    row: &'static MouseRow,
    name: String,
}

impl Mouse {
    /// `None` for a mouse Breakerbox doesn't know. Nothing is sent yet.
    pub fn new(product: u16, wire: Box<dyn Wire>) -> Option<Mouse> {
        let row = MICE.iter().find(|row| row.0 == product)?;
        Some(Mouse { wire, row, name: format!("Razer {}", row.1) })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The speeds its sensor has: the lowest, the highest, and the step between two.
    pub fn range(&self) -> (u16, u16, u16) {
        (100, self.row.2, if self.row.2 < 10_000 { 100 } else { 50 })
    }

    /// The report rates it can be given, in thousandths of a second between two reports.
    pub fn rates(&self) -> Vec<u8> {
        if self.row.4 == 0 { Vec::new() } else { vec![1, 2, 8] }
    }

    /// Percent, and whether it is charging. `None` for a mouse with no battery, or one that doesn't say.
    pub fn battery(&mut self) -> Option<(u8, bool)> {
        let mark = Some(self.row.6).filter(|mark| *mark != 0)?;
        let level = asked(&mut *self.wire, mark, 0x07, 0x80, 0x02, &[])?[1];
        // (One that runs on plain batteries says nothing about charging.)
        let charging = asked(&mut *self.wire, mark, 0x07, 0x84, 0x02, &[]).is_some_and(|said| said[1] == 1);
        Some(((u16::from(level) * 100 / 255) as u8, charging))
    }
}

impl breakerbox_mouse::mind::Hand for Mouse {
    fn read(&mut self) -> Option<breakerbox_mouse::mind::Read> {
        let said = asked(&mut *self.wire, self.row.3, 0x04, 0x85, 0x07, &[0])?;
        let dpi = u16::from_be_bytes([said[1], said[2]]);
        let rate = match self.row.4 {
            1 => asked(&mut *self.wire, self.row.5, 0x00, 0x85, 0x01, &[]).and_then(|said| match said[0] {
                0x01 => Some(1),
                0x02 => Some(2),
                0x08 => Some(8),
                _ => None,
            }),
            // (Faster than 1000 a second isn't offered here: such a rate is left as it is.)
            2 => asked(&mut *self.wire, self.row.5, 0x00, 0xC0, 0x01, &[0]).and_then(|said| match said[1] {
                0x08 => Some(1),
                0x10 => Some(2),
                0x40 => Some(8),
                _ => None,
            }),
            _ => None,
        };
        Some(breakerbox_mouse::mind::Read { dpi: Some(dpi).filter(|dpi| *dpi != 0), rate })
    }

    fn set_dpi(&mut self, dpi: u16) -> bool {
        let [high, low] = dpi.clamp(100, self.row.2).to_be_bytes();
        // (The 1: the mouse's own way of taking a speed, as Razer's software gives it.)
        asked(&mut *self.wire, self.row.3, 0x04, 0x05, 0x07, &[1, high, low, high, low, 0, 0]).is_some()
    }

    fn set_rate(&mut self, milliseconds: u8) -> bool {
        match (self.row.4, milliseconds) {
            (1, 1 | 2 | 8) => asked(&mut *self.wire, self.row.5, 0x00, 0x05, 0x01, &[milliseconds]).is_some(),
            (2, 1 | 2 | 8) => asked(&mut *self.wire, self.row.5, 0x00, 0x40, 0x02, &[0, milliseconds * 8]).is_some(),
            _ => false,
        }
    }
}

pub struct Razer {
    wire: Box<dyn Wire>,
    row: &'static Row,
    name: String,
    spots: Vec<(f32, f32)>,
    /// When its mode was last looked at.
    mode_seen: Option<std::time::Instant>,
    note: Option<String>,
}

impl Razer {
    /// `None` for a device Breakerbox doesn't know.
    pub fn new(product: u16, wire: Box<dyn Wire>) -> Option<Razer> {
        let row = KNOWN.iter().find(|row| row.0 == product)?;
        Some(Razer { wire, row, name: format!("Razer {}", row.1), spots: grid(row.3.into(), row.4.into()), mode_seen: None, note: None })
    }

    fn say(&mut self, class: u8, command: u8, length: u8, data: &[u8]) -> Result<(), String> {
        let bytes = message(self.row.6, class, command, length, data);
        let _turn = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // A moment between two messages: one that comes while the device is still busy with the last is lost.
        #[cfg(not(test))]
        std::thread::sleep(std::time::Duration::from_millis(1));
        self.wire.set_feature(&bytes)
    }
}

impl Razer {
    /// Sees to the mode the device is in. Razer's own app puts a device
    /// in a mode in which it waits for the app to say what its keys do;
    /// left there with the app gone (Razer's background services can do
    /// that), keys can stop doing anything. Breakerbox only lights a
    /// device while that app isn't running, so the device is put back in
    /// its own mode then. Looked at every few seconds.
    fn keep_mode(&mut self) {
        if self.mode_seen.is_some_and(|at| at.elapsed().as_millis() < u128::from(MODE_EVERY)) {
            return;
        }
        let first = self.mode_seen.is_none();
        self.mode_seen = Some(std::time::Instant::now());
        if BY_PROGRAM_ONLY.contains(&self.row.0) {
            if first {
                let _ = self.say(0x00, 0x04, 0x02, &[PROGRAM_MODE, 0]);
            }
            return;
        }
        // While Breakerbox itself runs the keypad's keys through Razer's driver, the app's mode is the one wanted.
        if KEYS_TAKEN.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        // Only a clear answer counts: done, to this very question, saying the app's mode.
        let mode = asked(&mut *self.wire, self.row.6, 0x00, 0x84, 0x02, &[]).and_then(|said| said.first().copied());
        if first && (self.row.1.contains("Tartarus") || self.row.1.contains("Orbweaver")) {
            self.learn_keys(mode);
        }
        if mode == Some(PROGRAM_MODE) && self.say(0x00, 0x04, 0x02, &[OWN_MODE, 0]).is_ok() {
            self.note = Some(format!("{} was waiting for Razer's app to run its keys (mode 3) with that app not running: put back in its own mode", self.name));
        }
    }
}

impl Razer {
    /// Asks a keypad, once, what each of its keys does, the way newer
    /// Razer keyboards keep that in themselves (known from OpenRazer's
    /// issue 2031). Only asked: nothing on the keypad is changed. What
    /// it says is kept for "Copy PC details", so that giving its keys
    /// other jobs can be built on what a real one answers.
    fn learn_keys(&mut self, mode: Option<u8>) {
        let mut said = format!("{} ({:04X}): mode {}; ", self.name, self.row.0, mode.map_or("not told".to_string(), |mode| mode.to_string()));
        let mut keys = Vec::new();
        let mut refused = Vec::new();
        for key in 1..=0x8Fu8 {
            // Its first set of keys (1), this key, with nothing held (0).
            match answered(&mut *self.wire, self.row.6, 0x02, 0x8D, 0x50, &[1, key, 0]) {
                // What kind of job, and the job itself.
                Some((2, job)) => keys.push(format!("{key:02X}={:X}:{}", job[3], job[5..5 + usize::from(job[4]).min(8)].iter().map(|byte| format!("{byte:02X}")).collect::<String>())),
                Some((status, _)) => refused.push(status),
                None => refused.push(0),
            }
            // One that knows nothing of this says so from the first key on.
            if key == 5 && keys.is_empty() {
                break;
            }
        }
        refused.sort_unstable();
        refused.dedup();
        said += &if keys.is_empty() { format!("it doesn't say what its keys do (answers {refused:?}, 0 for none)") } else { format!("keys {}", keys.join(" ")) };
        let mut learned = LEARNED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        learned.retain(|line| !line.starts_with(&self.name));
        learned.push(said);
    }
}

impl Lit for Razer {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        self.row.2
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let (across, frame) = (self.row.4, self.row.5);
        for (number, row) in colors.chunks(across.into()).enumerate() {
            let (number, last) = (number as u8, row.len() as u8 - 1);
            let head: &[u8] = match frame {
                Frame::Long | Frame::Short => &[0, 0, number, 0, last],
                Frame::Old => &[0xFF, number, 0, last],
                Frame::OneRow => &[0, last],
            };
            let data: Vec<u8> = head.iter().copied().chain(row.iter().flatten().copied()).collect();
            match frame {
                Frame::Long => self.say(0x0F, 0x03, 0x47, &data)?,
                Frame::Short => self.say(0x0F, 0x03, data.len() as u8, &data)?,
                Frame::Old => self.say(0x03, 0x0B, 0x46, &data)?,
                Frame::OneRow => self.say(0x03, 0x0C, 0x32, &data)?,
            }
        }
        // Shows the frame just sent. The first 0 says not to store it.
        let shown = match frame {
            Frame::Long | Frame::Short => self.say(0x0F, 0x02, 0x0C, &[0, 0, 8]),
            Frame::Old | Frame::OneRow => self.say(0x03, 0x0A, 0x02, &[5, 0]),
        };
        self.keep_mode();
        shown
    }

    /// Said again every few seconds, so its mode is looked at even while its look stays the same.
    fn again(&self) -> Option<u64> {
        Some(MODE_EVERY)
    }

    fn let_go(&mut self) {
        if BY_PROGRAM_ONLY.contains(&self.row.0) {
            let _ = self.say(0x00, 0x04, 0x02, &[OWN_MODE, 0]);
        }
    }

    fn note(&mut self) -> Option<String> {
        self.note.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{Bench, bench};

    #[test]
    fn every_known_device_fits_its_messages_and_is_listed_once() {
        for (place, row) in KNOWN.iter().enumerate() {
            assert!(row.3 > 0 && row.4 > 0 && usize::from(row.4) * 3 + 5 <= 80, "{row:?}");
            assert!(!KNOWN[..place].iter().any(|has| has.0 == row.0), "{row:?} twice");
        }
    }

    #[test]
    fn a_keyboard_gets_its_rows_and_then_the_word_to_show_them() {
        let (wire, bench): (_, Bench) = bench();
        // Huntsman Mini: 5 rows of 15.
        let mut keyboard = Razer::new(0x0257, wire).unwrap();
        assert_eq!((keyboard.name(), keyboard.kind(), keyboard.spots().len()), ("Razer Huntsman Mini", Kind::Keyboard, 75));
        let mut colors = vec![[0u8; 3]; 75];
        colors[15] = [1, 2, 3];
        keyboard.show(&colors).unwrap();
        let sent = bench.features();
        // Five rows, the word to show them, and the question which mode it is in.
        assert_eq!(sent.len(), 7);
        assert_eq!((&sent[6][6..9], keyboard.note()), (&[0x02, 0x00, 0x84][..], None));
        let second = &sent[1];
        assert_eq!((second.len(), second[0], second[2], &second[6..9], &second[9..17]), (91, 0, 0x3F, &[0x47, 0x0F, 0x03][..], &[0, 0, 1, 0, 14, 1, 2, 3][..]));
        assert_eq!(second[89], second[3..89].iter().fold(0, |sum, byte| sum ^ byte));
        assert_eq!((&sent[5][6..9], &sent[5][9..12]), (&[0x0C, 0x0F, 0x02][..], &[0, 0, 8][..]), "shown, not stored");
    }

    #[test]
    fn the_older_ways_are_spoken_too_and_an_unknown_device_is_left_alone() {
        let (wire, bench) = bench();
        Razer::new(0x0C00, wire).unwrap().show(&[[9, 8, 7]; 15]).unwrap();
        let sent = bench.features();
        assert_eq!((&sent[0][6..9], &sent[0][9..14]), (&[0x32, 0x03, 0x0C][..], &[0, 14, 9, 8, 7][..]));
        assert_eq!((&sent[1][6..9], &sent[1][9..11]), (&[0x02, 0x03, 0x0A][..], &[5, 0][..]));
        assert!(!known(0xFFFF) && Razer::new(0xFFFF, crate::pretend::bench().0).is_none());
    }

    #[test]
    fn a_mouse_says_its_speed_rate_and_battery_and_takes_new_ones() {
        use breakerbox_mouse::mind::{Hand, Read};
        for (place, row) in MICE.iter().enumerate() {
            assert!(row.2 >= 2000 && row.4 <= 2 && !MICE[..place].iter().any(|has| has.0 == row.0), "{row:?}");
        }
        assert!(mouse_known(0x0084) && !mouse_known(0x022B));
        let answer = |class: u8, command: u8, data: &[u8]| {
            let mut bytes = vec![0u8; REPORT];
            (bytes[1], bytes[7], bytes[8]) = (0x02, class, command);
            bytes[9..9 + data.len()].copy_from_slice(data);
            bytes
        };
        // The DeathAdder V2 Pro: asked for its speed, it says 1600.
        let (wire, bench) = bench();
        let mut mouse = Mouse::new(0x007C, wire).unwrap();
        assert_eq!((mouse.name(), mouse.range(), mouse.rates()), ("Razer DeathAdder V2 Pro", (100, 20000, 50), vec![1, 2, 8]));
        bench.gives(&answer(0x04, 0x85, &[0, 0x06, 0x40, 0x06, 0x40]));
        // (The rate isn't answered: only the speed is known then.)
        assert_eq!(mouse.read(), Some(Read { dpi: Some(1600), rate: None }));
        bench.gives(&answer(0x00, 0x85, &[0x02]));
        assert_eq!(mouse.read(), None, "an answer to another question isn't taken for the speed");
        bench.gives(&answer(0x07, 0x80, &[0, 128]));
        assert_eq!(mouse.battery().map(|(percent, _)| percent), Some(50));
        // Told a speed and a rate: as its own messages have them.
        bench.gives(&answer(0x04, 0x05, &[]));
        assert!(mouse.set_dpi(3200));
        bench.gives(&answer(0x00, 0x05, &[]));
        assert!(mouse.set_rate(2) && !mouse.set_rate(4));
        let sent = bench.features();
        let told = |class: u8, command: u8| sent.iter().rfind(|message| message[7] == class && message[8] == command).map(|message| (message[2], message[6], message[9..16].to_vec())).unwrap();
        assert_eq!(told(0x04, 0x05), (0x3F, 0x07, vec![1, 0x0C, 0x80, 0x0C, 0x80, 0, 0]));
        assert_eq!(told(0x00, 0x05), (0x3F, 0x01, vec![2, 0, 0, 0, 0, 0, 0]));
        // One that is asleep says so (4), and one with no battery isn't asked.
        let mut asleep = answer(0x04, 0x85, &[]);
        asleep[1] = 0x04;
        bench.gives(&asleep);
        assert_eq!(mouse.read(), None);
        let (wire, bench) = crate::pretend::bench();
        assert_eq!((Mouse::new(0x0084, wire).unwrap().battery(), bench.features().len()), (None, 0));
        // The newer mice's rates go by other numbers.
        let (wire, bench) = crate::pretend::bench();
        let mut newer = Mouse::new(0x00B2, wire).unwrap();
        bench.gives(&answer(0x00, 0x40, &[]));
        assert!(newer.set_rate(8));
        assert_eq!(&bench.features()[0][6..11], &[0x02, 0x00, 0x40, 0, 0x40][..]);
    }

    #[test]
    fn a_device_left_waiting_for_razers_app_is_put_back_in_its_own_mode() {
        let answer = |status: u8, mode: u8| {
            let mut bytes = vec![0u8; REPORT];
            (bytes[1], bytes[7], bytes[8], bytes[9]) = (status, 0x00, 0x84, mode);
            bytes
        };
        // (With nothing answered, as on a pretend device that only listens, it is left alone too.)
        // The Tartarus V2, in the app's mode.
        let (wire, bench) = bench();
        bench.gives(&answer(0x02, PROGRAM_MODE));
        let mut keypad = Razer::new(0x022B, wire).unwrap();
        keypad.show(&[[1, 2, 3]; 24]).unwrap();
        let sent = bench.features();
        // Four rows, show, the question, its first keys asked about (it says nothing of them here), and back to its own mode.
        assert_eq!((sent.len(), &sent[5][6..9], &sent[6][6..12], &sent[11][6..11]), (12, &[0x02, 0x00, 0x84][..], &[0x50, 0x02, 0x8D, 1, 1, 0][..], &[0x02, 0x00, 0x04, OWN_MODE, 0][..]));
        assert!(keypad.note().unwrap().contains("Tartarus V2") && keypad.note().is_none());
        assert!(learned().iter().any(|line| line.starts_with("Razer Tartarus V2 (022B): mode 3; it doesn't say what its keys do")), "{:?}", learned());
        // Not asked again for a few seconds, and its keys never again.
        keypad.show(&[[1, 2, 3]; 24]).unwrap();
        assert_eq!(bench.features().len(), 17);
        // A keypad that keeps its keys' jobs itself says what each does: here every key the number 1 key (kind 2, no key held with it, key 1E).
        let (wire, bench) = crate::pretend::bench();
        let mut says = vec![0u8; REPORT];
        (says[1], says[7], says[8]) = (0x02, 0x02, 0x8D);
        says[9..16].copy_from_slice(&[1, 1, 0, 2, 2, 0, 0x1E]);
        bench.gives(&says);
        Razer::new(0x0244, wire).unwrap().show(&[[1, 2, 3]; 21]).unwrap();
        assert!(learned().iter().any(|line| line.starts_with("Razer Tartarus Pro (0244): mode not told; keys 01=2:001E 02=2:001E")), "{:?}", learned());
        // In its own mode already, or an answer that isn't clear: left as it is.
        for unclear in [answer(0x02, OWN_MODE), answer(0x01, PROGRAM_MODE), vec![0u8; 4]] {
            let (wire, bench) = crate::pretend::bench();
            bench.gives(&unclear);
            let mut keypad = Razer::new(0x022B, wire).unwrap();
            keypad.show(&[[1, 2, 3]; 24]).unwrap();
            assert_eq!((bench.features().len(), keypad.note()), (11, None));
        }
        // The few that take colors only in the app's mode are put there, and back when let go of.
        let (wire, bench) = crate::pretend::bench();
        let mut pad = Razer::new(0x0F26, wire).unwrap();
        pad.show(&[[1, 2, 3]; 10]).unwrap();
        pad.let_go();
        let sent = bench.features();
        assert_eq!((&sent[2][6..10], &sent[3][6..10]), (&[0x02, 0x00, 0x04, PROGRAM_MODE][..], &[0x02, 0x00, 0x04, OWN_MODE][..]));
    }
}
