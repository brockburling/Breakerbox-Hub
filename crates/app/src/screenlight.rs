//! The colors on the main screen, for lighting that goes by them.
//!
//! Eight times a second Windows is asked what the main screen shows,
//! which is boiled down to a few colors across and down. The picture
//! itself is never kept, written or sent anywhere, and no program is
//! touched: it is the screen as Windows shows it, the way a screenshot
//! or a screen share takes it. Nothing runs unless a light goes by the
//! screen.
//!
//! The graphics card does the work where it can ("desktop duplication",
//! Windows' own way for screen sharing): the picture is made small on
//! the card, only a few thousand dots are read back, and a screen that
//! hasn't changed costs nothing. Where that isn't to be had, Windows is
//! asked for a small copy the plain way (64 by 36 dots), which costs the
//! processor more.

use breakerbox_cooling::live::{ACROSS, DOWN};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How often the screen is looked at, and how long after the last use that stops.
const EVERY: Duration = Duration::from_millis(125);
const UNTIL: u64 = 4000;
/// The small copy: four dots each way for every color kept.
const WIDE: usize = ACROSS * 4;
const HIGH: usize = DOWN * 4;

static RUNNING: AtomicBool = AtomicBool::new(false);
static HEEDED: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static SINCE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Said by whoever shows a light that goes by the screen, again and
/// again while they do: the looking begins with the first and ends a
/// few seconds after the last.
pub fn heed() {
    HEEDED.store(now(), Ordering::Relaxed);
    if cfg!(test) || RUNNING.swap(true, Ordering::Relaxed) {
        return;
    }
    let begun = std::thread::Builder::new().name("screen for lights".into()).spawn(|| {
        #[cfg(windows)]
        look();
        breakerbox_cooling::live::set_screen(None);
        RUNNING.store(false, Ordering::Relaxed);
    });
    if begun.is_err() {
        RUNNING.store(false, Ordering::Relaxed);
    }
}

/// A small picture of the screen (`wide` by `high` dots of blue, green,
/// red and a spare byte, each row `pitch` bytes long) as the colors
/// kept: each the average of its part of the picture, a little stronger
/// in color, since an average comes out pale.
fn boiled(dots: &[u8], wide: usize, high: usize, pitch: usize) -> Vec<[f32; 3]> {
    (0..ACROSS * DOWN)
        .map(|at| {
            let (column, row) = (at % ACROSS, at / ACROSS);
            let (mut sum, mut count) = ([0u32; 3], 0u32);
            for down in row * high / DOWN..(row + 1) * high / DOWN {
                for across in column * wide / ACROSS..(column + 1) * wide / ACROSS {
                    let dot = down * pitch + across * 4;
                    if let Some([blue, green, red, _]) = dots.get(dot..dot + 4).and_then(|dot| <[u8; 4]>::try_from(dot).ok()) {
                        sum = [sum[0] + u32::from(red), sum[1] + u32::from(green), sum[2] + u32::from(blue)];
                        count += 1;
                    }
                }
            }
            let color = sum.map(|part| part as f32 / count.max(1) as f32);
            let gray = (color[0] + color[1] + color[2]) / 3.0;
            color.map(|part| (gray + (part - gray) * 1.35).clamp(0.0, 255.0))
        })
        .collect()
}

/// Each color part of the way from what it was to what it is now, so a cut in a film is a quick fade and not a flash.
fn eased(shown: &mut Vec<[f32; 3]>, now: &[[f32; 3]]) -> Vec<[u8; 3]> {
    if shown.len() != now.len() {
        *shown = now.to_vec();
    }
    for (shown, now) in shown.iter_mut().zip(now) {
        for part in 0..3 {
            shown[part] += (now[part] - shown[part]) * 0.5;
        }
    }
    shown.iter().map(|color| color.map(|part| part.round() as u8)).collect()
}

#[cfg(windows)]
mod real {
    use super::{HIGH, WIDE};
    use windows_sys::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    /// What is needed to take the small copy, kept between looks.
    pub struct Eye {
        screen: HDC,
        small: HDC,
        picture: HBITMAP,
        before: HGDIOBJ,
        dots: *const u8,
    }

