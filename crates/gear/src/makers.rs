//! Lit gear from SteelSeries, HyperX, Roccat, ASUS, Corsair, Cooler
//! Master, Cherry, Glorious, Redragon, and the many small brands whose
//! keyboards share one board. Each has a table row: what it is, where in Windows' list it
//! answers, and which of the ways below it is spoken to.
//!
//! How each is spoken to is known from the open project OpenRGB (read
//! 2026-12-27 and 2026-12-30, GPL-2.0-or-later); the code is Breakerbox's own. Only the
//! colors shown right now are sent, and every "store this" message is
//! left out. The exceptions take a color no other way than into their
//! memory (`settles`): they get the steady color, only when it changes.

use crate::keys::{self, Key};
use crate::keys_more as more;
use crate::{Kind, Lit, Wire, grid};

const STEELSERIES: u16 = 0x1038;
const KINGSTON: u16 = 0x0951;
const HP: u16 = 0x03F0;
const ROCCAT: u16 = 0x1E7D;
const ASUS: u16 = 0x0B05;
const CORSAIR: u16 = 0x1B1C;
const REDRAGON: u16 = 0x04D9;
const COOLER: u16 = 0x2516;
const CHERRY: u16 = 0x046A;
/// Sonix' and EVision's boards are in the keyboards of dozens of brands.
const SONIX: u16 = 0x0C45;
const EVISION: u16 = 0x320F;
const ENDORFY: u16 = 0x3299;
const TURTLE: u16 = 0x10F5;
const SINOWEALTH: u16 = 0x258A;
const LAVIEW: u16 = 0x22D4;

/// Any page at all; and any page that is a maker's own.
const ANY: u16 = 0;
const VENDOR: u16 = 0xFFFF;

