//! What Breakerbox Hub and Breakerbox Camera share: one block of memory
//! that the Hub writes each picture into and the camera reads from, and
//! the plain picture work both sides need. Nothing here touches Windows.
//!
//! The block: a short head, then one picture in NV12 (the brightness of
//! every dot, then the color of every two-by-two square).

use std::sync::atomic::{AtomicU32, Ordering};

/// The class Windows knows Breakerbox Camera by.
pub const CLASS_ID: u128 = 0x7B0E5F2A_4C1D_4E86_9A37_B2D6C8E1F043;
pub const CLASS_ID_TEXT: &str = "{7B0E5F2A-4C1D-4E86-9A37-B2D6C8E1F043}";
/// The block's name. In the namespace every session sees, because the
/// camera runs in Windows' camera service, outside the user's session.
pub const BLOCK_NAME: &str = "Global\\BreakerboxCameraPicture";
pub const CAMERA_NAME: &str = "Breakerbox Camera";

/// The names the block is looked for under, in turn: the one every
/// session sees, then the session's own (where the camera was made
/// inside an ordinary program). A test sets `BREAKERBOX_CAMERA_BLOCK`
/// to use a block of its own and stay clear of a camera really in use.
pub fn block_names() -> Vec<String> {
    match std::env::var("BREAKERBOX_CAMERA_BLOCK") {
        Ok(own) if !own.is_empty() && own.chars().all(|letter| letter.is_ascii_alphanumeric()) => vec![format!("Local\\{own}")],
        _ => vec![BLOCK_NAME.to_string(), BLOCK_NAME.replace("Global\\", "Local\\")],
    }
}

/// The biggest picture Breakerbox Camera gives other programs, which the
/// block has room for.
pub const WIDE: u32 = 1920;
pub const HIGH: u32 = 1080;

/// The size and smoothness Breakerbox Camera gives other programs. The
/// user chooses it in Breakerbox Hub, which leaves it in a small file
/// the camera reads when a program first asks for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub wide: u32,
    pub high: u32,
    pub per_second: u32,
}

impl Default for Format {
    fn default() -> Self {
        Format { wide: 1920, high: 1080, per_second: 30 }
    }
}

impl Format {
    /// The file's name, inside the folder for programs' own shared files.
    pub const FILE: &str = "camera-format.txt";
    pub const FOLDER: &str = "Breakerbox Hub";

    /// 720p or 1080p, at 30 or 60 a second. Anything else is the usual.
    pub fn of(high: u32, per_second: u32) -> Format {
        let (wide, high) = if high == 720 { (1280, 720) } else { (1920, 1080) };
        Format { wide, high, per_second: if per_second == 60 { 60 } else { 30 } }
    }

    pub fn text(&self) -> String {
        format!("{} {}", self.high, self.per_second)
    }

    /// What the file says, as far as it can be believed.
    pub fn read(text: &str) -> Format {
        let mut numbers = text.split_whitespace().take(2).map(|word| word.parse::<u32>().unwrap_or(0));
        Format::of(numbers.next().unwrap_or(0), numbers.next().unwrap_or(0))
    }
}

const MAGIC: u32 = 0x4358_4242;
const HEAD: usize = 64;
/// Room for the head and one picture of the full size.
pub const BLOCK_BYTES: usize = HEAD + nv12_bytes(WIDE, HIGH);

/// How many bytes an NV12 picture takes.
pub const fn nv12_bytes(wide: u32, high: u32) -> usize {
    (wide as usize * high as usize) * 3 / 2
}

/// The block, wherever it has been placed in memory.
pub struct Block {
    start: *mut u8,
}

// SAFETY: the block is plain bytes shared between programs; everything
// read from it is checked, and the head is only touched as atomics.
unsafe impl Send for Block {}
unsafe impl Sync for Block {}

impl Block {
    /// # Safety
    /// `start` must point at `BLOCK_BYTES` bytes that stay readable and
    /// writable, at a place a `u32` may sit, for as long as this is kept.
    pub unsafe fn at(start: *mut u8) -> Block {
        Block { start }
    }

