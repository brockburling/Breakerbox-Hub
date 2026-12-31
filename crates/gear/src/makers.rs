//! Lit gear from SteelSeries, HyperX, Roccat, ASUS, Corsair and
//! Redragon. Each has a table row: what it is, where in Windows' list it
//! answers, and which of the ways below it is spoken to.
//!
//! How each is spoken to is known from the open project OpenRGB (read
//! 2026-12-27, GPL-2.0-or-later); the code is Breakerbox's own. Only the
//! colors shown right now are sent, and every "store this" message is
//! left out. The one exception is Redragon's mice, which take a color no
//! other way than into their memory: they get the steady color, seldom.

use crate::keys::{self, Key};
use crate::{Kind, Lit, Wire, grid};

const STEELSERIES: u16 = 0x1038;
const KINGSTON: u16 = 0x0951;
const HP: u16 = 0x03F0;
const ROCCAT: u16 = 0x1E7D;
const ASUS: u16 = 0x0B05;
const CORSAIR: u16 = 0x1B1C;
const REDRAGON: u16 = 0x04D9;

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
];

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
    row: &'static Row,
    talk: Talk,
    spots: Vec<(f32, f32)>,
    /// How long its messages are: written ones and feature reports.
    sizes: (usize, usize),
    /// Corsair's newer ones: the way in to the lights.
    door: u8,
    /// An ASUS board's own lights, and its headers for strips.
    board: (u8, u8),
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
    pub fn new(vid: u16, pid: u16, sizes: (usize, usize), wire: Box<dyn Wire>) -> Result<Made, String> {
        let row = KNOWN.iter().find(|row| (row.0, row.1) == (vid, pid)).ok_or("not a device Breakerbox knows")?;
        let mut made = Made { wire, row, talk: row.6, spots: Vec::new(), sizes, door: 0x22, board: (0, 0) };
        made.ready()?;
        made.spots = match made.talk {
            Aerox3 | Aerox5 | AeroxAir(_) => vec![(0.5, 0.0), (0.5, 0.5), (0.5, 1.0)],
            Rival3 => vec![(0.5, 0.0), (0.5, 0.35), (0.5, 0.7), (0.5, 1.0)],
            Rival5 => grid(1, 10),
            Rival100 | Haste | Core | KoneAir | Redragon => vec![(0.5, 0.5)],
            Rival300 | Dart | Raid => vec![(0.5, 1.0), (0.5, 0.2)],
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
            _ => Ok(()),
        }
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
        self.tell(self.look(colors))
    }

    fn pace(&self) -> u64 {
        match self.talk {
            Redragon => 2000,
            AuraMouse(..) | AuraBoard | AuraHub => 100,
            _ => 50,
        }
    }

    fn moves(&self) -> bool {
        self.talk != Redragon
    }

    fn again(&self) -> Option<u64> {
        match self.row.0 {
            // These go back to their own look when they hear nothing.
            KINGSTON | HP => Some(100),
            CORSAIR => Some(25_000),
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
            _ => Vec::new(),
        };
        let _ = self.tell(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{Bench, answering, bench};

    fn made(vid: u16, pid: u16, sizes: (usize, usize), answers: &[&[u8]]) -> (Made, Bench) {
        let (wire, bench) = if answers.is_empty() { bench() } else { answering(answers) };
        (Made::new(vid, pid, sizes, wire).unwrap(), bench)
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