/// The ways of speaking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Talk {
    Aerox3,
    Aerox5,
    /// Over the air, or the same mouse by cable.
    AeroxAir(bool),
    Rival3,
    Rival5,
    Rival100,
    Rival300,
    Qck,
    /// By generation; 4 is the third over the air.
    Apex(u8),
    Haste,
    Surge,
    Core,
    Raid,
    Dart,
    /// Its number of lights.
    HyperMat(u8),
    /// Messages in one look, and its keys.
    Origins(u8, &'static [Key]),
    /// Its number of lights.
    Kone(u8),
    KoneAir,
    KoneXp,
    KoneAimo,
    Sense,
    /// Zones, and the brightness it calls full.
    AuraMouse(u8, u8),
    /// Its number of lights.
    AuraFine(u8),
    AuraBoard,
    AuraHub,
    /// Its keys, and whether each key's way of typing has to be said too.
    Corsair(&'static [Key], bool),
    CorsairZones,
    CorsairMouse,
    CorsairMat(u8),
    /// Its number of lights, and whether all reds go first, then the greens.
    CorsairNew(u8, bool),
    Redragon,
    Sensei,
    Rival600,
    Rival650,
    Rival700,
    Rival3Air,
    Apex3,
    Apex3Tkl,
    ApexM,
    ApexOld,
    Elite2,
    AlloyFps,
    OriginsCore,
    Origins2,
    Eve,
    AuraKeys(&'static [Key]),
    AuraZones,
    CoolerKeys(&'static [Key]),
    /// Its zones.
    CoolerMouse(u8),
    Cooler712,
    /// One color, kept in the keyboard; and whether Cherry's way.
    Steady(bool),
    /// The same boards' later ones, which show what is sent.
    Live(&'static [Key]),
    /// Needs its second way in, for getting ready.
    Vulcan(&'static [Key]),
    /// Needs its second way in, for asking.
    Glorious,
    GloriousAir,
    ModelI,
}
use Talk::*;

/// Maker, product, name, what it is, the page and the part it answers on, and how it is spoken to.
type Row = (u16, u16, &'static str, Kind, u16, Option<u8>, Talk);

#[rustfmt::skip]
const KNOWN: &[Row] = &[
    (STEELSERIES, 0x1836, "SteelSeries Aerox 3", Kind::Mouse, 0xFFC0, Some(3), Aerox3),
    (STEELSERIES, 0x1850, "SteelSeries Aerox 5", Kind::Mouse, 0xFFC0, Some(3), Aerox5),
    (STEELSERIES, 0x1838, "SteelSeries Aerox 3 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x1878, "SteelSeries Aerox 3 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x1852, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x185C, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x1860, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x1858, "SteelSeries Aerox 9 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(true)),
    (STEELSERIES, 0x183A, "SteelSeries Aerox 3 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x187A, "SteelSeries Aerox 3 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x1854, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x185E, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x1862, "SteelSeries Aerox 5 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x185A, "SteelSeries Aerox 9 Wireless", Kind::Mouse, 0xFFC0, Some(3), AeroxAir(false)),
    (STEELSERIES, 0x1824, "SteelSeries Rival 3", Kind::Mouse, ANY, Some(3), Rival3),
    (STEELSERIES, 0x184C, "SteelSeries Rival 3", Kind::Mouse, ANY, Some(3), Rival3),
    (STEELSERIES, 0x183C, "SteelSeries Rival 5", Kind::Mouse, 0xFFC0, Some(0), Rival5),
    (STEELSERIES, 0x1702, "SteelSeries Rival 100", Kind::Mouse, VENDOR, Some(0), Rival100),
    (STEELSERIES, 0x170C, "SteelSeries Rival 100", Kind::Mouse, VENDOR, Some(0), Rival100),
    (STEELSERIES, 0x1814, "SteelSeries Rival 105", Kind::Mouse, VENDOR, Some(0), Rival100),
    (STEELSERIES, 0x1816, "SteelSeries Rival 106", Kind::Mouse, VENDOR, Some(0), Rival100),
    (STEELSERIES, 0x1729, "SteelSeries Rival 110", Kind::Mouse, VENDOR, Some(0), Rival100),
    (STEELSERIES, 0x1710, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x1394, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x1716, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x171A, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x1392, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x1718, "SteelSeries Rival 300", Kind::Mouse, VENDOR, Some(0), Rival300),
    (STEELSERIES, 0x150A, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x150D, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x151E, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x1514, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x151C, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x1516, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x1518, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x151A, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x1520, "SteelSeries QcK Prism", Kind::Mat, VENDOR, Some(0), Qck),
    (STEELSERIES, 0x161C, "SteelSeries Apex 5", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1612, "SteelSeries Apex 7", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1618, "SteelSeries Apex 7 TKL", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1610, "SteelSeries Apex Pro", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1614, "SteelSeries Apex Pro TKL", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1640, "SteelSeries Apex Pro", Kind::Keyboard, VENDOR, Some(1), Apex(1)),
    (STEELSERIES, 0x1634, "SteelSeries Apex 9 TKL", Kind::Keyboard, VENDOR, Some(1), Apex(2)),
    (STEELSERIES, 0x1620, "SteelSeries Apex 9 Mini", Kind::Keyboard, VENDOR, Some(1), Apex(2)),
    (STEELSERIES, 0x1628, "SteelSeries Apex Pro TKL", Kind::Keyboard, VENDOR, Some(1), Apex(2)),
    (STEELSERIES, 0x1642, "SteelSeries Apex Pro TKL Gen 3", Kind::Keyboard, VENDOR, Some(1), Apex(3)),
    (STEELSERIES, 0x1630, "SteelSeries Apex Pro TKL Wireless", Kind::Keyboard, 0xFFC0, Some(3), Apex(4)),
    (STEELSERIES, 0x1632, "SteelSeries Apex Pro TKL Wireless", Kind::Keyboard, 0xFFC0, Some(3), Apex(4)),
    (STEELSERIES, 0x1644, "SteelSeries Apex Pro TKL Gen 3 Wireless", Kind::Keyboard, 0xFFC0, Some(3), Apex(4)),
    (STEELSERIES, 0x1646, "SteelSeries Apex Pro TKL Gen 3 Wireless", Kind::Keyboard, 0xFFC0, Some(3), Apex(4)),
    (KINGSTON, 0x1727, "HyperX Pulsefire Haste", Kind::Mouse, 0xFF90, Some(3), Haste),
    (HP, 0x0F8F, "HyperX Pulsefire Haste", Kind::Mouse, 0xFF90, Some(3), Haste),
    (KINGSTON, 0x16D3, "HyperX Pulsefire Surge", Kind::Mouse, 0xFF01, Some(1), Surge),
    (HP, 0x0490, "HyperX Pulsefire Surge", Kind::Mouse, 0xFF01, Some(1), Surge),
    (KINGSTON, 0x16D7, "HyperX Pulsefire FPS Pro", Kind::Mouse, 0xFF01, Some(1), Core),
    (KINGSTON, 0x16DE, "HyperX Pulsefire Core", Kind::Mouse, 0xFF01, Some(1), Core),
    (HP, 0x0D8F, "HyperX Pulsefire Core", Kind::Mouse, 0xFF01, Some(1), Core),
    (KINGSTON, 0x16E4, "HyperX Pulsefire Raid", Kind::Mouse, 0xFF01, Some(1), Raid),
    (KINGSTON, 0x16E1, "HyperX Pulsefire Dart", Kind::Mouse, VENDOR, None, Dart),
    (KINGSTON, 0x16E2, "HyperX Pulsefire Dart", Kind::Mouse, VENDOR, None, Dart),
    (HP, 0x068E, "HyperX Pulsefire Dart", Kind::Mouse, VENDOR, None, Dart),
    (HP, 0x088E, "HyperX Pulsefire Dart", Kind::Mouse, VENDOR, None, Dart),
    (KINGSTON, 0x1705, "HyperX Fury Ultra", Kind::Mat, VENDOR, None, HyperMat(20)),
    (HP, 0x0F8D, "HyperX Pulsefire Mat", Kind::Mat, 0xFF90, Some(1), HyperMat(20)),
    (KINGSTON, 0x1741, "HyperX Pulsefire Mat XL", Kind::Mat, 0xFF90, Some(1), HyperMat(2)),
    (KINGSTON, 0x16E5, "HyperX Alloy Origins", Kind::Keyboard, VENDOR, Some(3), Origins(9, keys::ORIGINS)),
    (HP, 0x0591, "HyperX Alloy Origins", Kind::Keyboard, VENDOR, Some(3), Origins(9, keys::ORIGINS)),
    (KINGSTON, 0x1734, "HyperX Alloy Origins 60", Kind::Keyboard, VENDOR, Some(3), Origins(5, keys::ORIGINS_60)),
    (HP, 0x0C8E, "HyperX Alloy Origins 60", Kind::Keyboard, VENDOR, Some(3), Origins(5, keys::ORIGINS_60)),
    (HP, 0x038F, "HyperX Alloy Origins 65", Kind::Keyboard, VENDOR, Some(3), Origins(5, keys::ORIGINS_65)),
    (ROCCAT, 0x2C88, "Roccat Kone Pro", Kind::Mouse, 0xFF01, Some(3), Kone(2)),
    (ROCCAT, 0x2DE1, "Roccat Burst Pro", Kind::Mouse, 0xFF01, Some(3), Kone(2)),
    (ROCCAT, 0x2DE6, "Roccat Burst Core", Kind::Mouse, 0xFF01, Some(3), Kone(1)),
    (ROCCAT, 0x2C8E, "Roccat Kone Pro Air", Kind::Mouse, 0xFF00, Some(2), KoneAir),
    (ROCCAT, 0x2C92, "Roccat Kone Pro Air", Kind::Mouse, 0xFF13, Some(1), KoneAir),
    (ROCCAT, 0x2C8B, "Roccat Kone XP", Kind::Mouse, 0xFF01, Some(3), KoneXp),
    (ROCCAT, 0x2E27, "Roccat Kone Aimo", Kind::Mouse, 0x0B, Some(0), KoneAimo),
    (ROCCAT, 0x2E2C, "Roccat Kone Aimo", Kind::Mouse, 0x0B, Some(0), KoneAimo),
    (ROCCAT, 0x343A, "Roccat Sense Aimo", Kind::Mat, 0xFF01, Some(0), Sense),
    (ROCCAT, 0x343B, "Roccat Sense Aimo XXL", Kind::Mat, 0xFF01, Some(0), Sense),
    (ASUS, 0x18DD, "ASUS ROG Gladius II Core", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1845, "ASUS ROG Gladius II", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1877, "ASUS ROG Gladius II Origin", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x18B1, "ASUS ROG Gladius II Origin COD", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x189E, "ASUS ROG Gladius II Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x18A0, "ASUS ROG Gladius II Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x197B, "ASUS ROG Gladius III", Kind::Mouse, 0xFF01, None, AuraMouse(3, 100)),
    (ASUS, 0x1C8D, "ASUS ROG Gladius III Core", Kind::Mouse, 0xFF01, None, AuraMouse(2, 100)),
    (ASUS, 0x197D, "ASUS ROG Gladius III Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(3, 100)),
    (ASUS, 0x197F, "ASUS ROG Gladius III Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(3, 100)),
    (ASUS, 0x1981, "ASUS ROG Gladius III Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(3, 100)),
    (ASUS, 0x1A70, "ASUS ROG Gladius III Wireless AimPoint", Kind::Mouse, 0xFF01, None, AuraFine(1)),
    (ASUS, 0x1A72, "ASUS ROG Gladius III Wireless AimPoint", Kind::Mouse, 0xFF01, None, AuraFine(1)),
    (ASUS, 0x18E5, "ASUS ROG Chakram", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x18E3, "ASUS ROG Chakram", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1958, "ASUS ROG Chakram Core", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1A18, "ASUS ROG Chakram X", Kind::Mouse, 0xFF01, None, AuraFine(9)),
    (ASUS, 0x1A1A, "ASUS ROG Chakram X", Kind::Mouse, 0xFF01, None, AuraFine(9)),
    (ASUS, 0x1977, "ASUS ROG Spatha X", Kind::Mouse, 0xFF01, None, AuraFine(5)),
    (ASUS, 0x1979, "ASUS ROG Spatha X", Kind::Mouse, 0xFF01, None, AuraFine(5)),
    (ASUS, 0x1846, "ASUS ROG Pugio", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1906, "ASUS ROG Pugio II", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1908, "ASUS ROG Pugio II", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1847, "ASUS ROG Strix Impact", Kind::Mouse, 0xFF01, None, AuraMouse(1, 4)),
    (ASUS, 0x18E1, "ASUS ROG Strix Impact II", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1956, "ASUS ROG Strix Impact II Electro Punk", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x19D2, "ASUS ROG Strix Impact II Moonlight White", Kind::Mouse, 0xFF01, None, AuraMouse(3, 4)),
    (ASUS, 0x1947, "ASUS ROG Strix Impact II Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1949, "ASUS ROG Strix Impact II Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1A88, "ASUS ROG Strix Impact III", Kind::Mouse, 0xFF01, None, AuraFine(2)),
    (ASUS, 0x195C, "ASUS ROG Keris", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x195E, "ASUS ROG Keris Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1960, "ASUS ROG Keris Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1962, "ASUS ROG Keris Wireless", Kind::Mouse, 0xFF01, None, AuraMouse(2, 4)),
    (ASUS, 0x1A66, "ASUS ROG Keris Wireless AimPoint", Kind::Mouse, 0xFF01, None, AuraFine(1)),
    (ASUS, 0x1A68, "ASUS ROG Keris Wireless AimPoint", Kind::Mouse, 0xFF01, None, AuraFine(1)),
    (ASUS, 0x1910, "ASUS TUF Gaming M3", Kind::Mouse, 0xFF01, None, AuraMouse(1, 4)),
    (ASUS, 0x1A9B, "ASUS TUF Gaming M3 Gen II", Kind::Mouse, 0xFF01, None, AuraMouse(1, 100)),
    (ASUS, 0x1898, "ASUS TUF Gaming M5", Kind::Mouse, 0xFF01, None, AuraMouse(1, 4)),
    (ASUS, 0x18F3, "ASUS motherboard", Kind::Other, VENDOR, None, AuraBoard),
    (ASUS, 0x1939, "ASUS motherboard", Kind::Other, VENDOR, None, AuraBoard),
    (ASUS, 0x19AF, "ASUS motherboard", Kind::Other, VENDOR, None, AuraBoard),
    (ASUS, 0x1AA6, "ASUS motherboard", Kind::Other, VENDOR, None, AuraBoard),
    (ASUS, 0x1BED, "ASUS motherboard", Kind::Other, VENDOR, None, AuraBoard),
    (ASUS, 0x1867, "ASUS Aura headers", Kind::Other, VENDOR, None, AuraHub),
    (ASUS, 0x1872, "ASUS Aura headers", Kind::Other, VENDOR, None, AuraHub),
    (ASUS, 0x18A3, "ASUS Aura headers", Kind::Other, VENDOR, None, AuraHub),
    (ASUS, 0x18A5, "ASUS Aura headers", Kind::Other, VENDOR, None, AuraHub),
    (CORSAIR, 0x1B17, "Corsair K65 RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B37, "Corsair K65 LUX RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B39, "Corsair K65 RGB Rapidfire", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B4F, "Corsair K68 RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B13, "Corsair K70 RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B20, "Corsair Strafe RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR, false)),
    (CORSAIR, 0x1B33, "Corsair K70 LUX RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B38, "Corsair K70 RGB Rapidfire", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B49, "Corsair K70 RGB MK.2", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B6B, "Corsair K70 RGB MK.2 SE", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B55, "Corsair K70 RGB MK.2 Low Profile", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B48, "Corsair Strafe RGB MK.2", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_MK2, true)),
    (CORSAIR, 0x1B11, "Corsair K95 RGB", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_K95, false)),
    (CORSAIR, 0x1B2D, "Corsair K95 RGB Platinum", Kind::Keyboard, 0xFFC2, Some(1), Corsair(keys::CORSAIR_PLATINUM, true)),
    (CORSAIR, 0x1B3D, "Corsair K55 RGB", Kind::Keyboard, 0xFFC2, Some(1), CorsairZones),
    (CORSAIR, 0x1B34, "Corsair Glaive RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B74, "Corsair Glaive RGB Pro", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B3C, "Corsair Harpoon RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B75, "Corsair Harpoon RGB Pro", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B5D, "Corsair Ironclaw RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B12, "Corsair M65 RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B2E, "Corsair M65 Pro RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B5A, "Corsair M65 RGB Elite", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B5C, "Corsair Nightsword RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B1E, "Corsair Scimitar RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B3E, "Corsair Scimitar Pro RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B8B, "Corsair Scimitar RGB Elite", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B2F, "Corsair Sabre RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B32, "Corsair Sabre RGB", Kind::Mouse, 0xFFC2, Some(1), CorsairMouse),
    (CORSAIR, 0x1B3B, "Corsair MM800 RGB Polaris", Kind::Mat, 0xFFC2, None, CorsairMat(15)),
    (CORSAIR, 0x0A34, "Corsair ST100 RGB", Kind::Other, 0xFFC2, None, CorsairMat(9)),
    (CORSAIR, 0x1BA4, "Corsair K55 RGB Pro", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(6, true)),
    (CORSAIR, 0x1B6E, "Corsair K57 RGB", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(137, true)),
    (CORSAIR, 0x1BA0, "Corsair K60 RGB Pro", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, true)),
    (CORSAIR, 0x1B8D, "Corsair K60 RGB Pro SE", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, true)),
    (CORSAIR, 0x1BAD, "Corsair K60 RGB Pro Low Profile", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, true)),
    (CORSAIR, 0x1BC7, "Corsair K60 Pro TKL", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1BED, "Corsair K60 Pro TKL", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1BAF, "Corsair K65 RGB Mini", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1BFD, "Corsair K70 Core RGB", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x2B01, "Corsair K70 Core TKL", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1BB6, "Corsair K70 Pro Mini Wireless", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1BD3, "Corsair K70 Pro Mini Wireless", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(123, false)),
    (CORSAIR, 0x1B73, "Corsair K70 RGB TKL", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(129, false)),
    (CORSAIR, 0x1BB9, "Corsair K70 RGB TKL", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(129, false)),
    (CORSAIR, 0x1BC4, "Corsair K70 RGB Pro", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(139, false)),
    (CORSAIR, 0x1BB3, "Corsair K70 RGB Pro", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(139, false)),
    (CORSAIR, 0x1B89, "Corsair K95 RGB Platinum XT", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(156, false)),
    (CORSAIR, 0x1B7C, "Corsair K100 RGB", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(193, false)),
    (CORSAIR, 0x1BC5, "Corsair K100 RGB", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(193, false)),
    (CORSAIR, 0x1B7D, "Corsair K100 RGB", Kind::Keyboard, 0xFF42, Some(1), CorsairNew(193, false)),
    (CORSAIR, 0x1B4B, "Corsair Dark Core RGB SE", Kind::Mouse, 0xFF42, Some(1), CorsairNew(12, false)),
    (CORSAIR, 0x1B7E, "Corsair Dark Core RGB Pro SE", Kind::Mouse, 0xFF42, Some(1), CorsairNew(12, false)),
    (CORSAIR, 0x1B5E, "Corsair Harpoon RGB Wireless", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, true)),
    (CORSAIR, 0x1B70, "Corsair M55 RGB Pro", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, true)),
    (CORSAIR, 0x1B4C, "Corsair Ironclaw RGB Wireless", Kind::Mouse, 0xFF42, Some(1), CorsairNew(6, true)),
    (CORSAIR, 0x2B32, "Corsair Ironclaw RGB Wireless SE", Kind::Mouse, 0xFF42, Some(1), CorsairNew(6, true)),
    (CORSAIR, 0x1B93, "Corsair Katar Pro", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1BBA, "Corsair Katar Pro", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1BAC, "Corsair Katar Pro XT", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1BB5, "Corsair M65 RGB Ultra Wireless", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1BF0, "Corsair M75", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1BF1, "Corsair M75 Wireless", Kind::Mouse, 0xFF42, Some(1), CorsairNew(2, false)),
    (CORSAIR, 0x1B9E, "Corsair M65 RGB Ultra", Kind::Mouse, 0xFF42, Some(1), CorsairNew(3, true)),
    (CORSAIR, 0x1BE3, "Corsair Scimitar Elite RGB", Kind::Mouse, 0xFF42, Some(1), CorsairNew(5, false)),
    (CORSAIR, 0x1B9B, "Corsair MM700 RGB", Kind::Mat, 0xFF42, Some(1), CorsairNew(3, true)),
    (CORSAIR, 0x1BC9, "Corsair MM700 RGB", Kind::Mat, 0xFF42, Some(1), CorsairNew(3, true)),
    (REDRAGON, 0xFC30, "Redragon M711 Cobra", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC39, "Redragon M715 Dagger", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC3A, "Redragon M716 Inquisitor", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC4D, "Redragon M908 Impact", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC38, "Redragon M602 Griffin", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC5F, "Redragon M808 Storm", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC58, "Redragon M801 Sniper", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFA7E, "Redragon M810 Taipan", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC69, "Redragon M987 Reaping", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC40, "Redragon M921 Azzinoth", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC62, "Redragon M711 Cobra FPS", Kind::Mouse, VENDOR, Some(2), Redragon),
    (REDRAGON, 0xFC5E, "Redragon M901 Perdition", Kind::Mouse, VENDOR, Some(2), Redragon),
    (STEELSERIES, 0x1720, "SteelSeries Rival 310", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x171E, "SteelSeries Rival 310", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x1736, "SteelSeries Rival 310", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x1832, "SteelSeries Sensei TEN", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x1834, "SteelSeries Sensei TEN", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x1722, "SteelSeries Sensei 310", Kind::Mouse, VENDOR, Some(0), Sensei),
    (STEELSERIES, 0x1724, "SteelSeries Rival 600", Kind::Mouse, VENDOR, Some(0), Rival600),
    (STEELSERIES, 0x172E, "SteelSeries Rival 600", Kind::Mouse, VENDOR, Some(0), Rival600),
    (STEELSERIES, 0x172B, "SteelSeries Rival 650", Kind::Mouse, VENDOR, Some(0), Rival650),
    (STEELSERIES, 0x1726, "SteelSeries Rival 650", Kind::Mouse, VENDOR, Some(0), Rival650),
    (STEELSERIES, 0x1700, "SteelSeries Rival 700", Kind::Mouse, ANY, Some(0), Rival700),
    (STEELSERIES, 0x1730, "SteelSeries Rival 710", Kind::Mouse, ANY, Some(0), Rival700),
    (STEELSERIES, 0x1830, "SteelSeries Rival 3 Wireless", Kind::Mouse, 0xFFC0, Some(3), Rival3Air),
    (STEELSERIES, 0x161A, "SteelSeries Apex 3", Kind::Keyboard, ANY, Some(3), Apex3),
    (STEELSERIES, 0x1622, "SteelSeries Apex 3 TKL", Kind::Keyboard, 0xFFC0, Some(1), Apex3Tkl),
    (STEELSERIES, 0x0616, "SteelSeries Apex M750", Kind::Keyboard, ANY, Some(2), ApexM),
    (STEELSERIES, 0x1202, "SteelSeries Apex", Kind::Keyboard, ANY, Some(0), ApexOld),
    (STEELSERIES, 0x1206, "SteelSeries Apex 350", Kind::Keyboard, ANY, Some(0), ApexOld),
    (KINGSTON, 0x1711, "HyperX Alloy Elite 2", Kind::Keyboard, ANY, None, Elite2),
    (HP, 0x058F, "HyperX Alloy Elite 2", Kind::Keyboard, ANY, None, Elite2),
    (KINGSTON, 0x16BE, "HyperX Alloy Elite RGB", Kind::Keyboard, 0xFF01, Some(2), AlloyFps),
    (KINGSTON, 0x16DC, "HyperX Alloy FPS RGB", Kind::Keyboard, 0xFF01, Some(2), AlloyFps),
    (KINGSTON, 0x16E6, "HyperX Alloy Origins Core", Kind::Keyboard, ANY, Some(2), OriginsCore),
    (HP, 0x098F, "HyperX Alloy Origins Core", Kind::Keyboard, ANY, Some(2), OriginsCore),
    (HP, 0x0CC2, "HyperX Origins 2 65", Kind::Keyboard, ANY, Some(3), Origins2),
    (HP, 0x08C2, "HyperX Eve 1800", Kind::Keyboard, ANY, Some(2), Eve),
    (ASUS, 0x190C, "ASUS ROG Strix Scope TKL", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_TKL)),
    (ASUS, 0x1954, "ASUS ROG Strix Scope TKL", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_TKL)),
    (ASUS, 0x1A05, "ASUS ROG Strix Scope RX TKL Wireless Deluxe", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_TKL)),
    (ASUS, 0x19D0, "ASUS ROG Strix Scope NX TKL Moonlight White", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_TKL)),
    (ASUS, 0x1A83, "ASUS ROG Azoth", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_AZOTH)),
    (ASUS, 0x1A85, "ASUS ROG Azoth", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_AZOTH)),
    (ASUS, 0x184D, "ASUS ROG Claymore", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_CLAYMORE)),
    (ASUS, 0x193C, "ASUS ROG Falchion", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FALCHION)),
    (ASUS, 0x193E, "ASUS ROG Falchion", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FALCHION)),
    (ASUS, 0x1875, "ASUS ROG Strix Flare", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FLARE)),
    (ASUS, 0x18CF, "ASUS ROG Strix Flare", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FLARE)),
    (ASUS, 0x18AF, "ASUS ROG Strix Flare", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FLARE)),
    (ASUS, 0x19FC, "ASUS ROG Strix Flare II Animate", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FLARE_2_ANIMATE)),
    (ASUS, 0x19FE, "ASUS ROG Strix Flare II", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_FLARE_2)),
    (ASUS, 0x18F8, "ASUS ROG Strix Scope", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE)),
    (ASUS, 0x1951, "ASUS ROG Strix Scope RX", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE)),
    (ASUS, 0x1B12, "ASUS ROG Strix Scope RX", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE)),
    (ASUS, 0x19F6, "ASUS ROG Strix Scope NX Wireless Deluxe", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE)),
    (ASUS, 0x19F8, "ASUS ROG Strix Scope NX Wireless Deluxe", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE)),
    (ASUS, 0x1AB3, "ASUS ROG Strix Scope II", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_2)),
    (ASUS, 0x1AB5, "ASUS ROG Strix Scope II RX", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_2)),
    (ASUS, 0x1AAE, "ASUS ROG Strix Scope II 96 Wireless", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_2_96)),
    (ASUS, 0x1B78, "ASUS ROG Strix Scope II 96 RX Wireless", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_SCOPE_2_96_RX)),
    (ASUS, 0x1945, "ASUS TUF Gaming K1", Kind::Keyboard, 0xFF00, Some(2), AuraZones),
    (ASUS, 0x194B, "ASUS TUF Gaming K3", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_K7)),
    (ASUS, 0x1B30, "ASUS TUF Gaming K3 Gen II", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_K3_2)),
    (ASUS, 0x1899, "ASUS TUF Gaming K5", Kind::Keyboard, 0xFF00, Some(2), AuraZones),
    (ASUS, 0x18AA, "ASUS TUF Gaming K7", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_K7)),
    (ASUS, 0x1C5E, "ASUS TUF Gaming K3 Gen II", Kind::Keyboard, 0xFF00, Some(1), AuraKeys(more::ASUS_K3_2)),
    (COOLER, 0x0069, "Cooler Master MK850", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::MK850)),
    (COOLER, 0x0159, "Cooler Master SK620", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK620)),
    (COOLER, 0x0157, "Cooler Master SK620", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK620)),
    (COOLER, 0x014B, "Cooler Master SK622", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK620)),
    (COOLER, 0x0149, "Cooler Master SK622", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK620)),
    (COOLER, 0x0089, "Cooler Master SK630", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK630)),
    (COOLER, 0x008D, "Cooler Master SK650", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK650)),
    (COOLER, 0x015D, "Cooler Master SK652", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK652)),
    (COOLER, 0x01AB, "Cooler Master SK653", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::SK650)),
    (COOLER, 0x008F, "Cooler Master MK730", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::MK730)),
    (COOLER, 0x0067, "Cooler Master MK750", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::MK750)),
    (COOLER, 0x009F, "Cooler Master CK530", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::CK530)),
    (COOLER, 0x0147, "Cooler Master CK530 V2", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::CK530_2)),
    (COOLER, 0x0145, "Cooler Master CK550 V2", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::CK550_2)),
    (COOLER, 0x007F, "Cooler Master CK550", Kind::Keyboard, 0xFF00, Some(1), CoolerKeys(more::CK552)),
    (COOLER, 0x0065, "Cooler Master MM530", Kind::Mouse, 0xFF00, Some(1), CoolerMouse(3)),
    (COOLER, 0x0101, "Cooler Master MM711", Kind::Mouse, 0xFF00, Some(1), CoolerMouse(2)),
    (COOLER, 0x0141, "Cooler Master MM720", Kind::Mouse, 0xFF00, Some(1), CoolerMouse(2)),
    (COOLER, 0x0165, "Cooler Master MM730", Kind::Mouse, 0xFF00, Some(1), CoolerMouse(2)),
    (COOLER, 0x0169, "Cooler Master MM712", Kind::Mouse, 0xFF0A, Some(3), Cooler712),
    (CHERRY, 0x0077, "Cherry MX Board 3.0S FL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x0079, "Cherry MX Board 3.0S FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x0083, "Cherry MX Board 3.0S FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00AB, "Cherry MX 1.0 FL BL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00AC, "Cherry MX Board 1.0 TKL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00B7, "Cherry MX Board 8.0 TKL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00BB, "Cherry MX Board 10.0 FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00C3, "Cherry G80-3000 TKL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x01A6, "Cherry MX Board 2.0S FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00C4, "Cherry MX Board 2.0S FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00CE, "Cherry MX Board 2.0S FL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00C5, "Cherry G80-3000 TKL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00C7, "Cherry MV Board 3.0 FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00C9, "Cherry CCF MX 8.0 TKL BL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00CA, "Cherry CCF MX 1.0 TKL BL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00CB, "Cherry CCF MX 1.0 TKL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00CD, "Cherry G80-3000 TKL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00D2, "Cherry MX 1.0 FL NBL", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00D3, "Cherry MX 1.0 FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00DD, "Cherry G80-3000N TKL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00E0, "Cherry G80-3000N TKL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00DE, "Cherry G80-3000N FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00E1, "Cherry G80-3000N FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00DF, "Cherry MX Board 10.0N FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (CHERRY, 0x00E2, "Cherry MX Board 10.0N FL RGB", Kind::Keyboard, 0xFF1C, Some(1), Steady(true)),
    (SONIX, 0x5004, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x5104, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x5204, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x652F, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x7672, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x7698, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x8513, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (SONIX, 0x8520, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x5000, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x502A, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x505B, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x5078, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x5064, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x5084, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Steady(false)),
    (EVISION, 0x5041, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Live(more::EVISION_2)),
    (EVISION, 0x5055, "RGB keyboard", Kind::Keyboard, 0xFF1C, Some(1), Live(more::EVISION_2_75)),
    (EVISION, 0x50F6, "KeebMonkey WK870", Kind::Keyboard, 0xFF1C, Some(1), Live(more::WK870)),
    (ENDORFY, 0x0012, "Endorfy Omnis", Kind::Keyboard, 0xFF1C, Some(1), Live(more::ENDORFY)),
    (ROCCAT, 0x3124, "Roccat Magma", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::MAGMA)),
    (ROCCAT, 0x69A0, "Roccat Magma Mini", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::MAGMA)),
    (ROCCAT, 0x314C, "Roccat Pyro", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::PYRO)),
    (ROCCAT, 0x307A, "Roccat Vulcan 100 Aimo", Kind::Keyboard, 0x01, Some(3), Vulcan(more::VULCAN)),
    (ROCCAT, 0x3098, "Roccat Vulcan 120 Aimo", Kind::Keyboard, 0x01, Some(3), Vulcan(more::VULCAN)),
    (ROCCAT, 0x2FEE, "Roccat Vulcan TKL", Kind::Keyboard, 0x01, Some(3), Vulcan(more::VULCAN_TKL)),
    (ROCCAT, 0x30F7, "Roccat Vulcan Pro", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::PYRO)),
    (ROCCAT, 0x311A, "Roccat Vulcan TKL Pro", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::VULCAN_TKL)),
    (ROCCAT, 0x2F4E, "Roccat Vulcan II", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::VULCAN_2)),
    (ROCCAT, 0x2EE2, "Roccat Vulcan II Max", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::VULCAN_2_MAX)),
    (ROCCAT, 0x2F09, "Roccat Vulcan II Mini", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::VULCAN_2_MINI)),
    (TURTLE, 0x501B, "Turtle Beach Vulcan II", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::VULCAN_2)),
    (TURTLE, 0x5023, "Turtle Beach Vulcan II TKL", Kind::Keyboard, 0x01, Some(3), Vulcan(more::VULCAN_TKL)),
    (TURTLE, 0x5001, "Turtle Beach Vulcan II TKL Pro", Kind::Keyboard, 0xFF00, Some(4), Vulcan(more::VULCAN_2_TKL_PRO)),
    (TURTLE, 0x5024, "Turtle Beach Magma", Kind::Keyboard, 0xFF00, Some(3), Vulcan(more::MAGMA)),
    (SINOWEALTH, 0x0036, "Glorious Model O", Kind::Mouse, 0xFF00, None, Glorious),
    (SINOWEALTH, 0x0033, "Glorious Model D", Kind::Mouse, 0xFF00, None, Glorious),
    (SINOWEALTH, 0x0029, "Everest GT-100", Kind::Mouse, 0xFF00, None, Glorious),
    (SINOWEALTH, 0x2022, "Glorious Model O Wireless", Kind::Mouse, VENDOR, None, GloriousAir),
    (SINOWEALTH, 0x2011, "Glorious Model O Wireless", Kind::Mouse, VENDOR, None, GloriousAir),
    (SINOWEALTH, 0x2023, "Glorious Model D Wireless", Kind::Mouse, VENDOR, None, GloriousAir),
    (SINOWEALTH, 0x2012, "Glorious Model D Wireless", Kind::Mouse, VENDOR, None, GloriousAir),
    (LAVIEW, 0x1503, "Glorious Model I", Kind::Mouse, 0xFF01, Some(1), ModelI),
];