    fn word(&self, place: usize) -> &AtomicU32 {
        // SAFETY: inside the head, on a four-byte boundary.
        unsafe { &*self.start.add(place * 4).cast::<AtomicU32>() }
    }

    /// Marks a fresh block as Breakerbox's. The camera does this when it
    /// makes the block.
    pub fn start_afresh(&self) {
        self.word(0).store(MAGIC, Ordering::SeqCst);
    }

    fn ours(&self) -> bool {
        self.word(0).load(Ordering::SeqCst) == MAGIC
    }

    /// The camera says a program asked it for a picture.
    pub fn asked(&self) {
        self.word(5).fetch_add(1, Ordering::SeqCst);
    }

    /// How many pictures programs have asked the camera for. The Hub
    /// watches it: while it climbs, somebody is using the camera.
    pub fn asks(&self) -> u32 {
        self.word(5).load(Ordering::SeqCst)
    }

    /// The number of the newest picture the Hub wrote.
    pub fn number(&self) -> u32 {
        self.word(6).load(Ordering::SeqCst)
    }

    /// The Hub writes one NV12 picture. Sizes must be even and no bigger
    /// than the full size; anything else is refused.
    pub fn write(&self, wide: u32, high: u32, nv12: &[u8]) -> bool {
        if !self.ours() || wide == 0 || high == 0 || wide > WIDE || high > HIGH || !wide.is_multiple_of(2) || !high.is_multiple_of(2) || nv12.len() != nv12_bytes(wide, high) {
            return false;
        }
        // Odd while it is being written.
        self.word(4).fetch_add(1, Ordering::SeqCst);
        self.word(2).store(wide, Ordering::SeqCst);
        self.word(3).store(high, Ordering::SeqCst);
        // SAFETY: the length was checked against the room after the head.
        unsafe { std::ptr::copy_nonoverlapping(nv12.as_ptr(), self.start.add(HEAD), nv12.len()) };
        self.word(6).fetch_add(1, Ordering::SeqCst);
        self.word(4).fetch_add(1, Ordering::SeqCst);
        true
    }

    /// The camera reads the newest whole picture into `into`, and gives
    /// back its size and number. `None` while one is being written, or
    /// when the head says something that can't be.
    pub fn read(&self, into: &mut Vec<u8>) -> Option<(u32, u32, u32)> {
        if !self.ours() {
            return None;
        }
        let before = self.word(4).load(Ordering::SeqCst);
        let (wide, high) = (self.word(2).load(Ordering::SeqCst), self.word(3).load(Ordering::SeqCst));
        if !before.is_multiple_of(2) || wide == 0 || high == 0 || wide > WIDE || high > HIGH || !wide.is_multiple_of(2) || !high.is_multiple_of(2) {
            return None;
        }
        let bytes = nv12_bytes(wide, high);
        into.resize(bytes, 0);
        // SAFETY: the size was checked against the room after the head.
        unsafe { std::ptr::copy_nonoverlapping(self.start.add(HEAD), into.as_mut_ptr(), bytes) };
        let number = self.word(6).load(Ordering::SeqCst);
        (self.word(4).load(Ordering::SeqCst) == before).then_some((wide, high, number))
    }
}

/// Whether a picture's brightness plainly runs over the whole of 0 to
/// 255, whatever the camera says of itself (some say 16 to 235 and send
/// the whole range): a picture kept to 16 to 235 has next to nothing
/// darker than 8, and a whole-range one with any shadow in it has
/// plenty. Looks at one dot in every few.
pub fn looks_whole_range(bright: &[u8]) -> bool {
    let (mut seen, mut very_dark) = (0usize, 0usize);
    for dot in bright.iter().step_by(61) {
        seen += 1;
        very_dark += usize::from(*dot < 8);
    }
    seen > 0 && very_dark * 500 > seen
}

