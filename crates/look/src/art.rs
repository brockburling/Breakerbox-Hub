//! Breakerbox's own pictures, shared by the program and its Setup.

const LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo-256.png");

/// The logo as plain pixels: red, green, blue, alpha, with its width and
/// height.
pub fn logo_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(LOGO_PNG)).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(frame.buffer_size());
    let plain = frame.color_type == png::ColorType::Rgba && frame.bit_depth == png::BitDepth::Eight;
    plain.then_some((pixels, frame.width, frame.height))
}