/// The least room a device's own part has for what it is sent. Others of
/// its parts can look the same but for this.
fn fits(talk: Talk, (written, feature): (usize, usize)) -> bool {
    match talk {
        Glorious => feature >= GLORIOUS_ALL,
        GloriousAir | Elite2 => feature == 65,
        ModelI => feature == 64,
        AlloyFps => feature == 264,
        ApexM => feature == 513,
        Rival700 => feature == 579,
        Vulcan(_) | OriginsCore | Origins2 | Eve | AuraKeys(_) | AuraZones | CoolerKeys(_) | CoolerMouse(_) => written >= 64,
        Steady(_) | Live(_) => written == 64,
        Apex3 | ApexOld => written >= 33,
        _ => true,
    }
}

/// The second way into a device that needs two: whether this entry of
/// Windows' list is it.
pub fn second(vid: u16, pid: u16, page: u16, part: Option<u8>, feature: usize) -> bool {
    let Some(row) = KNOWN.iter().find(|row| (row.0, row.1) == (vid, pid)) else { return false };
    match row.6 {
        Vulcan(_) => {
            let wanted = match pid {
                0x307A | 0x3098 | 0x2FEE | 0x5023 => 0x0B,
                0x5001 => 0x01,
                _ => 0xFF01,
            };
            page == wanted && part.is_none_or(|part| part == 1) && feature > 1
        }
        Glorious => page == 0xFF00 && feature == GLORIOUS_ASK,
        _ => false,
    }
}