    impl Eye {
        pub fn open() -> Option<Eye> {
            // SAFETY: plain calls into Windows; each thing made here is
            // checked, and let go of in `drop`. The picture's dots belong
            // to the picture and live as long as it does.
            unsafe {
                let screen = GetDC(std::ptr::null_mut());
                let small = CreateCompatibleDC(screen);
                let mut about: BITMAPINFO = std::mem::zeroed();
                // (A height below zero: the first row is the top one.)
                about.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: WIDE as i32, biHeight: -(HIGH as i32), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                let mut dots: *mut core::ffi::c_void = std::ptr::null_mut();
                let picture = CreateDIBSection(screen, &about, DIB_RGB_COLORS, &mut dots, std::ptr::null_mut(), 0);
                if screen.is_null() || small.is_null() || picture.is_null() || dots.is_null() {
                    if !picture.is_null() {
                        DeleteObject(picture);
                    }
                    if !small.is_null() {
                        DeleteDC(small);
                    }
                    if !screen.is_null() {
                        ReleaseDC(std::ptr::null_mut(), screen);
                    }
                    return None;
                }
                let before = SelectObject(small, picture);
                // Dots are picked, not blended: many times quicker, and the averaging afterwards evens them out.
                SetStretchBltMode(small, COLORONCOLOR);
                Some(Eye { screen, small, picture, before, dots: dots.cast() })
            }
        }

        /// The main screen right now, as the small copy's dots.
        pub fn look(&mut self) -> Option<&[u8]> {
            // SAFETY: both ends are alive; the dots are read once Windows says it is done drawing them.
            unsafe {
                let (wide, high) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
                if wide <= 0 || high <= 0 || StretchBlt(self.small, 0, 0, WIDE as i32, HIGH as i32, self.screen, 0, 0, wide, high, SRCCOPY) == 0 {
                    return None;
                }
                GdiFlush();
                Some(std::slice::from_raw_parts(self.dots, WIDE * HIGH * 4))
            }
        }
    }

    impl Drop for Eye {
        fn drop(&mut self) {
            // SAFETY: made in `open`, and not used after this.
            unsafe {
                SelectObject(self.small, self.before);
                DeleteObject(self.picture);
                DeleteDC(self.small);
                ReleaseDC(std::ptr::null_mut(), self.screen);
            }
        }
    }
}