/// An NV12 picture whose brightness runs over the whole of 0 to 255,
/// brought into 16 to 235 (and its colors into 16 to 240), which is how
/// Breakerbox Camera hands pictures on and what programs expect of a
/// camera. Without this, darks come out crushed and lights blown.
pub fn nv12_to_tv_range(nv12: &mut [u8], wide: u32, high: u32) {
    let dots = (wide as usize * high as usize).min(nv12.len());
    let (bright, color) = nv12.split_at_mut(dots);
    for byte in bright {
        *byte = (16 + ((u32::from(*byte) * 219 + 127) / 255)) as u8;
    }
    for byte in color {
        *byte = (128 + ((i32::from(*byte) - 128) * 224 + if *byte >= 128 { 127 } else { -127 }) / 255) as u8;
    }
}

/// A picture of four bytes a dot (red, green, blue, spare) made into
/// NV12 (the kind of color webcams use: black at 16, white at 235). An
/// odd last column or row is left off. `None` when there are
/// fewer bytes than the size says.
pub fn nv12_from_rgba(rgba: &[u8], wide: u32, high: u32, into: &mut Vec<u8>) -> Option<(u32, u32)> {
    let (full_wide, wide, high) = (wide as usize, wide as usize & !1, high as usize & !1);
    if wide == 0 || high == 0 || rgba.len() < full_wide * high * 4 {
        return None;
    }
    into.resize(wide * high * 3 / 2, 0);
    let (bright, color) = into.split_at_mut(wide * high);
    // The brightness of every dot, a row at a time (plain sums the
    // processor does many dots at once).
    for (row, out) in bright.chunks_exact_mut(wide).enumerate() {
        let dots = rgba[row * full_wide * 4..][..wide * 4].as_chunks::<4>().0;
        for (to, dot) in out.iter_mut().zip(dots) {
            *to = (16 + ((66 * u32::from(dot[0]) + 129 * u32::from(dot[1]) + 25 * u32::from(dot[2]) + 128) >> 8)) as u8;
        }
    }
    // The color of every two-by-two square, from the four dots' sum.
    for (row, out) in color.chunks_exact_mut(wide).enumerate() {
        let upper = rgba[row * 2 * full_wide * 4..][..wide * 4].as_chunks::<8>().0;
        let lower = rgba[(row * 2 + 1) * full_wide * 4..][..wide * 4].as_chunks::<8>().0;
        for ((to, up), low) in out.as_chunks_mut::<2>().0.iter_mut().zip(upper).zip(lower) {
            let sum = |part: usize| i32::from(up[part]) + i32::from(up[part + 4]) + i32::from(low[part]) + i32::from(low[part + 4]);
            let (red, green, blue) = (sum(0), sum(1), sum(2));
            // The sums are four dots' worth: two more places shifted.
            to[0] = (128 + ((-38 * red - 74 * green + 112 * blue + 512) >> 10)) as u8;
            to[1] = (128 + ((112 * red - 94 * green - 18 * blue + 512) >> 10)) as u8;
        }
    }
    Some((wide as u32, high as u32))
}

/// An NV12 picture turned where it lies: left and right swapped, or
/// upside down, or both.
pub fn nv12_turned(nv12: &mut [u8], wide: u32, high: u32, mirror: bool, flip: bool) {
    let (wide, high) = (wide as usize, high as usize);
    if wide == 0 || high < 2 || nv12.len() < wide * high * 3 / 2 || !(mirror || flip) {
        return;
    }
    let (bright, color) = nv12[..wide * high * 3 / 2].split_at_mut(wide * high);
    if flip {
        for (rows, of) in [(bright, high), (color, high / 2)] {
            for row in 0..of / 2 {
                let (above, below) = rows.split_at_mut((of - 1 - row) * wide);
                above[row * wide..(row + 1) * wide].swap_with_slice(&mut below[..wide]);
            }
        }
    }
    if mirror {
        let (bright, color) = nv12[..wide * high * 3 / 2].split_at_mut(wide * high);
        for row in bright.chunks_exact_mut(wide) {
            row.reverse();
        }
        // The two colors of a square stay in their order.
        for row in color.chunks_exact_mut(wide) {
            row.as_chunks_mut::<2>().0.reverse();
        }
    }
}