/// Whether this entry of Windows' list is the part of a known device
/// that takes its colors. `part` is the device's own number for it.
pub fn known(vid: u16, pid: u16, page: u16, part: Option<u8>, sizes: (usize, usize)) -> bool {
    KNOWN.iter().any(|row| {
        (row.0, row.1) == (vid, pid)
            && match row.4 {
                ANY => true,
                VENDOR => page >= 0xFF00,
                wanted => page == wanted,
            }
            && (row.5.is_none() || part.is_none() || row.5 == part)
            && sizes.0.max(sizes.1) > 1
            && fits(row.6, sizes)
    })
}

/// One thing to do with the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Say {
    Write(Vec<u8>),
    Feature(Vec<u8>),
    /// Written, and its answer waited for.
    Ask(Vec<u8>),
    Rest(u64),
}
use Say::*;

/// A message `size` long that starts with these bytes.
fn padded(size: usize, start: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; size.max(start.len())];
    bytes[..start.len()].copy_from_slice(start);
    bytes
}

pub struct Made {
    wire: Box<dyn Wire>,
    /// The second way in, for the few that need it.
    other: Option<Box<dyn Wire>>,
    row: &'static Row,
    talk: Talk,
    spots: Vec<(f32, f32)>,
    /// How long its messages are: written ones and feature reports.
    sizes: (usize, usize),
    /// Corsair's newer ones: the way in to the lights.
    door: u8,
    /// An ASUS board's own lights, and its headers for strips.
    board: (u8, u8),
    /// Roccat's keyboards: whether lengths are said high byte first.
    high_first: bool,
    /// Redragon's M908, which keeps its color: where it was last put, and which.
    kept: Option<(u16, [u8; 3])>,
}

/// Lights on a header that says nothing about what hangs on it.
const STRIP: usize = 120;

fn on_grid(keys: &[Key], count: usize) -> Vec<(f32, f32)> {
    let wide = keys.iter().map(|key| key.1).max().unwrap_or(1).max(1);
    let high = keys.iter().map(|key| key.2).max().unwrap_or(1).max(1);
    (0..count)
        .map(|light| keys.iter().find(|key| usize::from(key.0) == light).map_or((0.5, 0.0), |key| (f32::from(key.1) / f32::from(wide), f32::from(key.2) / f32::from(high))))
        .collect()
}

/// One light for each key, in the order of the list.
fn by_keys(keys: &[Key]) -> Vec<(f32, f32)> {
    let wide = keys.iter().map(|key| key.1).max().unwrap_or(1).max(1);
    let high = keys.iter().map(|key| key.2).max().unwrap_or(1).max(1);
    keys.iter().map(|key| (f32::from(key.1) / f32::from(wide), f32::from(key.2) / f32::from(high))).collect()
}

/// The keys' colors, each at its light's own number.
fn by_number(keys: &[Key], colors: &[[u8; 3]]) -> Vec<[u8; 3]> {
    let mut all = vec![[0; 3]; keys.iter().map(|key| usize::from(key.0) + 1).max().unwrap_or(0)];
    for (key, color) in keys.iter().zip(colors) {
        all[usize::from(key.0)] = *color;
    }
    all
}

/// Where SteelSeries' later Rivals have their lights: the wheel, the
/// logo, then left and right in turn, from the front.
const RIVAL_ZONES: [(f32, f32); 8] = [(0.5, 0.0), (0.5, 1.0), (0.0, 0.2), (1.0, 0.2), (0.0, 0.5), (1.0, 0.5), (0.0, 0.8), (1.0, 0.8)];

/// Glorious' settings, all in one report, how much of it is theirs, and
/// the length of the report that asks for it.
const GLORIOUS_ALL: usize = 520;
const GLORIOUS_OWN: usize = 167;
const GLORIOUS_ASK: usize = 6;

/// Corsair's newer keyboards number their lights by the key's USB
/// number, with the shifts and their like at 105, and extras above.
fn corsair_new_spot(light: usize) -> (f32, f32) {
    let usb = match light {
        0x04..=0x65 => light,
        105..=112 => light - 105 + 0xE0,
        122 => 0xF0,
        _ => 0,
    };
    if let Some(key) = keys::USB.iter().find(|key| usb > 0 && usize::from(key.0) == usb) {
        return (f32::from(key.1) / 22.0, 0.15 + 0.85 * f32::from(key.2) / 5.0);
    }
    match light {
        102 => (0.82, 0.0),
        123..=126 => (0.86 + 0.045 * (light - 123) as f32, 0.15),
        131..=136 => (0.0, 0.15 + 0.17 * (light - 131) as f32),
        // The bar along the top, or what goes around the K100.
        137..=192 => ((light - 137) as f32 / 18.0 % 1.0, 0.0),
        _ => (0.1, 0.0),
    }
}

impl Made {
    pub fn new(vid: u16, pid: u16, sizes: (usize, usize), wire: Box<dyn Wire>, other: Option<Box<dyn Wire>>) -> Result<Made, String> {
        let row = KNOWN.iter().find(|row| (row.0, row.1) == (vid, pid)).ok_or("not a device Breakerbox knows")?;
        let mut made = Made { wire, other, row, talk: row.6, spots: Vec::new(), sizes, door: 0x22, board: (0, 0), high_first: false, kept: None };
        made.ready()?;
        made.spots = match made.talk {
            Aerox3 | Aerox5 | AeroxAir(_) => vec![(0.5, 0.0), (0.5, 0.5), (0.5, 1.0)],
            Rival3 => vec![(0.5, 0.0), (0.5, 0.35), (0.5, 0.7), (0.5, 1.0)],
            Rival5 => grid(1, 10),
            Rival100 | Haste | Core | KoneAir | Redragon | Rival3Air | Cooler712 | Steady(_) | Glorious | GloriousAir | ModelI => vec![(0.5, 0.5)],
            Rival300 | Dart | Raid | Sensei | Rival700 => vec![(0.5, 1.0), (0.5, 0.2)],
            Qck | Sense => vec![(0.0, 0.5), (1.0, 0.5)],
            Apex(_) => {
                let room = (made.sizes.1.max(65) - 3) / 4;
                keys::USB.iter().take(room).map(|key| (f32::from(key.1) / 22.0, f32::from(key.2) / 5.0)).collect()
            }
            Surge => grid(1, 33),
            HyperMat(lights) | Kone(lights) | CorsairMat(lights) | AuraFine(lights) => grid(1, lights.into()),
            Origins(_, keys) | Corsair(keys, _) => on_grid(keys, keys.iter().map(|key| usize::from(key.0) + 1).max().unwrap_or(0)),
            KoneXp => grid(1, 20),
            KoneAimo => grid(1, 11),
            AuraMouse(zones, _) => grid(1, zones.into()),
            AuraBoard | AuraHub => {
                // A fan's ring or a short strip still gets the whole of an effect.
                let strips = (0..STRIP * usize::from(made.board.1)).map(|light| ((light % 20) as f32 / 19.0, 0.5));
                grid(1, made.board.0.into()).into_iter().chain(strips).collect()
            }
            CorsairZones => grid(1, 3),
            Rival600 | Rival650 => RIVAL_ZONES.to_vec(),
            Apex3 | Eve => grid(1, 10),
            Apex3Tkl => grid(1, 8),
            // The letters, the numbers at the side, the top row, the extra keys, the logo.
            ApexOld => vec![(0.35, 0.6), (0.95, 0.6), (0.4, 0.1), (0.0, 0.5), (0.5, 0.0)],
            AuraZones => grid(1, 5),
            CoolerMouse(3) => vec![(0.5, 0.0), (0.5, 1.0), (0.5, 0.5)],
            CoolerMouse(_) => vec![(0.5, 0.0), (0.5, 1.0)],
            ApexM => by_keys(more::APEX_M),
            Elite2 => by_keys(more::ELITE_2),
            AlloyFps => by_keys(more::ALLOY_FPS),
            OriginsCore => by_keys(more::ORIGINS_CORE),
            Origins2 => by_keys(more::ORIGINS_2),
            AuraKeys(keys) | CoolerKeys(keys) | Live(keys) | Vulcan(keys) => by_keys(keys),
            CorsairMouse => grid(1, 15),
            CorsairNew(lights, _) if lights < 20 => grid(1, lights.into()),
            CorsairNew(lights, _) => (0..usize::from(lights)).map(corsair_new_spot).collect(),
        };
        if made.spots.is_empty() { Err("it has no lights".to_string()) } else { Ok(made) }
    }

    fn tell(&mut self, all: Vec<Say>) -> Result<(), String> {
        for one in all {
            match one {
                Write(bytes) => self.wire.write(&bytes)?,
                Feature(bytes) => self.wire.set_feature(&bytes)?,
                Ask(bytes) => {
                    self.wire.write(&bytes)?;
                    if matches!(self.talk, CorsairNew(..)) {
                        self.answer_to(bytes[2])?;
                    } else {
                        self.wire.read()?;
                    }
                }
                Rest(millis) => std::thread::sleep(std::time::Duration::from_millis(millis)),
            }
        }
        Ok(())
    }