/// The screen by way of the graphics card.
#[cfg(windows)]
mod card {
    use super::{HIGH, WIDE};
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
        ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource};
    use windows::core::Interface;

    pub struct Eye {
        duplication: IDXGIOutputDuplication,
        context: ID3D11DeviceContext,
        /// The whole screen, with smaller and smaller copies of itself made on the card.
        whole: ID3D11Texture2D,
        view: ID3D11ShaderResourceView,
        /// The smallest copy that is still big enough, where the processor can read it.
        small: ID3D11Texture2D,
        level: u32,
        size: (usize, usize),
        seen: bool,
    }

    pub enum Seen {
        /// Nothing on the screen has changed.
        Same,
        New(Vec<[f32; 3]>),
        /// Windows took the screen away (another mode, a game taking it over): to be opened anew.
        Lost,
    }

    impl Eye {
        /// `None` where the screen can't be had this way: no such graphics card, a screen turned on its side, a remote session.
        pub fn open() -> Option<Eye> {
            // SAFETY: plain calls into Windows' graphics parts. Everything
            // made is held by a counted reference that lets go by itself;
            // every structure is filled in whole before it is passed.
            unsafe {
                let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
                // The main screen is the one whose top left corner is the desktop's.
                let (adapter, output) = (0..8).find_map(|number| {
                    let adapter = factory.EnumAdapters1(number).ok()?;
                    let output = (0..8).find_map(|number| {
                        let output = adapter.EnumOutputs(number).ok()?;
                        let about = output.GetDesc().ok()?;
                        (about.AttachedToDesktop.as_bool() && about.DesktopCoordinates.left == 0 && about.DesktopCoordinates.top == 0).then_some(output)
                    })?;
                    Some((adapter, output))
                })?;
                let (mut device, mut context) = (None::<ID3D11Device>, None::<ID3D11DeviceContext>);
                D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).ok()?;
                let (device, context) = (device?, context?);
                let duplication = output.cast::<IDXGIOutput1>().ok()?.DuplicateOutput(&device).ok()?;
                let about = duplication.GetDesc();
                let upright = about.Rotation == DXGI_MODE_ROTATION_IDENTITY || about.Rotation == DXGI_MODE_ROTATION_UNSPECIFIED;
                if !upright || about.ModeDesc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                    return None;
                }
                let (wide, high) = (about.ModeDesc.Width, about.ModeDesc.Height);
                // Halved as often as leaves enough dots for every color kept.
                let level = (0..16u32).take_while(|level| (wide >> level) as usize >= WIDE && (high >> level) as usize >= HIGH).last()?;
                let one = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
                let whole_is = D3D11_TEXTURE2D_DESC {
                    Width: wide,
                    Height: high,
                    MipLevels: 0,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: one,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                };
                let mut whole = None::<ID3D11Texture2D>;
                device.CreateTexture2D(&whole_is, None, Some(&mut whole)).ok()?;
                let whole = whole?;
                let mut view = None::<ID3D11ShaderResourceView>;
                device.CreateShaderResourceView(&whole, None, Some(&mut view)).ok()?;
                let size = ((wide >> level) as usize, (high >> level) as usize);
                let small_is = D3D11_TEXTURE2D_DESC { Width: size.0 as u32, Height: size.1 as u32, MipLevels: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..whole_is };
                let mut small = None::<ID3D11Texture2D>;
                device.CreateTexture2D(&small_is, None, Some(&mut small)).ok()?;
                Some(Eye { duplication, context, whole, view: view?, small: small?, level, size, seen: false })
            }
        }

        /// What the screen shows now, if that has changed since the last
        /// look. Doesn't wait, but for the very first picture, a quarter
        /// of a second at most.
        pub fn look(&mut self) -> Seen {
            // SAFETY: as in `open`. The picture Windows lends is let go of
            // before the next is asked for; the small copy's dots are read
            // only between `Map` and `Unmap`, within the length it has.
            unsafe {
                let mut about = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut lent = None::<IDXGIResource>;
                match self.duplication.AcquireNextFrame(if self.seen { 0 } else { 250 }, &mut about, &mut lent) {
                    Ok(()) => {}
                    Err(why) if why.code() == DXGI_ERROR_WAIT_TIMEOUT => return Seen::Same,
                    Err(_) => return Seen::Lost,
                }
                // (With only the pointer moved there is no new picture; the first look takes what there is.)
                let new = about.LastPresentTime != 0 || !self.seen;
                let picture = lent.take().filter(|_| new).and_then(|lent| lent.cast::<ID3D11Texture2D>().ok());
                if let Some(picture) = &picture {
                    self.context.CopySubresourceRegion(&self.whole, 0, 0, 0, 0, picture, 0, None);
                }
                let copied = picture.is_some();
                drop(picture);
                let _ = self.duplication.ReleaseFrame();
                if !copied {
                    return Seen::Same;
                }
                self.context.GenerateMips(&self.view);
                self.context.CopySubresourceRegion(&self.small, 0, 0, 0, 0, &self.whole, self.level, None);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if self.context.Map(&self.small, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() || mapped.pData.is_null() {
                    return Seen::Lost;
                }
                let pitch = mapped.RowPitch as usize;
                let dots = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * (self.size.1 - 1) + self.size.0 * 4);
                // What Windows lends right after the start can be an empty sheet, not the
                // screen: every dot see-through (seen on this PC). A black screen is solid.
                let solid = (0..self.size.1).any(|row| dots[row * pitch..row * pitch + self.size.0 * 4].as_chunks::<4>().0.iter().any(|dot| dot[3] != 0));
                let colors = solid.then(|| super::boiled(dots, self.size.0, self.size.1, pitch));
                self.context.Unmap(&self.small, 0);
                self.seen |= solid;
                colors.map_or(Seen::Same, Seen::New)
            }
        }
    }
}

