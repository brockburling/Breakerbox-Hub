//! A small JPEG writer, for the pictures on a Stream Deck's keys: plain
//! ("baseline") JPEG with the standard's own example tables, every color
//! at full size. Written from the standard (ITU-T T.81).

use std::f32::consts::PI;

/// The order a block's 64 values are written in.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// How coarsely each value is kept: fine enough for small letters.
const COARSE: u8 = 4;

/// The standard's example codes for brightness (tables K.3 and K.5): how
/// many there are of each length, and what they stand for. Used for the
/// colors as well, which costs a little size and nothing else.
const DC_COUNTS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_COUNTS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D];
const AC_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A,
    0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94,
    0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8,
    0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
];

/// Each value's code and its length, worked out from the counts.
fn codes(counts: &[u8; 16], values: &[u8]) -> Vec<(u16, u8)> {
    let mut table = vec![(0u16, 0u8); 256];
    let (mut code, mut at) = (0u32, 0);
    for (length, count) in counts.iter().enumerate() {
        for _ in 0..*count {
            table[usize::from(values[at])] = (code as u16, length as u8 + 1);
            code += 1;
            at += 1;
        }
        code <<= 1;
    }
    table
}

#[derive(Default)]
struct Bits {
    file: Vec<u8>,
    held: u32,
    count: u8,
}

impl Bits {
    fn put(&mut self, value: u32, length: u8) {
        for bit in (0..length).rev() {
            self.held = self.held << 1 | (value >> bit & 1);
            self.count += 1;
            if self.count == 8 {
                self.file.push(self.held as u8);
                // A full byte is followed by an empty one, so it isn't taken for a mark.
                if self.held as u8 == 0xFF {
                    self.file.push(0);
                }
                (self.held, self.count) = (0, 0);
            }
        }
    }
}

/// How many bits a value needs, and those bits as the standard writes them.
fn sized(value: i32) -> (u8, u32) {
    let size = 32 - value.unsigned_abs().leading_zeros() as u8;
    (size, if value < 0 { (value - 1) as u32 & ((1u32 << size) - 1) } else { value as u32 })
}

fn mark(file: &mut Vec<u8>, what: u8, body: &[u8]) {
    file.extend([0xFF, what]);
    file.extend((body.len() as u16 + 2).to_be_bytes());
    file.extend(body);
}

/// A picture as a JPEG file. `dots` go row by row from the top left.
pub fn encode(dots: &[[u8; 3]], width: usize, height: usize) -> Vec<u8> {
    let mut out = Bits { file: vec![0xFF, 0xD8], ..Bits::default() };
    mark(&mut out.file, 0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    mark(&mut out.file, 0xDB, &[&[0u8][..], &[COARSE; 64]].concat());
    let [high_h, low_h] = (height as u16).to_be_bytes();
    let [high_w, low_w] = (width as u16).to_be_bytes();
    mark(&mut out.file, 0xC0, &[8, high_h, low_h, high_w, low_w, 3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0]);
    mark(&mut out.file, 0xC4, &[&[0x00][..], &DC_COUNTS, &DC_VALUES].concat());
    mark(&mut out.file, 0xC4, &[&[0x10][..], &AC_COUNTS, &AC_VALUES].concat());
    mark(&mut out.file, 0xDA, &[3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
    let (dc, ac) = (codes(&DC_COUNTS, &DC_VALUES), codes(&AC_COUNTS, &AC_VALUES));
    let wave: [[f32; 8]; 8] = std::array::from_fn(|u| std::array::from_fn(|x| ((2 * x + 1) as f32 * u as f32 * PI / 16.0).cos() * if u == 0 { 0.5 / 2f32.sqrt() } else { 0.5 }));
    let mut before = [0i32; 3];
    for top in (0..height).step_by(8) {
        for left in (0..width).step_by(8) {
            for (part, before) in before.iter_mut().enumerate() {
                // One block of eight by eight, the edge repeated past the picture's end.
                let block: [[f32; 8]; 8] = std::array::from_fn(|y| {
                    std::array::from_fn(|x| {
                        let [red, green, blue] = dots[(top + y).min(height - 1) * width + (left + x).min(width - 1)].map(f32::from);
                        match part {
                            0 => 0.299 * red + 0.587 * green + 0.114 * blue - 128.0,
                            1 => -0.168_736 * red - 0.331_264 * green + 0.5 * blue,
                            _ => 0.5 * red - 0.418_688 * green - 0.081_312 * blue,
                        }
                    })
                });
                // Across, then down.
                let across: [[f32; 8]; 8] = std::array::from_fn(|y| std::array::from_fn(|u| (0..8).map(|x| block[y][x] * wave[u][x]).sum()));
                let value = |at: usize| ((0..8).map(|y| across[y][at % 8] * wave[at / 8][y]).sum::<f32>() / f32::from(COARSE)).round() as i32;
                let all: [i32; 64] = std::array::from_fn(|at| value(ZIGZAG[at]));
                let (size, bits) = sized(all[0] - *before);
                *before = all[0];
                let (code, length) = dc[usize::from(size)];
                out.put(code.into(), length);
                out.put(bits, size);
                let mut nothing = 0u8;
                for value in &all[1..] {
                    if *value == 0 {
                        nothing += 1;
                        continue;
                    }
                    while nothing > 15 {
                        let (code, length) = ac[0xF0];
                        out.put(code.into(), length);
                        nothing -= 16;
                    }
                    let (size, bits) = sized(*value);
                    let (code, length) = ac[usize::from(nothing << 4 | size)];
                    out.put(code.into(), length);
                    out.put(bits, size);
                    nothing = 0;
                }
                if nothing > 0 {
                    let (code, length) = ac[0];
                    out.put(code.into(), length);
                }
            }
        }
    }
    // The last byte is filled up with ones.
    while out.count != 0 {
        out.put(1, 1);
    }
    out.file.extend([0xFF, 0xD9]);
    out.file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_back_as_it_was() {
        // Edges, a slope and strong colors, at a size that isn't a whole number of blocks.
        let (width, height) = (75, 50);
        let dots: Vec<[u8; 3]> = (0..width * height)
            .map(|at| {
                let (x, y) = (at % width, at / width);
                if x < 20 { [255, 0, 40] } else if (30..36).contains(&x) { [255, 255, 255] } else { [(x * 3) as u8, (y * 5) as u8, 90] }
            })
            .collect();
        let file = encode(&dots, width, height);
        let mut decoder = zune_jpeg::JpegDecoder::new(zune_core::bytestream::ZCursor::new(&file));
        let back = decoder.decode().expect("a real JPEG");
        assert_eq!((decoder.dimensions(), back.len()), (Some((width, height)), width * height * 3));
        let off: u32 = back.iter().zip(dots.iter().flatten()).map(|(has, was)| u32::from(has.abs_diff(*was))).sum();
        assert!(off / (back.len() as u32) < 4, "off by {} on average", off as f32 / back.len() as f32);
    }
}