    /// Corsair's newer ones: the answer to `asked`. They also say things
    /// nobody asked for (a key, the wheel), which are passed over.
    fn answer_to(&mut self, asked: u8) -> Result<Option<Vec<u8>>, String> {
        for _ in 0..16 {
            match self.wire.read()? {
                Some(said) if said.get(2).is_none_or(|about| *about == asked) => return Ok(Some(said)),
                Some(_) => {}
                None => return Ok(None),
            }
        }
        Ok(None)
    }

    /// Whether it keeps the color it is given in its own memory, and so
    /// gets the steady one, seldom.
    fn settles(&self) -> bool {
        matches!(self.talk, Redragon | Steady(_) | Glorious | GloriousAir | ModelI)
    }

    /// Corsair's newer ones: who is spoken to, wired.
    fn mark(&self) -> u8 {
        // The K57 has a number of its own.
        if self.row.1 == 0x1B6E { 0x80 } else { 0x08 }
    }

    /// Asks for the PC to have the lights, and what has to be known first.
    fn ready(&mut self) -> Result<(), String> {
        match self.talk {
            Aerox3 | Aerox5 => self.tell(vec![Feature(padded(65, &[0, 0x2D]))]),
            Apex(generation) => {
                // The later firmware of these three speaks the newest way.
                if matches!(self.row.1, 0x1614 | 0x1634 | 0x1620) && self.firmware()?.is_some_and(|has| has >= [1, 19, 7]) {
                    self.talk = Apex(3);
                }
                if matches!(self.talk, Apex(3 | 4)) || generation > 2 { self.tell(vec![Feature(padded(65, &[0, 0x4B]))]) } else { Ok(()) }
            }
            Kone(_) | KoneXp | KoneAimo => self.tell(vec![Feature(vec![0x0E, 0x06, 0x01, 0x01, 0x00, 0xFF])]),
            AuraBoard | AuraHub => self.board_ready(),
            Corsair(_, say_keys) => {
                let iso = say_keys && self.corsair_iso()?;
                let mut all = Vec::new();
                if say_keys {
                    all.push(Write(padded(65, &[0, 0x07, 0x04, 0x02])));
                }
                all.push(Write(padded(65, &[0, 0x07, 0x05, 0x02, 0, 0x03])));
                if say_keys {
                    all.extend(corsair_keys(iso, self.row.1 != 0x1B2D));
                }
                self.tell(all)
            }
            CorsairZones => {
                let iso = self.corsair_iso()?;
                let mut all = vec![Write(padded(65, &[0, 0x07, 0x04, 0x02])), Write(padded(65, &[0, 0x07, 0x05, 0x02, 0, 0x03]))];
                all.extend(corsair_keys(iso, false));
                self.tell(all)
            }
            CorsairMouse => self.tell(vec![Write(padded(65, &[0, 0x07, 0x04, 0x02])), Write(padded(65, &[0, 0x07, 0x05, 0x02, 0, 0x01]))]),
            CorsairMat(lights) => self.tell(vec![Write(padded(65, &[0, 0x07, 0x04, 0x02])), Write(padded(65, &[0, 0x07, 0x05, 0x02, 0, if lights == 9 { 3 } else { 4 }]))]),
            CorsairNew(..) => {
                let (mark, size) = (self.mark(), self.sizes.0.max(65));
                self.tell(vec![Ask(padded(size, &[0, mark, 0x01, 0x03, 0, 0x02])), Ask(padded(size, &[0, mark, 0x02, 0x5F]))])?;
                if mark == 0x80 {
                    self.door = 0x01;
                    return Ok(());
                }
                // These answer at both ways in, and light up through this one alone
                // (OpenRGB's own notes, read 2026-12-30): not asked.
                if matches!(self.row.1, 0x1B7C | 0x1B7D | 0x1BC5 | 0x1BB3 | 0x1BAF | 0x1BB6 | 0x1BD3) {
                    return Ok(());
                }
                // Two ways in to the lights are in use. The first that isn't refused is it.
                self.wire.write(&padded(size, &[0, mark, 0x0D, 0x00, 0x22]))?;
                if self.answer_to(0x0D)?.is_some_and(|said| said.get(3).is_some_and(|refused| *refused > 0)) {
                    self.door = 0x01;
                }
                self.tell(vec![Ask(padded(size, &[0, mark, 0x05, 0x01, 0x00]))])
            }
            Rival3Air => self.tell(vec![Feature(padded(64, &[0, 0x2D])), Write(padded(64, &[0, 0x23, 0x0A]))]),
            Apex3Tkl => self.tell(vec![Write(padded(65, &[0, 0x23, 0x10]))]),
            ApexM => self.tell(vec![Feature(padded(513, &[0, 0, 0, 0, 1, 0, 0x85])), Feature(padded(513, &[0, 0, 0, 0, 3, 1, 0, 0xFF])), Feature(padded(513, &[0, 0, 0, 0, 1, 0, 0x85, 0xFF]))]),
            OriginsCore => self.tell(vec![Write(padded(65, &[0, 0xA7, 0, 0, 1, 0xFF]))]),
            // Only the Claymore has to be asked for its keys.
            AuraKeys(_) if self.row.1 == 0x184D => self.tell(vec![Write(padded(65, &[0, 0x41, 0x03])), Rest(20)]),
            CoolerMouse(zones) => {
                let mut bytes = padded(65, &[0, 0x51, if zones == 3 { 0x2C } else { 0x2B }, 0, 0, 0xB0, 0, 0x20, 0xFF, 0xFF, 0xFF]);
                bytes[17..].fill(0xFF);
                self.tell(vec![Ask(padded(65, &[0, 0x41, 0x80])), Ask(padded(65, &[0, 0x51, 0x30])), Ask(bytes), Ask(padded(65, &[0, 0x51, 0x28, 0, 0, 0xB0]))])
            }
            Cooler712 => self.tell(vec![Write(padded(65, &[0, 0x5A, 0x81, 0x02]))]),
            Vulcan(_) => self.vulcan_ready(),
            Glorious => self.glorious_settings().map(|_| ()),
            _ => Ok(()),
        }
    }

    /// Roccat's keyboards get ready by their second way in: their firmware
    /// is asked, then they are told that the PC has the lights.
    fn vulcan_ready(&mut self) -> Result<(), String> {
        let pid = self.row.1;
        let first = matches!(pid, 0x307A | 0x3098 | 0x2FEE | 0x5023);
        let way = self.other.as_mut().ok_or("its second part is missing")?;
        let (number, size) = if first { (0x0F, 8) } else { (0x09, 9) };
        if let Ok(said) = way.get_feature(number, size)
            && let Some(version) = said.get(2)
        {
            self.high_first = pid != 0x2F09 && version / 100 >= 1 && version % 100 >= 16;
        }
        // It says when it is done with what it was told before.
        let settle = |way: &mut Box<dyn Wire>| {
            for _ in 0..40 {
                match way.get_feature(0x04, if first { 3 } else { 4 }) {
                    Ok(said) if said.get(1) != Some(&1) => std::thread::sleep(std::time::Duration::from_millis(25)),
                    _ => return,
                }
            }
        };
        way.set_feature(&vulcan_start(pid))?;
        settle(way);
        way.set_feature(if first { &[0x15, 0, 1] } else { &[0x0E, 0x05, 1, 0, 0] })?;
        settle(way);
        Ok(())
    }

    /// Glorious' settings as the mouse has them now, its speeds included:
    /// a color is changed among them, and the rest goes back as it was.
    fn glorious_settings(&mut self) -> Result<Vec<u8>, String> {
        const EFFECTS: u8 = 0x0A;
        let ask = self.other.as_mut().unwrap_or(&mut self.wire);
        ask.set_feature(&padded(GLORIOUS_ASK, &[0x05, 0x11]))?;
        let said = self.wire.get_feature(0x04, GLORIOUS_ALL)?;
        // Anything that doesn't look like settings is never sent back.
        let sound = said.len() >= GLORIOUS_ALL && said[0] == 0x04 && said[0x35] <= EFFECTS && said[0x0A..0x35].iter().any(|byte| *byte != 0);
        if sound { Ok(said) } else { Err("the mouse's answer isn't one Breakerbox knows".into()) }
    }