#[cfg(windows)]
fn look() {
    // The graphics card's way where it is to be had; asked for again
    // now and then where it isn't, and a moment after it was lost.
    let mut card = card::Eye::open();
    let mut plain: Option<real::Eye> = None;
    let mut asked = Instant::now();
    let mut again = Duration::from_secs(10);
    let (mut wanted, mut shown) = (Vec::new(), Vec::new());
    let since = Instant::now();
    while now().saturating_sub(HEEDED.load(Ordering::Relaxed)) < UNTIL {
        let began = Instant::now();
        {
            let _looking = crate::log::doing("looking at the screen for the lights", Duration::from_millis(400));
            if card.is_none() && asked.elapsed() >= again {
                (card, asked, again) = (card::Eye::open(), Instant::now(), Duration::from_secs(10));
            }
            crate::log::stands("screen for lights", if card.is_some() { "read through the graphics card" } else { "read the plain way" });
            match card.as_mut().map(card::Eye::look) {
                Some(card::Seen::New(colors)) => wanted = colors,
                Some(card::Seen::Same) => {}
                Some(card::Seen::Lost) => (card, asked, again) = (None, Instant::now(), Duration::from_secs(1)),
                None => {
                    if plain.is_none() {
                        plain = real::Eye::open();
                    }
                    if let Some(dots) = plain.as_mut().and_then(real::Eye::look) {
                        wanted = boiled(dots, WIDE, HIGH, WIDE * 4);
                    }
                }
            }
            // The card only tells of changes: a screen that stands still from the start is read the plain way, once.
            if card.is_some() && wanted.is_empty() && since.elapsed() > Duration::from_secs(1) {
                if let Some(dots) = real::Eye::open().as_mut().and_then(real::Eye::look) {
                    wanted = boiled(dots, WIDE, HIGH, WIDE * 4);
                }
            } else if card.is_some() {
                plain = None;
            }
            if !wanted.is_empty() {
                breakerbox_cooling::live::set_screen(Some(&eased(&mut shown, &wanted)));
            }
        }
        std::thread::sleep(EVERY.saturating_sub(began.elapsed()).max(Duration::from_millis(20)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_copy_is_boiled_down_to_a_few_stronger_colors_that_ease_in() {
        // The left half a dull red, the right half gray.
        let dots: Vec<u8> = (0..WIDE * HIGH).flat_map(|dot| if dot % WIDE < WIDE / 2 { [60, 60, 160, 0] } else { [90, 90, 90, 0] }).collect();
        let colors = boiled(&dots, WIDE, HIGH, WIDE * 4);
        assert_eq!(colors.len(), ACROSS * DOWN);
        let (red, gray) = (colors[0], colors[ACROSS - 1]);
        assert!(red[0] > 170.0 && red[1] < 55.0, "{red:?}");
        assert_eq!(gray, [90.0; 3], "gray stays gray");
        // Half of the way each time.
        let mut shown = vec![[0.0; 3]; colors.len()];
        assert_eq!(eased(&mut shown, &colors)[ACROSS - 1], [45; 3]);
        assert_eq!(eased(&mut shown, &colors)[ACROSS - 1], [68; 3]);
        assert!(boiled(&[], WIDE, HIGH, WIDE * 4).iter().all(|color| *color == [0.0; 3]));
        // A picture of another size, with rows longer than their dots: the same colors.
        let (wide, high, pitch) = (80usize, 45usize, 336usize);
        let dots: Vec<u8> = (0..high).flat_map(|_| (0..pitch / 4).flat_map(|dot| if dot < wide / 2 { [60, 60, 160, 0] } else { [90, 90, 90, 0] })).collect();
        let other = boiled(&dots, wide, high, pitch);
        assert_eq!((other[0], other[ACROSS - 1], other[ACROSS * DOWN - 1]), (red, gray, gray));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's screen"]
    fn the_screen_on_this_pc() {
        let mut eye = real::Eye::open().expect("the screen");
        let began = Instant::now();
        let mut lit = 0;
        for _ in 0..20 {
            let colors = boiled(eye.look().expect("a look"), WIDE, HIGH, WIDE * 4);
            lit = colors.iter().filter(|color| color.iter().any(|part| *part > 8.0)).count();
        }
        println!("SCREEN one look takes {:.1} ms; {lit} of {} places aren't black", began.elapsed().as_secs_f32() * 50.0, ACROSS * DOWN);
        assert!(lit > 0, "the whole screen read as black");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's screen"]
    fn the_screen_through_the_graphics_card_on_this_pc() {
        let began = Instant::now();
        let mut eye = card::Eye::open().expect("the screen by way of the graphics card");
        let opened = began.elapsed();
        // The first picture comes within a few looks.
        let mut looks = 0;
        let colors = loop {
            looks += 1;
            match eye.look() {
                card::Seen::New(colors) => break colors,
                card::Seen::Same if looks < 16 => std::thread::sleep(EVERY),
                _ => panic!("no picture of the screen came"),
            }
        };
        let first = began.elapsed();
        let lit = colors.iter().filter(|color| color.iter().any(|part| *part > 8.0)).count();
        // Then as the lights would: eight looks a second for two seconds.
        let (mut new, mut spent) = (0, Duration::ZERO);
        for _ in 0..16 {
            std::thread::sleep(EVERY);
            let began = Instant::now();
            match eye.look() {
                card::Seen::New(_) => new += 1,
                card::Seen::Same => {}
                card::Seen::Lost => panic!("the screen was lost"),
            }
            spent += began.elapsed();
        }
        println!("CARD opened in {:.0} ms, first picture after {:.0} ms and {looks} looks; {lit} of {} places aren't black; 16 looks took {:.1} ms in all, {new} of them with a new picture", opened.as_secs_f32() * 1000.0, first.as_secs_f32() * 1000.0, ACROSS * DOWN, spent.as_secs_f32() * 1000.0);
        assert!(lit > 0, "the whole screen read as black");
    }
}
