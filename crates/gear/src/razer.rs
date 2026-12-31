//! Razer's lit gear. A message is a feature report of 90 bytes (after a
//! leading 0): a class, a command, its data and a check byte.
//!
//! How it is spoken to, and each device's size and mark, are known from
//! the open project OpenRazer (read 2026-12-27, GPL-2.0-or-later); the
//! code is Breakerbox's own. Only the frame shown right now is sent. The
//! messages that store an effect in the device are left out.

use crate::{Kind, Lit, Wire, grid};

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

pub struct Razer {
    wire: Box<dyn Wire>,
    row: &'static Row,
    name: String,
    spots: Vec<(f32, f32)>,
}

impl Razer {
    /// `None` for a device Breakerbox doesn't know.
    pub fn new(product: u16, wire: Box<dyn Wire>) -> Option<Razer> {
        let row = KNOWN.iter().find(|row| row.0 == product)?;
        Some(Razer { wire, row, name: format!("Razer {}", row.1), spots: grid(row.3.into(), row.4.into()) })
    }

    fn say(&mut self, class: u8, command: u8, length: u8, data: &[u8]) -> Result<(), String> {
        let bytes = message(self.row.6, class, command, length, data);
        self.wire.set_feature(&bytes)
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
        match frame {
            Frame::Long | Frame::Short => self.say(0x0F, 0x02, 0x0C, &[0, 0, 8]),
            Frame::Old | Frame::OneRow => self.say(0x03, 0x0A, 0x02, &[5, 0]),
        }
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
        assert_eq!(sent.len(), 6);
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
}