    fn firmware(&mut self) -> Result<Option<[u16; 3]>, String> {
        self.wire.write(&padded(65, &[0, 0x90]))?;
        let Some(said) = self.wire.read()? else { return Ok(None) };
        let words: String = said.iter().skip(1).filter(|byte| byte.is_ascii_digit() || **byte == b'.').map(|byte| char::from(*byte)).collect();
        let mut parts = words.split('.').map(|part| part.parse::<u16>().ok());
        Ok(match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
            (Some(major), Some(minor), Some(patch)) => Some([major, minor, patch]),
            _ => None,
        })
    }

    /// Whether the keyboard has the European shape.
    fn corsair_iso(&mut self) -> Result<bool, String> {
        self.wire.write(&padded(65, &[0, 0x0E, 0x01]))?;
        Ok(self.wire.read()?.is_some_and(|said| said.get(0x18) == Some(&1)))
    }

    fn board_ready(&mut self) -> Result<(), String> {
        self.wire.write(&padded(65, &[0xEC, 0xB0]))?;
        let said = (0..4).find_map(|_| self.wire.read().ok().flatten().filter(|said| said.len() > 34 && said[1] == 0x30)).ok_or("it didn't say what it has")?;
        // What it has starts at the fifth byte: strips' headers, its own lights, plain headers.
        let headers = said[4 + 0x02].min(8);
        if self.talk == AuraHub {
            self.board = (0, headers);
            return self.tell((0..headers).map(|header| Write(padded(65, &[0xEC, 0x3B, header, 0, 0xFF]))).collect());
        }
        self.board = (said[4 + 0x1B].min(60), headers);
        let mut all = vec![Ask(padded(65, &[0xEC, 0x52, 0x53, 0, 1])), Rest(50)];
        all.extend((0..=headers).map(|channel| Write(padded(65, &[0xEC, 0x35, channel, 0, 0, 0xFF]))));
        self.tell(all)
    }

    /// The messages that show these colors.
    fn look(&self, colors: &[[u8; 3]]) -> Vec<Say> {
        let flat = |colors: &[[u8; 3]]| colors.concat();
        let feature = |size: usize, head: &[u8], colors: &[[u8; 3]]| Feature(padded(size, &[head, &flat(colors)].concat()));
        let color = |at: usize| colors.get(at).copied().unwrap_or_default();
        match self.talk {
            Aerox3 | Aerox5 => (0..3)
                .map(|zone| {
                    let mut bytes = padded(65, &[0, 0x21, 1 << zone]);
                    bytes[3 + zone * 3..6 + zone * 3].copy_from_slice(&color(zone));
                    Write(bytes)
                })
                .collect(),
            AeroxAir(air) => (0..3)
                .map(|zone| {
                    let bytes = padded(64, &[&[0, if air { 0x61 } else { 0x21 }, 1, zone as u8][..], &color(zone)].concat());
                    if air { Ask(bytes) } else { Write(bytes) }
                })
                .collect(),
            Rival3 => (0..4).map(|zone| Write([&[0, 0x05, 0, zone as u8 + 1][..], &color(zone), &[100]].concat())).collect(),
            Rival5 => vec![feature(64, &[0, 0x21, 0xFF, 0x03], colors)],
            Rival100 => vec![Write(padded(10, &[&[0, 0x05, 0][..], &color(0)].concat()))],
            Rival300 => (0..2).map(|zone| Write(padded(10, &[&[0, 0x08, zone as u8 + 1][..], &color(zone)].concat()))).collect(),
            Qck => {
                let mut bytes = padded(525, &[0, 0x0E, 0, 0x02]);
                for (at, value) in [(0x08, 0xFF), (0x09, 0x32), (0x0A, 0xC8), (0x0E, 1), (0x14, 0xFF), (0x15, 0x32), (0x16, 0xC8), (0x19, 1), (0x1A, 1), (0x1C, 1)] {
                    bytes[at] = value;
                }
                bytes[5..8].copy_from_slice(&color(0));
                bytes[0x11..0x14].copy_from_slice(&color(1));
                vec![Feature(bytes), Write(padded(65, &[0, 0x0D]))]
            }
            Apex(generation) => {
                let way = [0x3A, 0x3A, 0x40, 0x40, 0x61][usize::from(generation.min(4))];
                let mut bytes = vec![0, way, colors.len() as u8];
                bytes.extend(keys::USB.iter().zip(colors).flat_map(|(key, color)| [key.0, color[0], color[1], color[2]]));
                vec![Feature(padded(self.sizes.1, &bytes))]
            }
            Haste => {
                let mut start = padded(65, &[0, 0x04, 0xF2]);
                start[8] = 2;
                let mut bytes = padded(65, &[&[0, 0x81][..], &color(0)].concat());
                bytes[8] = 2;
                vec![Feature(start), Feature(bytes)]
            }
            Surge => {
                let mut bytes = padded(264, &[0x07, 0x14, 0, 0xA0]);
                for part in 0..3 {
                    for light in 0..32 {
                        bytes[8 + part * 32 + light] = color(light)[part];
                    }
                }
                bytes[0x6C..0x6F].copy_from_slice(&color(32));
                vec![Feature(bytes)]
            }
            Core | Raid => {
                let mut bytes = padded(264, &[&[0x07, 0x0A][..], &flat(colors)].concat());
                bytes[8] = 0xA0;
                vec![Feature(bytes)]
            }
            Dart => [(0u8, 0), (0x10, 1)].into_iter().flat_map(|(led, at)| [Write(padded(65, &[&[0, 0xD2, led, 0, 8][..], &color(at), &color(at), &[100, 0]].concat())), Rest(2)]).collect(),
            HyperMat(_) => in_sixteens(2, colors),
            Origins(messages, _) => in_sixteens(messages.into(), colors),
            Kone(_) => vec![feature(11, &[0x0D, 0x0B], colors)],
            KoneAir => vec![Write(padded(16, &[&[0, 0x10, 0x10, 0x0B, 0, 0x09, 0x64, 0x64, 0x64, 0x0B][..], &color(0), &color(0)].concat()))],
            KoneXp => vec![Feature(padded(0x7A, &[&[0x0D, 0x7A][..], &colors.iter().flat_map(|[red, green, blue]| [*red, *green, *blue, 0xFF, 0xFF, 0xFF]).collect::<Vec<u8>>()].concat()))],
            KoneAimo => vec![Feature(padded(46, &[&[0x0D, 0x2E][..], &colors.iter().flat_map(|[red, green, blue]| [*red, *green, *blue, 0]).collect::<Vec<u8>>()].concat()))],
            Sense => vec![Feature([&[0x03][..], &color(0), &[0xFF], &color(1), &[0xFF]].concat())],
            AuraMouse(_, full) => colors.iter().enumerate().map(|(zone, color)| Ask(padded(65, &[&[0, 0x51, 0x28, zone as u8, 0, 0, full][..], color].concat()))).collect(),
            AuraFine(_) => colors.chunks(5).enumerate().map(|(piece, five)| Write(padded(65, &[&[0, 0x51, 0x29, five.len() as u8, 0, piece as u8 * 5][..], &flat(five)].concat()))).collect(),
            AuraBoard | AuraHub => {
                let (own, strips) = colors.split_at(usize::from(self.board.0).min(colors.len()));
                let mut all = aura(4, own);
                all.extend(strips.chunks(STRIP).enumerate().flat_map(|(header, strip)| aura(header as u8, strip)));
                all
            }
            Corsair(keys, _) => {
                let most = if colors.len() > 144 || keys == keys::CORSAIR_K95 { 48 } else { 24 };
                let mut all = Vec::new();
                for part in 0..3 {
                    let mut values = [0u8; 168];
                    for (value, color) in values.iter_mut().zip(colors) {
                        *value = color[part];
                    }
                    for (piece, (from, long)) in [(0, 60), (60, 60), (120, most)].into_iter().enumerate() {
                        all.push(Write(padded(65, &[&[0, 0x7F, piece as u8 + 1, long as u8, 0][..], &values[from..from + long]].concat())));
                    }
                    all.push(Write(padded(65, &[0, 0x07, 0x28, part as u8 + 1, 3, if part == 2 { 2 } else { 1 }])));
                }
                all
            }
            CorsairZones => vec![Write(padded(65, &[&[0, 0x07, 0x25, 0, 0][..], &flat(colors)].concat()))],
            CorsairMouse => vec![Write(padded(65, &[&[0, 0x07, 0x22, colors.len() as u8, 0][..], &colors.iter().enumerate().flat_map(|(zone, [red, green, blue])| [zone as u8, *red, *green, *blue]).collect::<Vec<u8>>()].concat()))],
            CorsairMat(lights) => {
                let mut colors = colors.to_vec();
                if lights == 9 && colors.len() == 9 {
                    // The stand counts its last light as the fifth.
                    let last = colors.remove(8);
                    colors.insert(4, last);
                }
                vec![Write(padded(65, &[&[0, 0x07, 0x22, lights, 0][..], &flat(&colors)].concat()))]
            }
            CorsairNew(_, apart) => {
                let block = if apart { (0..3).flat_map(|part| colors.iter().map(move |color| color[part])).collect() } else { [&[0x12, 0][..], &flat(colors)].concat() };
                self.corsair_block(&block)
            }
            Redragon => {
                let write = |at: u16, data: &[u8]| {
                    let mut bytes = padded(16, &[0x02, 0xF3, at as u8, (at >> 8) as u8, data.len() as u8]);
                    bytes[8..8 + data.len()].copy_from_slice(data);
                    Feature(bytes)
                };
                // The color, then: lit, no speed, steady.
                vec![write(0x0449, &[&color(0)[..], &[1, 0, 2]].concat()), Feature(padded(16, &[0x02, 0xF1, 0x02, 0x04]))]
            }
            Sensei => [0, 1]
                .into_iter()
                .zip(colors)
                .map(|(zone, color)| {
                    let mut bytes = padded(65, &[0, 0x5B, 0, zone]);
                    (bytes[0x14], bytes[0x1C]) = (1, 1);
                    bytes[0x1D..0x20].copy_from_slice(color);
                    bytes[0x20..0x23].copy_from_slice(color);
                    Write(bytes)
                })
                .collect(),
            Rival600 => (0..8).map(|zone| Write(padded(65, &[&[0, 0x1C, 0x27, 0, 1 << zone][..], &color(zone)].concat()))).collect(),
            Rival650 => (0..8).flat_map(|zone| rival_650(0x10 + zone as u8, color(zone))).collect(),
            Rival700 => [0, 1]
                .into_iter()
                .zip(colors)
                .map(|(zone, color)| {
                    let mut bytes = padded(579, &[&[0, 0x05, 0, zone][..], color].concat());
                    (bytes[0x0C], bytes[0x0D]) = (zone, 1);
                    Feature(bytes)
                })
                .collect(),
            Rival3Air => vec![Write(padded(64, &[&[0, 0x13, 1][..], &color(0)].concat()))],
            Apex3 => vec![Write(padded(33, &[0, 0x0A, 0, 0x64])), Write(padded(33, &[&[0, 0x0B, 0][..], &flat(colors)].concat()))],
            Apex3Tkl => vec![Write(padded(65, &[&[0, 0x21, 0xFF][..], &flat(colors)].concat()))],
            ApexM => vec![Feature(padded(513, &[&[0, 0, 0, 1, 0x8E, 1, 3, 6, 0x16][..], &flat(&by_number(more::APEX_M, colors))].concat()))],
            // Each zone's color with how bright it is, 8 at most.
            ApexOld => vec![Write(padded(33, &[&[0, 0x07, 0][..], &colors.iter().flat_map(|[red, green, blue]| [*red, *green, *blue, 8]).collect::<Vec<u8>>()].concat()))],
            Elite2 => {
                let mut all = in_sixteens(9, &by_number(more::ELITE_2, colors));
                all[0] = Feature(padded(65, &[0, 0x04, 0xF2]));
                all
            }
            AlloyFps => (0..3)
                .flat_map(|part| {
                    let mut bytes = padded(264, &[0x07, 0x16, part as u8 + 1, 0xA0]);
                    for (key, color) in more::ALLOY_FPS.iter().zip(colors) {
                        bytes[usize::from(key.0)] = color[part];
                    }
                    [Feature(bytes), Rest(10)]
                })
                .collect(),
            OriginsCore => {
                // Sixes of greens, reds and blues, two sixes to a block.
                let mut bytes = [0u8; 380];
                for (key, [red, green, blue]) in more::ORIGINS_CORE.iter().zip(colors) {
                    let light = usize::from(key.0);
                    let at = light / 12 * 48 + light / 6 % 2 * 8 + light % 6;
                    (bytes[at], bytes[at + 16], bytes[at + 32]) = (*green, *red, *blue);
                }
                bytes.chunks(60).enumerate().map(|(piece, some)| Write(padded(65, &[&[0, 0xA2, piece as u8, 0, some.len() as u8][..], some].concat()))).collect()
            }
            Origins2 => hyper_twenties(4, &by_number(more::ORIGINS_2, colors)),
            Eve => hyper_twenties(1, colors),
            AuraKeys(keys) => aura_keys(keys.iter().map(|key| key.0).zip(colors.iter().copied())),
            AuraZones => aura_keys(colors.iter().map(|color| (0, *color))),
            CoolerKeys(keys) => cooler_keys(self.row.1, &by_number(keys, colors)),
            CoolerMouse(zones) => {
                // The later ones have the wheel first, the MM530 its buttons.
                let order: &[usize] = if zones == 3 { &[2, 1, 0] } else { &[0, 1] };
                vec![Ask(padded(65, &[&[0, 0x51, 0xA8, 0, 0][..], &order.iter().flat_map(|zone| color(*zone)).collect::<Vec<u8>>()].concat()))]
            }
            Cooler712 => vec![Write(padded(65, &[&[0, 0x5A, 0x81, 0x03][..], &color(0)].concat()))],
            Steady(cherry) => {
                let [red, green, blue] = color(0);
                // Steady, brightest, some speed, no direction, not random.
                vec![if cherry { evision(0x06, 0, 0x55, &[0, 3, 4, 3, 0, 0, red, green, blue]) } else { evision(0x06, 0, 0, &[6, 4, 3, 0, 0, red, green, blue]) }]
            }
            Live(keys) => flat(&by_number(keys, colors)).chunks(56).enumerate().map(|(piece, some)| evision(0x12, piece as u16 * 56, 0, some)).collect(),
            Vulcan(keys) => vulcan(self.row.1, self.high_first, &by_number(keys, colors)),
            // Told by `show`, which needs its settings.
            Glorious => Vec::new(),
            GloriousAir => {
                let [red, green, blue] = color(0);
                // All dark is taken for "no color": the least red stands in for it.
                let red = if [red, green, blue] == [0; 3] { 1 } else { red };
                let bright = |cable: u8| Feature(padded(65, &[0, 0, 0, 2, 2, 2, 2, cable, 0xFF]));
                vec![Feature(padded(65, &[0, 0, 0, 2, 5, 2, 0, 1, 0xFF, 4, 0, 9, red, green, blue])), Rest(50), bright(1), Rest(50), bright(0)]
            }
            ModelI => {
                let mut bytes = padded(64, &[0xA1, 0x0C, 0, 0, 0, 1]);
                bytes[16] = 1;
                bytes[17..20].copy_from_slice(&color(0));
                (bytes[56], bytes[58]) = (64, 32);
                vec![Feature(bytes)]
            }
        }
    }

    fn corsair_block(&self, block: &[u8]) -> Vec<Say> {
        let (mark, size) = (self.mark(), self.sizes.0.max(65));
        let ask = |bytes: &[u8]| if mark == 0x80 { Write(padded(size, bytes)) } else { Ask(padded(size, bytes)) };
        let (first, rest) = block.split_at(block.len().min(size - 8));
        let mut all = vec![ask(&[0, mark, 0x0D, 0x01, self.door])];
        all.push(ask(&[&[0, mark, 0x06, 0x01, block.len() as u8, (block.len() >> 8) as u8, 0, 0][..], first].concat()));
        for piece in rest.chunks(size - 4) {
            all.push(Write(padded(size, &[&[0, mark, 0x07, 0x01][..], piece].concat())));
            all.push(Rest(2));
        }
        all.push(ask(&[0, mark, 0x05, 0x01, 0x00]));
        all
    }
}