/// An NV12 picture stretched or shrunk to another size by taking the
/// nearest dot. Both sizes even.
pub fn nv12_resized(from: &[u8], (wide, high): (u32, u32), into: &mut [u8], (to_wide, to_high): (u32, u32)) -> bool {
    let (wide, high, to_wide, to_high) = (wide as usize, high as usize, to_wide as usize, to_high as usize);
    if from.len() < wide * high * 3 / 2 || into.len() < to_wide * to_high * 3 / 2 || wide == 0 || high == 0 {
        return false;
    }
    if (wide, high) == (to_wide, to_high) {
        into[..wide * high * 3 / 2].copy_from_slice(&from[..wide * high * 3 / 2]);
        return true;
    }
    let (bright, color) = into.split_at_mut(to_wide * to_high);
    for row in 0..to_high {
        let source = (row * high / to_high) * wide;
        for column in 0..to_wide {
            bright[row * to_wide + column] = from[source + column * wide / to_wide];
        }
    }
    for row in 0..to_high / 2 {
        let source = wide * high + (row * (high / 2) / (to_high / 2)) * wide;
        for column in 0..to_wide / 2 {
            let at = source + (column * (wide / 2) / (to_wide / 2)) * 2;
            color[row * to_wide + column * 2] = from[at];
            color[row * to_wide + column * 2 + 1] = from[at + 1];
        }
    }
    true
}

/// The ways a picture's bytes are laid out for programs on Windows 10,
/// which each know some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    /// As in the block.
    Nv12,
    /// Brightness and color turn about, dot by dot.
    Yuy2,
    /// As in the block, with the two colors apart.
    I420,
}

/// A size, a smoothness and a layout a program on Windows 10 can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub how: Write,
    pub wide: u32,
    pub high: u32,
    pub per_second: u32,
}

impl Shape {
    /// What programs are offered: the size the user chose first, and two
    /// smaller ones for programs that ask for less.
    pub fn offered(format: Format) -> Vec<Shape> {
        let mut sizes = vec![(format.wide, format.high)];
        sizes.extend([(1280, 720), (640, 360)].into_iter().filter(|size| *size != (format.wide, format.high)));
        sizes.into_iter().flat_map(|(wide, high)| [Write::Nv12, Write::Yuy2, Write::I420].map(|how| Shape { how, wide, high, per_second: format.per_second })).collect()
    }
}

/// How many bytes a picture of this shape takes.
pub fn as_written_bytes(shape: Shape) -> usize {
    if shape.how == Write::Yuy2 { shape.wide as usize * shape.high as usize * 2 } else { nv12_bytes(shape.wide, shape.high) }
}

/// An NV12 picture of the shape's size, laid out its way. Left alone
/// when either side is too small.
pub fn as_written(nv12: &[u8], shape: Shape, into: &mut [u8]) {
    let (wide, dots) = (shape.wide as usize, shape.wide as usize * shape.high as usize);
    if nv12.len() < dots * 3 / 2 || into.len() < as_written_bytes(shape) || wide == 0 {
        return;
    }
    let (bright, color) = nv12[..dots * 3 / 2].split_at(dots);
    match shape.how {
        Write::Nv12 => into[..dots * 3 / 2].copy_from_slice(&nv12[..dots * 3 / 2]),
        Write::I420 => {
            into[..dots].copy_from_slice(bright);
            let (blue, red) = into[dots..dots * 3 / 2].split_at_mut(dots / 4);
            for ((blue, red), pair) in blue.iter_mut().zip(red).zip(color.as_chunks::<2>().0) {
                (*blue, *red) = (pair[0], pair[1]);
            }
        }
        Write::Yuy2 => {
            for (row, out) in into[..dots * 2].chunks_exact_mut(wide * 2).enumerate() {
                let (bright, color) = (&bright[row * wide..][..wide], &color[row / 2 * wide..][..wide]);
                for ((to, bright), color) in out.as_chunks_mut::<4>().0.iter_mut().zip(bright.as_chunks::<2>().0).zip(color.as_chunks::<2>().0) {
                    *to = [bright[0], color[0], bright[1], color[1]];
                }
            }
        }
    }
}

