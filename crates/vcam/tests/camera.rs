//! On the user's PC only (`--ignored`): Breakerbox Camera made inside
//! this test program, with nothing registered with Windows, read the
//! way any program reads a camera.

#![cfg(windows)]

use breakerbox_vcam::shared::{CLASS_ID, HIGH, WIDE, nv12_bytes};
use windows::Win32::Media::MediaFoundation::{IMFActivate, IMFMediaSource, IMFSample, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFCreateSourceReaderFromMediaSource, MFSTARTUP_LITE, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, IClassFactory};
use windows::core::{GUID, Interface};

/// Makes the camera through the door Windows uses, reads a few
/// pictures (the still), then sends one of its own through the block
/// and reads that back.
#[test]
#[ignore]
fn breakerbox_camera_gives_pictures_on_this_pc() {
    const PICTURE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    // SAFETY: plain calls into Windows and into the library's own door,
    // with pointers that live through each call.
    unsafe {
        // A block of its own, clear of a camera really in use.
        std::env::set_var("BREAKERBOX_CAMERA_BLOCK", "BreakerboxCameraTest");
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE).expect("Windows' media part");
        let mut factory = std::ptr::null_mut();
        breakerbox_vcam::DllGetClassObject(&GUID::from_u128(CLASS_ID), &IClassFactory::IID, &mut factory).ok().expect("the class");
        let factory = IClassFactory::from_raw(factory);
        let mut wrong = std::ptr::null_mut();
        assert!(breakerbox_vcam::DllGetClassObject(&GUID::from_u128(1), &IClassFactory::IID, &mut wrong).is_err(), "another class was handed out");
        let activate: IMFActivate = factory.CreateInstance(None).expect("the camera's description");
        let source: IMFMediaSource = activate.ActivateObject().expect("the camera");
        let reader = MFCreateSourceReaderFromMediaSource(&source, None).expect("a reader");
        let read = || {
            let began = std::time::Instant::now();
            let (mut flags, mut sample): (u32, Option<IMFSample>) = (0, None);
            reader.ReadSample(PICTURE, 0, None, Some(&mut flags), None, Some(&mut sample)).expect("a picture");
            let buffer = sample.expect("a picture").ConvertToContiguousBuffer().expect("its bytes");
            let (mut bytes, mut length) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut bytes, None, Some(&mut length)).expect("its bytes");
            let picture = std::slice::from_raw_parts(bytes, length as usize).to_vec();
            buffer.Unlock().expect("its bytes");
            (picture, began.elapsed())
        };
        // Whatever size the user has chosen for it.
        let dots = read().0.len() * 2 / 3;
        assert!(dots == (WIDE * HIGH) as usize || dots == 1280 * 720, "a size it doesn't have: {dots} dots");
        for turn in 1..=3 {
            let (picture, took) = read();
            let lit = picture[..dots.min(picture.len())].iter().filter(|bright| **bright > 100).count();
            println!("CAMERA still {turn}: {} bytes in {took:?}, {lit} light dots", picture.len());
            assert_eq!(picture.len(), dots * 3 / 2);
            assert!(lit > 1000 && lit < dots / 20, "not the still");
        }
        // A picture from the Hub's side: all one light grey, smaller
        // than the camera's own size.
        let feed = breakerbox_vcam::feed::Feed::open().expect("the picture block");
        let asked = feed.asks();
        assert!(asked >= 3, "the camera never said it was asked");
        assert!(feed.write(640, 360, &vec![180u8; nv12_bytes(640, 360)]));
        let (picture, took) = read();
        println!("CAMERA sent: {} bytes in {took:?}, first dot {}, last dot {}", picture.len(), picture[0], picture[dots - 1]);
        assert!(picture[..dots].iter().all(|bright| *bright == 180), "not the picture that was sent");
        assert!(feed.asks() > asked);
        // With nothing new for a second, the still again.
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let (picture, _) = read();
        assert_eq!(picture[0], 28, "the old picture is still shown");
        source.Shutdown().expect("shut");
        println!("CAMERA done");
    }
}

/// Offers Breakerbox Camera through Windows itself, finds it among the
/// PC's cameras and reads a few pictures from it, the way OBS or
/// Discord would. Needs the library registered with Windows first (the
/// switch on the Camera page does that); changes nothing itself.
#[test]
#[ignore]
fn breakerbox_camera_through_windows_on_this_pc() {
    use breakerbox_vcam::shared::CAMERA_NAME;
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MFCreateAttributes, MFEnumDeviceSources,
    };
    use windows::Win32::System::Com::CoTaskMemFree;
    const PICTURE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let offered = match breakerbox_vcam::feed::Offered::start() {
        Ok(offered) => offered,
        Err(why) => panic!("CAMERA couldn't be offered: {why}"),
    };
    println!("CAMERA offered");
    // SAFETY: plain calls into Windows; the list it allocates is freed.
    unsafe {
        let mut wanted: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut wanted, 1).expect("attributes");
        let wanted = wanted.expect("attributes");
        wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).expect("attributes");
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        MFEnumDeviceSources(&wanted, &mut list, &mut count).expect("the cameras");
        let mut ours = None;
        for index in 0..count as usize {
            let Some(activate) = (*list.add(index)).take() else { continue };
            let mut name = windows::core::PWSTR::null();
            let mut length = 0u32;
            if activate.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut name, &mut length).is_ok() && !name.is_null() {
                let text = name.to_string().unwrap_or_default();
                CoTaskMemFree(Some(name.0 as *const _));
                println!("CAMERA listed: {text}");
                if text == CAMERA_NAME {
                    ours = Some(activate);
                }
            }
        }
        CoTaskMemFree(Some(list as *const _));
        let source: IMFMediaSource = ours.expect("Breakerbox Camera isn't among the PC's cameras").ActivateObject().expect("the camera, through Windows");
        let reader = MFCreateSourceReaderFromMediaSource(&source, None).expect("a reader");
        for turn in 1..=3 {
            let began = std::time::Instant::now();
            let (mut flags, mut sample): (u32, Option<IMFSample>) = (0, None);
            reader.ReadSample(PICTURE, 0, None, Some(&mut flags), None, Some(&mut sample)).expect("a picture");
            let length = sample.map(|sample| sample.GetTotalLength().unwrap_or(0));
            println!("CAMERA through Windows {turn}: {length:?} bytes in {:?}, flags {flags}", began.elapsed());
        }
        let _ = source.Shutdown();
    }
    drop(offered);
    println!("CAMERA taken away again");
}