/// SteelSeries' Rival 650: four messages for one zone.
fn rival_650(zone: u8, color: [u8; 3]) -> [Say; 4] {
    let mut look = padded(61, &[0, 0x03, 0, 0, 0, 0x30, 0, 0x10, 0x27]);
    for (at, value) in [(0x17, 1), (0x1F, 4), (0x23, 0xFF), (0x28, 0xFF), (0x2A, 0x54), (0x2D, 0xFF), (0x2E, 0x54), (0x32, 0x56)] {
        look[at] = value;
    }
    look[0x20..0x23].copy_from_slice(&color);
    look[0x2F..0x32].copy_from_slice(&color);
    [
        Write(look),
        Write(padded(61, &[0, 0x03, 0, 0x30, 0, 0x2C])),
        Write(padded(61, &[0, 0x05, 0, zone, 0xFF, 0, 0, 0, 0, 0x5C])),
        Write(padded(61, &[0, 0x1C, 0, 0x55, 0, 0x46])),
    ]
}

/// HyperX's latest way: a start, then twenty lights at a time.
fn hyper_twenties(messages: usize, colors: &[[u8; 3]]) -> Vec<Say> {
    let mut all = vec![Write(padded(65, &[0x44, 0x01, 0x04]))];
    all.extend((0..messages).map(|message| {
        let some: Vec<u8> = colors.iter().skip(message * 20).take(20).flatten().copied().collect();
        Write(padded(65, &[&[0x44, 0x02, message as u8, 0][..], &some].concat()))
    }));
    all
}

/// ASUS' keyboards: fifteen at a time, each with its light's number.
fn aura_keys(lights: impl Iterator<Item = (u8, [u8; 3])>) -> Vec<Say> {
    let lights: Vec<[u8; 4]> = lights.map(|(light, [red, green, blue])| [light, red, green, blue]).collect();
    lights.chunks(15).flat_map(|some| [Write(padded(65, &[&[0, 0xC0, 0x81, some.len() as u8, 0][..], &some.concat()].concat())), Rest(3)]).collect()
}

/// Cooler Master's keyboards: what makes each ready, then every light's
/// color, and "show it".
fn cooler_keys(pid: u16, colors: &[[u8; 3]]) -> Vec<Say> {
    let ask = |bytes: &[u8]| Ask(padded(65, &[&[0], bytes].concat()));
    let profile = |number: u8| ask(&[0x51, 0, 0, 0, number]);
    let look = |number: u8| ask(&[0x56, 0x81, 0, 0, 1, 0, 0, 0, number, 0, 0, 0, 0xBB, 0xBB, 0xBB, 0xBB]);
    let wake = || [ask(&[0x12]), ask(&[0x12, 0x20]), ask(&[0x12, 0x01]), ask(&[0x12, 0x22]), ask(&[0x42, 0, 0, 0, 1, 0, 0, 1, 1]), ask(&[0x43, 0, 0, 0, 1])];
    let mut all = vec![ask(&[0x41, 0x05])];
    match pid {
        0x0157 | 0x0159 => all.push(look(0x09)),
        0x0149 | 0x014B => {
            all.extend(wake());
            all.push(look(0x09));
        }
        0x0089 | 0x008D => all.push(profile(0x0C)),
        0x015D | 0x01AB => {
            all.extend(wake());
            all.push(look(0x0C));
        }
        0x009F | 0x0147 | 0x008F => all.extend([profile(0x05), look(0x0A)]),
        0x0145 => all.extend([profile(0x05), look(0x09)]),
        0x007F => all.extend([ask(&[0x41, 0x80]), look(0x01)]),
        _ => all.push(ask(&[0x56, 0x81, 0, 0, 1, 0, 0, 0, 0x0A, 0, 0, 0, 0xBB, 0xBB, 0xBB])),
    }
    let mut lights = colors.concat();
    lights.resize(40 + 9 * 60, 0);
    let (first, rest) = lights.split_at(40);
    all.push(ask(&[&[0x56, 0x83, 0, 0, 1, 0, 0, 0, 0x80, 1, 0, 0xC1, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0][..], first].concat()));
    all.extend(rest.chunks(60).enumerate().map(|(piece, some)| ask(&[&[0x56, 0x83, piece as u8 + 1, 0][..], some].concat())));
    all.push(ask(&[0x51, 0x28, 0, 0, 0xFF]));
    all
}

/// A message for the boards many small brands share, with its sum.
fn evision(command: u8, at: u16, mark: u8, data: &[u8]) -> Say {
    let mut bytes = padded(64, &[&[0x04, 0, 0, command, data.len() as u8, at as u8, (at >> 8) as u8, mark][..], data].concat());
    let sum: u16 = bytes[3..].iter().map(|byte| u16::from(*byte)).sum();
    bytes[1..3].copy_from_slice(&sum.to_le_bytes());
    Ask(bytes)
}

/// How one of Roccat's keyboards takes its lights: the length it is told,
/// how many reds come before their greens, and the length of its start.
fn vulcan_shape(pid: u16) -> (usize, usize, usize) {
    match pid {
        0x3124 | 0x69A0 | 0x5024 => (64, 5, 26),
        0x314C => (378, 1, 365),
        0x30F7 | 0x311A => (384, 12, 371),
        0x2F4E | 0x501B => (396, 1, 377),
        0x2EE2 => (567, 1, 542),
        0x2F09 => (345, 1, 332),
        0x5001 => (320, 1, 284),
        _ => (436, 12, 443),
    }
}

/// Tells one of Roccat's keyboards that its look comes from the PC.
fn vulcan_start(pid: u16) -> Vec<u8> {
    const FROM_THE_PC: u8 = 0x0B;
    let (first, size) = (matches!(pid, 0x307A | 0x3098 | 0x2FEE | 0x5023), vulcan_shape(pid).2);
    let mut bytes = padded(size, &[if first { 0x0D } else { 0x11 }, size as u8]);
    let at = if size > 255 { 3 } else { 2 };
    if size > 255 {
        bytes[2] = (size >> 8) as u8;
    }
    // Its speed and its brightness.
    bytes[at + 1..at + 3].copy_from_slice(&[FROM_THE_PC, 0x06]);
    bytes[at + if first { 4 } else { 3 }] = 0x45;
    match pid {
        0x2F09 => (bytes[at], bytes[at + 4]) = (0x02, 0xFB),
        0x5001 => (bytes[at], bytes[at + 4], bytes[at + 5]) = (0x03, 0x0B, 0x01),
        _ => {}
    }
    let sum: u16 = bytes[..size - 2].iter().map(|byte| u16::from(*byte)).sum();
    bytes[size - 2..].copy_from_slice(&sum.to_le_bytes());
    bytes
}

/// Roccat's keyboards: all lights in one long row of messages.
fn vulcan(pid: u16, high_first: bool, colors: &[[u8; 3]]) -> Vec<Say> {
    let (length, column, _) = vulcan_shape(pid);
    let first = matches!(pid, 0x307A | 0x3098 | 0x2FEE | 0x5023);
    let head = if length > 255 { 4 } else { 3 };
    let mut all = vec![vec![0u8; 65]; length.div_ceil(64)];
    for (piece, bytes) in all.iter_mut().enumerate() {
        if piece == 0 || !first {
            bytes[1..3].copy_from_slice(&[0xA1, piece as u8 + 1]);
        }
    }
    let long = length as u16;
    match (head, high_first) {
        (3, _) => all[0][3] = length as u8,
        (_, true) => all[0][3..5].copy_from_slice(&long.to_be_bytes()),
        (_, false) => all[0][3..5].copy_from_slice(&long.to_le_bytes()),
    }
    for (light, color) in colors.iter().enumerate() {
        for (part, value) in color.iter().enumerate() {
            let at = if pid == 0x5001 { light + part * colors.len() } else { light / column * 3 * column + light % column + part * column };
            // The oldest have room for lights in the head of every message but the first.
            let (piece, place) = if first { ((at + head) / 64, (at + head) % 64) } else { (at / (64 - head), at % (64 - head) + head) };
            if let Some(byte) = all.get_mut(piece).and_then(|bytes| bytes.get_mut(place + 1)) {
                *byte = *value;
            }
        }
    }
    all.into_iter().map(Write).collect()
}

/// HyperX's way for many lights: a start, then sixteen at a time.
fn in_sixteens(messages: usize, colors: &[[u8; 3]]) -> Vec<Say> {
    let mut start = padded(65, &[0, 0x04, 0xF2]);
    start[9] = messages as u8;
    let mut all = vec![Feature(start)];
    for message in 0..messages {
        let mut bytes = vec![0u8; 65];
        for place in 0..16 {
            let [red, green, blue] = colors.get(message * 16 + place).copied().unwrap_or_default();
            bytes[1 + place * 4..5 + place * 4].copy_from_slice(&[0x81, red, green, blue]);
        }
        all.push(Feature(bytes));
    }
    all
}

/// ASUS' way for one row of lights: twenty at a time, the last one shows them.
fn aura(channel: u8, colors: &[[u8; 3]]) -> Vec<Say> {
    let pieces = colors.chunks(20).count();
    colors
        .chunks(20)
        .enumerate()
        .map(|(piece, some)| {
            let last = if piece + 1 == pieces { 0x80 } else { 0 };
            Write(padded(65, &[&[0xEC, 0x40, channel | last, piece as u8 * 20, some.len() as u8][..], &some.concat()].concat()))
        })
        .collect()
}

/// With the PC in charge of one of Corsair's keyboards, each key has to
/// be told to go on typing. The numbers no key has are passed over.
fn corsair_keys(iso: bool, k70: bool) -> Vec<Say> {
    const ANSI: [u8; 12] = [0x31, 0x3F, 0x41, 0x42, 0x51, 0x53, 0x55, 0x6F, 0x7E, 0x7F, 0x80, 0x81];
    const ISO: [u8; 12] = [0x3F, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6F, 0x78, 0x7E, 0x7F, 0x80, 0x81];
    const ISO_K70: [u8; 17] = [0x3F, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6F, 0x78, 0x79, 0x7A, 0x7B, 0x7C, 0x7D, 0x7E, 0x7F, 0x80, 0x81];
    let none: &[u8] = match (iso, k70) {
        (false, _) => &ANSI,
        (true, false) => &ISO,
        (true, true) => &ISO_K70,
    };
    let mut keys = (0u8..=0xFF).filter(|key| !none.contains(key));
    let mut all = vec![Write(padded(65, &[0, 0x07, 0x05, 0x08, 0, 0x01]))];
    for _ in 0..4 {
        let thirty: Vec<u8> = keys.by_ref().take(30).flat_map(|key| [key, 0xC0]).collect();
        all.push(Write(padded(65, &[&[0, 0x07, 0x40, 0x1E, 0][..], &thirty].concat())));
    }
    all
}

impl Lit for Made {
    fn name(&self) -> &str {
        self.row.2
    }