/// Five-by-seven letters, a row a byte, for the words on the still.
fn letter(letter: char) -> [u8; 7] {
    match letter {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        _ => [0; 7],
    }
}

/// The picture shown while Breakerbox Hub isn't sending one: dark, with
/// the camera's name in the middle.
pub fn still(wide: u32, high: u32) -> Vec<u8> {
    let (wide, high) = (wide as usize, high as usize);
    let mut nv12 = vec![0u8; wide * high * 3 / 2];
    let (bright, color) = nv12.split_at_mut(wide * high);
    bright.fill(28);
    color.fill(128);
    let words = "BREAKERBOX CAMERA";
    // Each dot of a letter is a square this big; a letter is six wide
    // with its gap.
    let dot = (wide / (words.len() * 6 * 2)).max(1);
    let (left, top) = ((wide - words.len() * 6 * dot) / 2, (high - 7 * dot) / 2);
    for (place, one) in words.chars().enumerate() {
        for (row, bits) in letter(one).iter().enumerate() {
            for column in 0..5 {
                if bits & (0b10000 >> column) == 0 {
                    continue;
                }
                for y in 0..dot {
                    let start = (top + row * dot + y) * wide + left + (place * 6 + column) * dot;
                    bright[start..start + dot].fill(200);
                }
            }
        }
    }
    nv12
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block in ordinary memory, kept where a `u32` may sit.
    fn block() -> (Vec<u32>, Block) {
        let mut room = vec![0u32; BLOCK_BYTES.div_ceil(4)];
        // SAFETY: `room` outlives the block in every test.
        let block = unsafe { Block::at(room.as_mut_ptr().cast()) };
        (room, block)
    }

    #[test]
    fn a_picture_written_is_the_picture_read_with_its_size_and_number() {
        let (_room, block) = block();
        let mut got = Vec::new();
        assert_eq!(block.read(&mut got), None, "a block nobody has started was read");
        block.start_afresh();
        assert_eq!(block.read(&mut got), None, "no picture yet");
        let picture: Vec<u8> = (0..nv12_bytes(640, 360)).map(|n| (n % 251) as u8).collect();
        assert!(block.write(640, 360, &picture));
        assert_eq!(block.read(&mut got), Some((640, 360, 1)));
        assert_eq!(got, picture);
        assert!(block.write(640, 360, &picture));
        assert_eq!(block.read(&mut got).map(|(_, _, number)| number), Some(2));
    }

    #[test]
    fn a_picture_that_cant_be_is_refused_both_ways() {
        let (_room, block) = block();
        block.start_afresh();
        assert!(!block.write(4000, 2000, &vec![0; nv12_bytes(4000, 2000)]), "bigger than the block");
        assert!(!block.write(641, 360, &vec![0; nv12_bytes(641, 360)]), "an odd size");
        assert!(!block.write(640, 360, &[0; 10]), "fewer bytes than the size says");
        assert!(!block.write(0, 0, &[]));
        // A head that says something that can't be (another program's
        // doing) is not believed.
        assert!(block.write(640, 360, &vec![7; nv12_bytes(640, 360)]));
        block.word(2).store(100_000, Ordering::SeqCst);
        assert_eq!(block.read(&mut Vec::new()), None);
        // Half written: left alone.
        block.word(2).store(640, Ordering::SeqCst);
        block.word(4).fetch_add(1, Ordering::SeqCst);
        assert_eq!(block.read(&mut Vec::new()), None);
    }

    #[test]
    fn the_hub_can_see_that_somebody_is_using_the_camera() {
        let (_room, block) = block();
        block.start_afresh();
        let before = block.asks();
        block.asked();
        block.asked();
        assert_eq!(block.asks(), before + 2);
    }

    #[test]
    fn a_picture_is_laid_out_each_way_windows_10_programs_know() {
        // Four dots by two, and the colors of its two squares.
        let nv12 = [1, 2, 3, 4, 5, 6, 7, 8, 50, 60, 51, 61];
        let shape = |how| Shape { how, wide: 4, high: 2, per_second: 30 };
        let written = |how| {
            let mut into = vec![0; as_written_bytes(shape(how))];
            as_written(&nv12, shape(how), &mut into);
            into
        };
        assert_eq!(written(Write::Nv12), nv12);
        assert_eq!(written(Write::I420), [1, 2, 3, 4, 5, 6, 7, 8, 50, 51, 60, 61]);
        assert_eq!(written(Write::Yuy2), [1, 50, 2, 60, 3, 51, 4, 61, 5, 50, 6, 60, 7, 51, 8, 61]);
        // Too little room: nothing is written.
        let mut small = [9; 11];
        as_written(&nv12, shape(Write::Nv12), &mut small);
        assert_eq!(small, [9; 11]);
        let offered = Shape::offered(Format::of(720, 60));
        assert_eq!((offered.len(), offered[0]), (6, Shape { how: Write::Nv12, wide: 1280, high: 720, per_second: 60 }));
        assert_eq!(Shape::offered(Format::default()).len(), 9);
    }

    #[test]
    fn colors_come_out_as_the_brightness_and_color_tv_uses() {
        let mut nv12 = Vec::new();
        // White, black / red, blue.
        let rgba = [255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255];
        assert_eq!(nv12_from_rgba(&rgba, 2, 2, &mut nv12), Some((2, 2)));
        assert_eq!(nv12.len(), 6);
        assert_eq!((nv12[0], nv12[1]), (235, 16), "white and black");
        assert!((80..=83).contains(&nv12[2]) && (39..=42).contains(&nv12[3]), "red and blue: {nv12:?}");
        // All grey: no color at all.
        nv12_from_rgba(&[90, 90, 90, 255].repeat(4), 2, 2, &mut nv12);
        assert_eq!(nv12[4..], [128, 128]);
        // An odd size loses its last column and row; too few bytes is refused.
        assert_eq!(nv12_from_rgba(&[0; 3 * 3 * 4], 3, 3, &mut nv12), Some((2, 2)));
        assert_eq!(nv12_from_rgba(&[0; 8], 2, 2, &mut nv12), None);
    }

    #[test]
    fn a_whole_range_picture_is_brought_into_the_range_programs_expect() {
        // Brightness 0, 128 and 255, and three colors: none, least, most.
        let mut nv12 = vec![0u8, 128, 255, 128, 128, 0, 255, 128];
        // Laid out as four dots by two with their colors would be: here
        // only the split between brightness and color matters.
        nv12_to_tv_range(&mut nv12, 2, 2);
        assert_eq!(nv12[..4], [16, 126, 235, 126]);
        assert_eq!(nv12[4..], [128, 16, 240, 128]);
    }

    #[test]
    fn a_camera_that_sends_the_whole_range_is_told_by_its_darkest_dots() {
        // Kept to 16 and up, however dark the room: not the whole range.
        let tv: Vec<u8> = (0..100_000).map(|at| 16 + (at % 200) as u8).collect();
        assert!(!looks_whole_range(&tv));
        assert!(!looks_whole_range(&vec![16; 100_000]));
        // A shadowed corner down at 0 to 5: the whole range.
        let whole: Vec<u8> = (0..100_000).map(|at| if at % 20 == 0 { (at % 6) as u8 } else { 120 }).collect();
        assert!(looks_whole_range(&whole));
        // A stray dark dot or two proves nothing.
        let mut stray = tv.clone();
        stray[0] = 0;
        assert!(!looks_whole_range(&stray));
        assert!(!looks_whole_range(&[]));
    }

    #[test]
    fn an_nv12_picture_is_mirrored_and_flipped_where_it_lies() {
        // Four by two: brightness 1..8, then two squares' colors.
        let made = || vec![1u8, 2, 3, 4, 5, 6, 7, 8, 10, 11, 20, 21];
        let mut mirrored = made();
        nv12_turned(&mut mirrored, 4, 2, true, false);
        assert_eq!(mirrored, [4, 3, 2, 1, 8, 7, 6, 5, 20, 21, 10, 11]);
        let mut flipped = made();
        nv12_turned(&mut flipped, 4, 2, false, true);
        assert_eq!(flipped, [5, 6, 7, 8, 1, 2, 3, 4, 10, 11, 20, 21]);
        // Four high: the color rows swap too.
        let mut tall: Vec<u8> = (1..=16).chain([30, 31, 32, 33, 40, 41, 42, 43]).collect();
        nv12_turned(&mut tall, 4, 4, false, true);
        assert_eq!(tall[..4], [13, 14, 15, 16]);
        assert_eq!(tall[16..], [40, 41, 42, 43, 30, 31, 32, 33]);
        let mut same = made();
        nv12_turned(&mut same, 4, 2, false, false);
        assert_eq!(same, made());
        // Too few bytes: left alone.
        let mut short = vec![1u8, 2, 3];
        nv12_turned(&mut short, 4, 2, true, true);
        assert_eq!(short, [1, 2, 3]);
    }

    #[test]
    fn a_picture_is_stretched_to_the_size_the_camera_gives() {
        let mut small = Vec::new();
        // Left half white, right half black, four by two.
        let rgba: Vec<u8> = (0..2).flat_map(|_| [255u8, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255]).collect();
        nv12_from_rgba(&rgba, 4, 2, &mut small).unwrap();
        let mut big = vec![0u8; nv12_bytes(8, 4)];
        assert!(nv12_resized(&small, (4, 2), &mut big, (8, 4)));
        assert_eq!(big[..8], [235, 235, 235, 235, 16, 16, 16, 16]);
        assert_eq!(big[24..32], [235, 235, 235, 235, 16, 16, 16, 16]);
        assert!(big[32..].iter().all(|color| *color == 128));
        // The same size is a plain copy; too little room is refused.
        let mut same = vec![0u8; small.len()];
        assert!(nv12_resized(&small, (4, 2), &mut same, (4, 2)));
        assert_eq!(same, small);
        assert!(!nv12_resized(&small, (4, 2), &mut [0; 4], (8, 4)));
    }

    #[test]
    fn the_still_is_dark_with_light_letters_in_the_middle() {
        let nv12 = still(WIDE, HIGH);
        assert_eq!(nv12.len(), nv12_bytes(WIDE, HIGH));
        let (wide, high) = (WIDE as usize, HIGH as usize);
        let lit = nv12[..wide * high].iter().filter(|bright| **bright > 100).count();
        assert!(lit > 2000 && lit < wide * high / 20, "{lit} light dots");
        // The corners are dark; the letters sit across the middle row.
        assert_eq!((nv12[0], nv12[wide * high - 1]), (28, 28));
        assert!(nv12[high / 2 * wide..(high / 2 + 1) * wide].iter().any(|bright| *bright > 100));
        assert!(nv12[wide * high..].iter().all(|color| *color == 128));
    }

    #[test]
    fn the_cameras_size_and_smoothness_are_one_of_four_whatever_the_file_says() {
        assert_eq!(Format::default(), Format { wide: 1920, high: 1080, per_second: 30 });
        assert_eq!(Format::read("720 60"), Format { wide: 1280, high: 720, per_second: 60 });
        assert_eq!(Format::read("1080 60\n"), Format { wide: 1920, high: 1080, per_second: 60 });
        for strange in ["", "banana", "99999 99999", "720", "-1 -1", "720 60 and more"] {
            let format = Format::read(strange);
            assert!([(1280, 720), (1920, 1080)].contains(&(format.wide, format.high)) && [30, 60].contains(&format.per_second), "{strange:?} gave {format:?}");
        }
        assert_eq!(Format::read("720"), Format { wide: 1280, high: 720, per_second: 30 });
        for format in [Format::of(720, 30), Format::of(720, 60), Format::of(1080, 30), Format::of(1080, 60)] {
            assert_eq!(Format::read(&format.text()), format);
        }
    }

    #[test]
    fn the_class_id_reads_the_same_as_its_number() {
        let digits: String = CLASS_ID_TEXT.chars().filter(|letter| letter.is_ascii_hexdigit()).collect();
        assert_eq!(u128::from_str_radix(&digits, 16), Ok(CLASS_ID));
    }
}
