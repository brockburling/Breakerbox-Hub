//! On the user's PC only (`--ignored`): Breakerbox Camera as Windows 10
//! has it, made inside this test program and joined to Windows' own
//! picture grabber, with no window and nothing registered.

#![cfg(windows)]
#![allow(non_snake_case)]

use breakerbox_vcam::shared::nv12_bytes;
use breakerbox_vcam::show::SHOW_ID;
use std::time::Duration;
use windows::Win32::Media::DirectShow::{IAMStreamConfig, IBaseFilter, ICreateDevEnum, IGraphBuilder, IMediaControl, IPin, PIN_DIRECTION, PIN_INFO};
use windows::Win32::Media::MediaFoundation::{AM_MEDIA_TYPE, CLSID_FilterGraph, CLSID_SystemDeviceEnum, CLSID_VideoInputDeviceCategory, VIDEOINFOHEADER};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IClassFactory};
use windows::core::{GUID, HRESULT, IUnknown, Interface, interface, w};

/// Windows' picture grabber, which its headers no longer name.
#[interface("6B652FFF-11FE-4fce-92AD-0266B5D7C78F")]
unsafe trait ISampleGrabber: IUnknown {
    fn SetOneShot(&self, one: i32) -> HRESULT;
    fn SetMediaType(&self, kind: *const AM_MEDIA_TYPE) -> HRESULT;
    fn GetConnectedMediaType(&self, kind: *mut AM_MEDIA_TYPE) -> HRESULT;
    fn SetBufferSamples(&self, keep: i32) -> HRESULT;
    fn GetCurrentBuffer(&self, size: *mut i32, into: *mut i32) -> HRESULT;
    fn GetCurrentSample(&self, sample: *mut *mut core::ffi::c_void) -> HRESULT;
    fn SetCallback(&self, back: *mut core::ffi::c_void, which: i32) -> HRESULT;
}
const GRABBER: GUID = GUID::from_u128(0xC1F400A0_3F08_11D3_9F0B_006008039E37);
const NOWHERE: GUID = GUID::from_u128(0xC1F400A4_3F08_11D3_9F0B_006008039E37);

fn camera() -> IBaseFilter {
    // SAFETY: the library's own door, with pointers that live through it.
    unsafe {
        let mut factory = std::ptr::null_mut();
        breakerbox_vcam::DllGetClassObject(&GUID::from_u128(SHOW_ID), &IClassFactory::IID, &mut factory).ok().expect("the class");
        IClassFactory::from_raw(factory).CreateInstance(None).expect("the camera")
    }
}

fn pin(filter: &IBaseFilter, way: i32) -> IPin {
    // SAFETY: plain calls, one pin at a time.
    unsafe {
        let pins = filter.EnumPins().expect("pins");
        loop {
            let mut one = [None];
            pins.Next(&mut one, None).ok().expect("a pin");
            let pin = one[0].take().expect("a pin that way");
            if pin.QueryDirection().expect("a way") == PIN_DIRECTION(way) {
                return pin;
            }
        }
    }
}