    fn kind(&self) -> Kind {
        self.row.3
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        if self.talk == Glorious {
            let [red, green, blue] = colors.first().copied().unwrap_or_default();
            let mut bytes = self.glorious_settings()?;
            bytes[GLORIOUS_OWN..].fill(0);
            // "Write", then steady, brightest, and the color.
            (bytes[3], bytes[6], bytes[0x35]) = (0x7B, 0, 2);
            bytes[0x38..0x3C].copy_from_slice(&[0x40, red, blue, green]);
            return self.wire.set_feature(&bytes);
        }
        if (self.row.0, self.row.1) == (crate::redragon::VENDOR, crate::redragon::M908) {
            // Its settings page goes by the same door, and the color of the
            // profile in use is the one that is seen.
            let _turn = crate::redragon::turn();
            let (at, color) = (crate::redragon::light_at(self.wire.as_mut()), colors.first().copied().unwrap_or_default());
            if self.kept == Some((at, color)) {
                return Ok(());
            }
            let [low, high] = at.to_le_bytes();
            let mut bytes = padded(16, &[0x02, 0xF3, low, high, 6]);
            // The color, then: lit, no speed, steady.
            bytes[8..14].copy_from_slice(&[color[0], color[1], color[2], 1, 0, 2]);
            self.tell(vec![Feature(bytes), Feature(padded(16, &[0x02, 0xF1, 0x02, 0x04]))])?;
            self.kept = Some((at, color));
            return Ok(());
        }
        self.tell(self.look(colors))
    }

    fn pace(&self) -> u64 {
        match self.talk {
            _ if self.settles() => 2000,
            Rival650 => 200,
            AuraMouse(..) | AuraBoard | AuraHub | AuraKeys(_) | AlloyFps | CoolerKeys(_) | CoolerMouse(_) | Live(_) => 100,
            _ => 50,
        }
    }

    fn moves(&self) -> bool {
        !self.settles()
    }

    fn again(&self) -> Option<u64> {
        match self.row.0 {
            _ if matches!(self.talk, Live(_)) => Some(200),
            // These go back to their own look when they hear nothing.
            KINGSTON | HP => Some(100),
            CORSAIR => Some(25_000),
            // (Only looked at, unless it has gone to another profile.)
            REDRAGON if self.row.1 == crate::redragon::M908 => Some(5_000),
            _ => None,
        }
    }

    fn let_go(&mut self) {
        let (mark, size) = (self.mark(), self.sizes.0.max(65));
        let all = match self.talk {
            Apex(generation) => vec![Write(padded(65, &[0, if generation > 2 { 0x41 } else { 0x3B }]))],
            Kone(_) | KoneXp | KoneAimo => vec![Feature(vec![0x0E, 0x06, 0x01, 0x00, 0x00, 0xFF])],
            Corsair(..) | CorsairZones | CorsairMouse | CorsairMat(_) => vec![Write(padded(65, &[0, 0x07, 0x04, 0x01]))],
            CorsairNew(..) => vec![Ask(padded(size, &[0, mark, 0x01, 0x03, 0, 0x01]))],
            CoolerKeys(_) => vec![Ask(padded(65, &[0, 0x41, 0x00]))],
            Cooler712 => vec![Write(padded(65, &[0, 0x5A, 0x81, 0x01]))],
            AuraKeys(_) if self.row.1 == 0x184D => vec![Write(padded(65, &[0, 0x41, 0x01]))],
            Live(_) => vec![evision(0x13, 0, 0, &[])],
            Vulcan(_) => {
                let first = matches!(self.row.1, 0x307A | 0x3098 | 0x2FEE | 0x5023);
                if let Some(way) = &mut self.other {
                    let _ = way.set_feature(if first { &[0x15, 0, 0] } else { &[0x0E, 0x05, 0, 0, 0] });
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        let _ = self.tell(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{Bench, another, answering, bench};

    fn made(vid: u16, pid: u16, sizes: (usize, usize), answers: &[&[u8]]) -> (Made, Bench) {
        let (wire, bench) = if answers.is_empty() { bench() } else { answering(answers) };
        let mut settings = vec![0u8; 520];
        (settings[0], settings[1], settings[0x0B], settings[0x35]) = (4, 1, 9, 1);
        bench.gives(&settings);
        (Made::new(vid, pid, sizes, wire, Some(another(&bench))).unwrap(), bench)
    }

    #[test]
    fn every_row_is_there_once_and_can_show_a_look() {
        let mut board = vec![0u8; 65];
        (board[1], board[6], board[31]) = (0x30, 2, 3);
        for (place, row) in KNOWN.iter().enumerate() {
            assert!(!KNOWN[..place].iter().any(|has| (has.0, has.1) == (row.0, row.1)), "{row:?} twice");
            let answers: &[&[u8]] = if matches!(row.6, AuraBoard | AuraHub) { &[&board] } else { &[] };
            let (mut one, bench) = made(row.0, row.1, (65, 643), answers);
            let lights = one.spots().len();
            assert!(lights > 0 && one.spots().iter().all(|(x, y)| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y)), "{row:?}");
            let before = bench.written().len() + bench.features().len();
            one.show(&vec![[1, 2, 3]; lights]).unwrap();
            assert!(bench.written().len() + bench.features().len() > before, "{row:?}");
            // Nothing written is longer than one of its messages.
            assert!(bench.written().iter().all(|report| report.len() <= 65), "{row:?}");
            one.let_go();
        }
    }

    #[test]
    fn a_device_is_known_by_the_part_that_takes_its_colors() {
        assert!(known(STEELSERIES, 0x1836, 0xFFC0, Some(3), (65, 1)));
        assert!(!known(STEELSERIES, 0x1836, 0xFFC0, Some(1), (65, 1)) && !known(STEELSERIES, 0x1836, 0x01, Some(3), (65, 1)));
        assert!(!known(CORSAIR, 0xFFFF, 0xFFC2, Some(1), (65, 1)));
    }

    #[test]
    fn steelseries_mice_and_keyboards_get_their_colors() {
        let (mut mouse, bench) = made(STEELSERIES, 0x1836, (65, 65), &[]);
        mouse.show(&[[1, 2, 3], [4, 5, 6], [7, 8, 9]]).unwrap();
        let sent = bench.written();
        assert_eq!((&sent[1][..9], sent.len()), (&[0, 0x21, 2, 0, 0, 0, 4, 5, 6][..], 3));
        // By its firmware this keyboard speaks the newest way, and is put back at the end.
        let (mut keyboard, bench) = made(STEELSERIES, 0x1614, (65, 643), &[b"\x001.20.0"]);
        let mut colors = vec![[0u8; 3]; keyboard.spots().len()];
        colors[0] = [9, 8, 7];
        keyboard.show(&colors).unwrap();
        keyboard.let_go();
        let features = bench.features();
        assert_eq!((features[0][1], features[1].len(), &features[1][1..7]), (0x4B, 643, &[0x40, colors.len() as u8, 0x04, 9, 8, 7][..]));
        assert_eq!(bench.written().last().unwrap()[1], 0x41);
    }

    #[test]
    fn hyperx_lights_go_sixteen_at_a_time() {
        let (mut keyboard, bench) = made(HP, 0x0C8E, (65, 65), &[]);
        let mut colors = vec![[0u8; 3]; keyboard.spots().len()];
        colors[17] = [1, 2, 3];
        keyboard.show(&colors).unwrap();
        let sent = bench.features();
        assert_eq!((sent.len(), &sent[0][1..3], sent[0][9], &sent[2][5..9]), (6, &[0x04, 0xF2][..], 5, &[0x81, 1, 2, 3][..]));
        assert_eq!(keyboard.again(), Some(100));
    }

    #[test]
    fn an_asus_board_says_what_it_has_and_gets_twenty_lights_at_a_time() {
        let mut board = vec![0u8; 65];
        (board[1], board[6], board[31]) = (0x30, 1, 4);
        let (mut one, bench) = made(ASUS, 0x19AF, (65, 1), &[&board]);
        assert_eq!(one.spots().len(), 4 + STRIP);
        let before = bench.written().len();
        one.show(&vec![[5, 6, 7]; 4 + STRIP]).unwrap();
        let sent = &bench.written()[before..];
        assert_eq!((sent.len(), &sent[0][..8]), (7, &[0xEC, 0x40, 0x84, 0, 4, 5, 6, 7][..]));
        assert_eq!((&sent[1][..5], &sent[6][..5]), (&[0xEC, 0x40, 0, 0, 20][..], &[0xEC, 0x40, 0x80, 100, 20][..]));
    }

    #[test]
    fn the_k100_is_lit_by_its_one_way_in_whatever_else_it_says() {
        // Keys and the wheel in between, and a refusal at the way in.
        let answers: [&[u8]; 5] = [&[0, 1, 2, 9, 9], &[0, 8, 1, 0], &[0, 3, 5, 5], &[0, 8, 2, 0], &[0, 8, 0x0D, 3]];
        for pid in [0x1B7C, 0x1B7D, 0x1BC5] {
            let (mut one, bench) = made(CORSAIR, pid, (1025, 0), &answers);
            let before = bench.written().len();
            one.show(&[[1, 2, 3]; 193]).unwrap();
            let sent = &bench.written()[before..];
            assert_eq!(&sent[0][1..5], &[0x08, 0x0D, 1, 0x22]);
            assert_eq!(&sent[1][1..14], &[0x08, 0x06, 1, 0x45, 0x02, 0, 0, 0x12, 0, 1, 2, 3, 1], "each light's color together, after the kind of look");
        }
        // Another keyboard is still asked, and its answer is told from a key pressed just then.
        let (mut other, bench) = made(CORSAIR, 0x1BFD, (65, 0), &[&[0, 8, 1, 0], &[0, 8, 2, 0], &[0, 3, 1, 7], &[0, 8, 0x0D, 0]]);
        let before = bench.written().len();
        other.show(&[[1, 2, 3]; 123]).unwrap();
        assert_eq!(bench.written()[before][4], 0x22);
    }

    #[test]
    fn corsair_keyboards_old_and_new_are_spoken_to_and_go_on_typing() {
        let (mut old, bench) = made(CORSAIR, 0x1B49, (65, 65), &[]);
        let told = bench.written();
        // Every key typed on is said once: 120 of them, none that has no key.
        let keys: Vec<u8> = told.iter().filter(|report| report[1..3] == [0x07, 0x40]).flat_map(|report| report[5..65].chunks(2).map(|pair| pair[0]).collect::<Vec<u8>>()).collect();
        assert_eq!((keys.len(), keys.contains(&0x31), keys.contains(&0x30)), (120, false, true));
        old.show(&vec![[1, 2, 3]; old.spots().len()]).unwrap();
        old.let_go();
        let sent = bench.written();
        let look = &sent[told.len()..];
        assert_eq!((look.len(), &look[0][1..6], &look[3][1..6], &look[11][1..6]), (13, &[0x7F, 1, 60, 0, 1][..], &[0x07, 0x28, 1, 3, 1][..], &[0x07, 0x28, 3, 3, 2][..]));
        assert_eq!(look[12][1..4], [0x07, 0x04, 0x01]);
        // A newer one that refuses the first way in is spoken to by the second.
        let fine: &[u8] = &[0];
        let (mut new, bench) = made(CORSAIR, 0x1B9B, (65, 1), &[fine, fine, &[0, 8, 0x0D, 3], fine]);
        let before = bench.written().len();
        new.show(&[[1, 2, 3], [4, 5, 6], [7, 8, 9]]).unwrap();
        let sent = &bench.written()[before..];
        assert_eq!((&sent[0][1..5], &sent[1][1..5], &sent[1][8..17]), (&[0x08, 0x0D, 1, 1][..], &[0x08, 0x06, 1, 9][..], &[1, 4, 7, 2, 5, 8, 3, 6, 9][..]));
    }
}