#[test]
#[ignore = "on the user's PC"]
fn windows_10s_camera_gives_pictures_on_this_pc() {
    // A block of its own, clear of a camera really in use.
    // SAFETY: nothing else in this program reads it meanwhile.
    unsafe { std::env::set_var("BREAKERBOX_CAMERA_BLOCK", "BreakerboxShowTest") };
    // SAFETY: plain calls into Windows, with pointers that live through
    // each.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let camera = camera();
        let out = pin(&camera, 1);
        let mut info = PIN_INFO::default();
        out.QueryPinInfo(&mut info).expect("what the pin is");
        assert_eq!(info.pFilter.as_ref().map(|filter| filter.as_raw()), Some(camera.as_raw()), "the pin doesn't know its camera");
        std::mem::ManuallyDrop::drop(&mut info.pFilter);
        let config: IAMStreamConfig = out.cast().expect("its settings");
        let (mut count, mut size) = (0, 0);
        config.GetNumberOfCapabilities(&mut count, &mut size).expect("how many shapes");
        assert!(count >= 6 && size == 128, "{count} shapes of {size} bytes");
        for index in 0..count {
            let (mut kind, mut caps) = (std::ptr::null_mut(), vec![0u8; size as usize]);
            config.GetStreamCaps(index, &mut kind, caps.as_mut_ptr()).expect("a shape");
            let told = (*kind).pbFormat.cast::<VIDEOINFOHEADER>().read_unaligned();
            println!("SHAPE {index}: {:08x} {}x{} {} a second", (*kind).subtype.data1, told.bmiHeader.biWidth, told.bmiHeader.biHeight, 10_000_000 / told.AvgTimePerFrame);
            // Each is taken, joined, and gives the still.
            config.SetFormat(kind).expect("the shape is taken");
            let graph: IGraphBuilder = CoCreateInstance(&CLSID_FilterGraph, None, CLSCTX_INPROC_SERVER).expect("a graph");
            let grab: IBaseFilter = CoCreateInstance(&GRABBER, None, CLSCTX_INPROC_SERVER).expect("the grabber");
            let end: IBaseFilter = CoCreateInstance(&NOWHERE, None, CLSCTX_INPROC_SERVER).expect("the end");
            graph.AddFilter(&camera, w!("camera")).expect("camera in");
            graph.AddFilter(&grab, w!("grab")).expect("grabber in");
            graph.AddFilter(&end, w!("end")).expect("end in");
            let grabber: ISampleGrabber = grab.cast().expect("grabber");
            grabber.SetMediaType(kind).ok().expect("the kind");
            grabber.SetBufferSamples(1).ok().expect("keeping");
            graph.ConnectDirect(&out, &pin(&grab, 0), None).expect("joined");
            graph.ConnectDirect(&pin(&grab, 1), &pin(&end, 0), None).expect("joined to the end");
            let control: IMediaControl = graph.cast().expect("control");
            control.Run().expect("running");
            let wanted = told.bmiHeader.biSizeImage as i32;
            let read = || {
                let mut size = 0;
                grabber.GetCurrentBuffer(&mut size, std::ptr::null_mut()).ok().expect("a picture");
                let mut picture = vec![0u8; size as usize];
                grabber.GetCurrentBuffer(&mut size, picture.as_mut_ptr().cast()).ok().expect("a picture");
                picture
            };
            std::thread::sleep(Duration::from_millis(400));
            let still = read();
            assert_eq!(still.len(), wanted as usize);
            assert_eq!(still[0], 28, "not the still");
            // Then what Breakerbox Hub sends, for as long as it sends.
            let feed = breakerbox_vcam::feed::Feed::open().expect("the block");
            let before = feed.asks();
            for _ in 0..10 {
                assert!(feed.write(640, 360, &vec![180u8; nv12_bytes(640, 360)]));
                std::thread::sleep(Duration::from_millis(33));
            }
            assert!(read().iter().all(|byte| *byte == 180), "not the picture that was sent");
            assert!(feed.asks() >= before + 5, "asked {} times", feed.asks() - before);
            control.Stop().expect("stopped");
            graph.RemoveFilter(&camera).expect("out again");
        }
        config.SetFormat(std::ptr::null()).expect("any shape again");
        println!("SHOW done");
    }
}

/// Puts the camera in a list of cameras of this test's own (a key of the
/// user's, taken away again) and finds it there as a program would.
#[test]
#[ignore = "on the user's PC"]
fn windows_10s_list_of_cameras_has_it_on_this_pc() {
    use windows::Win32::System::Com::{IEnumMoniker, IMoniker, StructuredStorage::IPropertyBag};
    use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_OPTION_NON_VOLATILE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOverridePredefKey};
    use windows::Win32::System::Variant::VARIANT;
    let place = w!("Software\\BreakerboxShowTest");
    // SAFETY: a key of this test's own; the change of where classes are
    // looked up is this program's alone, and put back.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let lister: ICreateDevEnum = CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER).expect("the lister");
        let mut before = None;
        let _ = lister.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut before, 0);
        // Loads what is needed before the classes are moved.
        let _keep: windows::Win32::Media::DirectShow::IFilterMapper2 = CoCreateInstance(&windows::Win32::Media::MediaFoundation::CLSID_FilterMapper2, None, CLSCTX_INPROC_SERVER).expect("the mapper");
        let mut key = HKEY::default();
        RegCreateKeyExW(HKEY_CURRENT_USER, place, None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut key, None).ok().expect("a key");
        RegOverridePredefKey(HKEY_CLASSES_ROOT, Some(key)).ok().expect("moved");
        let listed = breakerbox_vcam::show::list();
        let mut names = Vec::new();
        let mut found: Option<IEnumMoniker> = None;
        let _ = lister.CreateClassEnumerator(&CLSID_VideoInputDeviceCategory, &mut found, 0);
        if let Some(found) = found {
            loop {
                let mut one: [Option<IMoniker>; 1] = [None];
                if found.Next(&mut one, None).is_err() || one[0].is_none() {
                    break;
                }
                let moniker = one[0].take().unwrap();
                let bag: IPropertyBag = moniker.BindToStorage(None, None).expect("its details");
                let mut name = VARIANT::default();
                if bag.Read(w!("FriendlyName"), &mut name, None).is_ok() {
                    names.push(name.to_string());
                }
            }
        }
        let taken = breakerbox_vcam::show::unlist();
        let _ = RegOverridePredefKey(HKEY_CLASSES_ROOT, None);
        let _ = RegCloseKey(key);
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, place);
        println!("LISTED {listed:?} {names:?} TAKEN {taken:?}");
        assert!(listed.is_ok() && taken.is_ok());
        assert!(names.iter().any(|name| name == "Breakerbox Camera"));
    }
}

