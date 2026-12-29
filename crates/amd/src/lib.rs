//! AMD's graphics cards, through ADLX: the library AMD's own driver puts
//! in Windows' folder. Read: the temperature and how fast the fans turn.
//! Set: the fans' curve, which the card then follows by itself.
//!
//! Laid out from AMD's published headers (GPUOpen's ADLX, read
//! 2026-12-27). Breakerbox ships none of AMD's files. Built without an
//! AMD card at hand and tried on a pretend one only (see the tests).
//!
//! The card is given a whole curve and not a speed every second: if
//! Breakerbox ever stopped short, the card would still speed its fans up
//! as it gets hot. What the card had before is put back afterwards.

use std::ffi::{CStr, c_char, c_void};

/// Hotter than this the fans go to full speed, whatever was asked for.
pub const TOO_HOT: i32 = 85;

/// Everything ADLX hands out: an object whose first word points at its
/// list of calls. Each is given back when dropped.
struct Held(*mut c_void);

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: every ADLX object but the system itself has "Release" second.
        unsafe { call::<unsafe extern "system" fn(*mut c_void) -> i32>(self.0, 1)(self.0) };
    }
}

/// Call number `place` of an object, as the headers list them.
///
/// # Safety
/// `object` is a live ADLX object, and `F` is that call's own shape.
unsafe fn call<F: Copy>(object: *mut c_void, place: usize) -> F {
    unsafe {
        let calls = *object.cast::<*const *const c_void>();
        std::mem::transmute_copy(&*calls.add(place))
    }
}

/// Fine, already on, and already started.
fn fine(result: i32) -> Result<(), i32> {
    if (0..=2).contains(&result) { Ok(()) } else { Err(result) }
}

type Give = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type GiveOf = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
type GiveAt = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
type Take = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type Count = unsafe extern "system" fn(*mut c_void) -> u32;
type Whole = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
type Part = unsafe extern "system" fn(*mut c_void, *mut f64) -> i32;
type Yes = unsafe extern "system" fn(*mut c_void, *mut u8) -> i32;
type YesOf = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u8) -> i32;
type SetYes = unsafe extern "system" fn(*mut c_void, u8) -> i32;
type SetWhole = unsafe extern "system" fn(*mut c_void, i32) -> i32;
type Words = unsafe extern "system" fn(*mut c_void, *mut *const c_char) -> i32;
type Ranges = unsafe extern "system" fn(*mut c_void, *mut Range, *mut Range) -> i32;
type Ask = unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> i32;
type Check = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i32) -> i32;

/// Runs a call that hands out an object.
fn given(run: impl FnOnce(*mut *mut c_void) -> i32) -> Result<Held, i32> {
    let mut object = std::ptr::null_mut();
    fine(run(&mut object))?;
    if object.is_null() { Err(3) } else { Ok(Held(object)) }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Range {
    least: i32,
    most: i32,
    step: i32,
}

/// What a card's fans do by themselves: speeds (percent) at
/// temperatures, and whether they may stop when it is cool.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FanCurve {
    /// (degrees, percent)
    pub points: Vec<(i32, i32)>,
    pub may_stop: Option<bool>,
}

/// How a card stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub celsius: Option<f32>,
    pub rpm: Option<u32>,
}

pub struct Amd {
    monitor: Held,
    tuning: Held,
    cards: Vec<Card>,
}

struct Card {
    card: Held,
    name: String,
}

// SAFETY: ADLX's objects belong to no thread; `Amd` is used by one at a time.
unsafe impl Send for Amd {}

impl Amd {
    /// From ADLX's own way in, once it is started. Cards that are part of
    /// the processor are left out: their fans aren't theirs.
    ///
    /// # Safety
    /// `system` is what ADLX gave when it was started, and stays.
    unsafe fn over(system: *mut c_void) -> Result<Amd, i32> {
        // SAFETY: the places and shapes are the headers' own.
        unsafe {
            let monitor = given(|out| call::<Give>(system, 9)(system, out))?;
            let tuning = given(|out| call::<Give>(system, 8)(system, out))?;
            let list = given(|out| call::<Give>(system, 1)(system, out))?;
            let mut cards = Vec::new();
            for at in 0..call::<Count>(list.0, 3)(list.0) {
                let card = given(|out| call::<GiveAt>(list.0, 11)(list.0, at, out))?;
                let mut kind = 0i32;
                fine(call::<Whole>(card.0, 5)(card.0, &mut kind))?;
                if kind != 2 {
                    continue;
                }
                let mut words: *const c_char = std::ptr::null();
                let named = fine(call::<Words>(card.0, 7)(card.0, &mut words)).is_ok() && !words.is_null();
                let name = if named { CStr::from_ptr(words).to_string_lossy().trim().to_string() } else { "Graphics card".to_string() };
                cards.push(Card { card, name });
            }
            Ok(Amd { monitor, tuning, cards })
        }
    }

    pub fn names(&self) -> Vec<&str> {
        self.cards.iter().map(|card| card.name.as_str()).collect()
    }

    /// The temperature and the fans' speed right now.
    pub fn now(&self, card: usize) -> Now {
        let Some(card) = self.cards.get(card) else { return Now::default() };
        // SAFETY: as above.
        unsafe {
            let Ok(all) = given(|out| call::<GiveOf>(self.monitor.0, 18)(self.monitor.0, card.card.0, out)) else { return Now::default() };
            let (mut celsius, mut rpm) = (0f64, 0i32);
            Now {
                celsius: fine(call::<Part>(all.0, 7)(all.0, &mut celsius)).is_ok().then_some(celsius as f32).filter(|celsius| (1.0..150.0).contains(celsius)),
                rpm: fine(call::<Whole>(all.0, 11)(all.0, &mut rpm)).is_ok().then_some(rpm.max(0) as u32),
            }
        }
    }

    fn fans(&self, card: usize) -> Result<Held, i32> {
        let card = self.cards.get(card).ok_or(9)?;
        // SAFETY: as above.
        unsafe {
            let mut can = 0u8;
            fine(call::<YesOf>(self.tuning.0, 10)(self.tuning.0, card.card.0, &mut can))?;
            if can == 0 {
                return Err(12);
            }
            let plain = given(|out| call::<GiveOf>(self.tuning.0, 16)(self.tuning.0, card.card.0, out))?;
            let wanted: Vec<u16> = "IADLXManualFanTuning\0".encode_utf16().collect();
            given(|out| call::<Ask>(plain.0, 2)(plain.0, wanted.as_ptr(), out))
        }
    }

    /// The least and most the card lets its fans be set to, in percent.
    pub fn limits(&self, card: usize) -> Result<(u8, u8), i32> {
        let fans = self.fans(card)?;
        let (speed, _) = ranges(&fans)?;
        Ok((speed.least.clamp(0, 100) as u8, speed.most.clamp(0, 100) as u8))
    }

    /// What the card's fans follow now.
    pub fn curve(&self, card: usize) -> Result<FanCurve, i32> {
        let fans = self.fans(card)?;
        // SAFETY: as above.
        unsafe {
            let list = given(|out| call::<Give>(fans.0, 4)(fans.0, out))?;
            let mut points = Vec::new();
            for at in 0..call::<Count>(list.0, 3)(list.0) {
                let point = given(|out| call::<GiveAt>(list.0, 11)(list.0, at, out))?;
                let (mut speed, mut celsius) = (0i32, 0i32);
                fine(call::<Whole>(point.0, 3)(point.0, &mut speed))?;
                fine(call::<Whole>(point.0, 5)(point.0, &mut celsius))?;
                points.push((celsius, speed));
            }
            let (mut can, mut on) = (0u8, 0u8);
            let stops = fine(call::<Yes>(fans.0, 8)(fans.0, &mut can)).is_ok() && can != 0 && fine(call::<Yes>(fans.0, 9)(fans.0, &mut on)).is_ok();
            Ok(FanCurve { points, may_stop: stops.then_some(on != 0) })
        }
    }

    /// Gives the card's fans a curve of as many points as the card has.
    pub fn set_curve(&self, card: usize, curve: &FanCurve) -> Result<(), i32> {
        let fans = self.fans(card)?;
        // SAFETY: as above.
        unsafe {
            let list = given(|out| call::<Give>(fans.0, 5)(fans.0, out))?;
            let count = call::<Count>(list.0, 3)(list.0);
            if count as usize != curve.points.len() {
                return Err(4);
            }
            for (at, (celsius, speed)) in (0..count).zip(&curve.points) {
                let point = given(|out| call::<GiveAt>(list.0, 11)(list.0, at, out))?;
                fine(call::<SetWhole>(point.0, 4)(point.0, *speed))?;
                fine(call::<SetWhole>(point.0, 6)(point.0, *celsius))?;
            }
            let mut wrong = -1i32;
            fine(call::<Check>(fans.0, 6)(fans.0, list.0, &mut wrong))?;
            fine(call::<Take>(fans.0, 7)(fans.0, list.0))?;
            match curve.may_stop {
                Some(may) => fine(call::<SetYes>(fans.0, 10)(fans.0, u8::from(may))),
                None => Ok(()),
            }
        }
    }

    /// A preset's points as this card takes them (see `shaped`).
    pub fn shape(&self, card: usize, points: &[(f32, u8)]) -> Result<FanCurve, i32> {
        let before = self.curve(card)?;
        let (speed, celsius) = ranges(&self.fans(card)?)?;
        shaped(points, before.points.len(), (speed.least, speed.most), (celsius.least, celsius.most), before.may_stop.is_some()).ok_or(4)
    }
}

fn ranges(fans: &Held) -> Result<(Range, Range), i32> {
    let (mut speed, mut celsius) = (Range::default(), Range::default());
    // SAFETY: as above.
    fine(unsafe { call::<Ranges>(fans.0, 3)(fans.0, &mut speed, &mut celsius) })?;
    Ok((speed, celsius))
}

/// The speed a curve has at a temperature.
pub fn speed_at(points: &[(f32, f32)], celsius: f32) -> Option<f32> {
    let (first, last) = (points.first()?, points.last()?);
    if celsius <= first.0 {
        return Some(first.1);
    }
    if celsius >= last.0 {
        return Some(last.1);
    }
    let at = points.windows(2).find(|pair| celsius <= pair[1].0)?;
    let along = (celsius - at[0].0) / (at[1].0 - at[0].0).max(0.001);
    Some(at[0].1 + (at[1].1 - at[0].1) * along)
}

/// `points` (degrees, percent) as `count` points within what the card
/// allows: never slower where it is hotter, and full speed once it is
/// too hot. They may go on stopping only where the curve itself starts
/// under the least speed.
fn shaped(points: &[(f32, u8)], count: usize, speed: (i32, i32), celsius: (i32, i32), stops: bool) -> Option<FanCurve> {
    let mut points: Vec<(f32, f32)> = points.iter().filter(|point| point.0.is_finite()).map(|(at, percent)| (*at, f32::from(*percent))).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if points.len() < 2 || count < 2 || speed.0 >= speed.1 || celsius.1 - celsius.0 < count as i32 {
        return None;
    }
    let top = TOO_HOT.min(celsius.1);
    let low = (points[0].0.round() as i32).clamp(celsius.0, (top - 20).max(celsius.0));
    let mut fastest = speed.0;
    let shaped = (0..count)
        .map(|at| {
            let here = low + (top - low) * at as i32 / (count as i32 - 1);
            let wanted = if at + 1 == count { speed.1 } else { speed_at(&points, here as f32).unwrap_or(100.0).round() as i32 };
            fastest = fastest.max(wanted).clamp(speed.0, speed.1);
            (here, fastest)
        })
        .collect();
    Some(FanCurve { points: shaped, may_stop: stops.then_some(points[0].1 < speed.0 as f32) })
}

/// The library, started once for the whole program, where AMD's driver
/// and a card of its own are there.
pub fn shared() -> Option<std::sync::MutexGuard<'static, Amd>> {
    static AMD: std::sync::OnceLock<Option<std::sync::Mutex<Amd>>> = std::sync::OnceLock::new();
    AMD.get_or_init(|| start().filter(|amd| !amd.cards.is_empty()).map(std::sync::Mutex::new)).as_ref().map(|amd| amd.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

#[cfg(not(windows))]
fn start() -> Option<Amd> {
    None
}

#[cfg(windows)]
fn start() -> Option<Amd> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let name: Vec<u16> = "amdadlx64.dll\0".encode_utf16().collect();
    // SAFETY: only Windows' own folder is searched; the two calls have the
    // shapes AMD's header gives them. The library is never let go of.
    unsafe {
        let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return None;
        }
        let version: unsafe extern "C" fn(*mut u64) -> i32 = std::mem::transmute(GetProcAddress(library, c"ADLXQueryFullVersion".as_ptr().cast())?);
        let begin: unsafe extern "C" fn(u64, *mut *mut c_void) -> i32 = std::mem::transmute(GetProcAddress(library, c"ADLXInitialize".as_ptr().cast())?);
        let (mut number, mut system) = (0u64, std::ptr::null_mut());
        fine(version(&mut number)).ok()?;
        fine(begin(number, &mut system)).ok()?;
        if system.is_null() { None } else { Amd::over(system).ok() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // A pretend ADLX: every object is a list of calls in the headers' own
    // order, so a wrong place or shape shows.
    #[derive(Default)]
    struct Pretend {
        curve: Vec<[i32; 2]>,
        coming: Vec<[i32; 2]>,
        stops: u8,
        released: usize,
    }
    thread_local! {
        static HELD: RefCell<Pretend> = RefCell::default();
    }

    #[repr(C)]
    struct Object {
        calls: *const *const c_void,
        number: usize,
    }

    fn object(calls: Vec<*const c_void>, number: usize) -> *mut c_void {
        Box::into_raw(Box::new(Object { calls: calls.leak().as_ptr(), number })).cast()
    }
    fn number(this: *mut c_void) -> usize {
        unsafe { (*this.cast::<Object>()).number }
    }
    extern "system" fn wrong() -> i32 {
        panic!("a call that isn't wanted")
    }
    extern "system" fn release(_: *mut c_void) -> i32 {
        HELD.with_borrow_mut(|held| held.released += 1);
        0
    }
    /// A list of calls, all wrong but these.
    fn calls(some: &[(usize, *const c_void)]) -> Vec<*const c_void> {
        let mut all = vec![wrong as *const c_void; 24];
        all[1] = release as *const c_void;
        for (place, one) in some {
            all[*place] = *one;
        }
        all
    }
    fn put(out: *mut *mut c_void, object: *mut c_void) -> i32 {
        unsafe { *out = object };
        0
    }
    fn say<T>(out: *mut T, value: T) -> i32 {
        unsafe { *out = value };
        0
    }

    extern "system" fn gpus(_: *mut c_void, out: *mut *mut c_void) -> i32 {
        put(out, object(calls(&[(3, two as *const c_void), (11, gpu_at as *const c_void)]), 0))
    }
    extern "system" fn two(_: *mut c_void) -> u32 {
        2
    }
    extern "system" fn gpu_at(_: *mut c_void, at: u32, out: *mut *mut c_void) -> i32 {
        put(out, object(calls(&[(5, kind as *const c_void), (7, name as *const c_void)]), at as usize))
    }
    extern "system" fn kind(this: *mut c_void, out: *mut i32) -> i32 {
        // The first is part of the processor.
        say(out, 1 + number(this) as i32)
    }
    extern "system" fn name(_: *mut c_void, out: *mut *const c_char) -> i32 {
        say(out, c"AMD Radeon RX 7800 XT".as_ptr())
    }
    extern "system" fn tuning(_: *mut c_void, out: *mut *mut c_void) -> i32 {
        put(out, object(calls(&[(10, can as *const c_void), (16, fans as *const c_void)]), 0))
    }
    extern "system" fn can(_: *mut c_void, card: *mut c_void, out: *mut u8) -> i32 {
        assert_eq!(number(card), 1, "the card itself");
        say(out, 1)
    }
    extern "system" fn fans(_: *mut c_void, _: *mut c_void, out: *mut *mut c_void) -> i32 {
        put(out, object(calls(&[(2, asked as *const c_void)]), 0))
    }
    extern "system" fn asked(_: *mut c_void, what: *const u16, out: *mut *mut c_void) -> i32 {
        let what: String = (0..).map(|at| unsafe { *what.add(at) }).take_while(|letter| *letter != 0).map(|letter| letter as u8 as char).collect();
        assert_eq!(what, "IADLXManualFanTuning");
        let some = [
            (3, fan_ranges as *const c_void),
            (4, states as *const c_void),
            (5, empty as *const c_void),
            (6, valid as *const c_void),
            (7, set_states as *const c_void),
            (8, yes as *const c_void),
            (9, get_stops as *const c_void),
            (10, set_stops as *const c_void),
        ];
        put(out, object(calls(&some), 0))
    }
    extern "system" fn yes(_: *mut c_void, out: *mut u8) -> i32 {
        say(out, 1)
    }
    extern "system" fn get_stops(_: *mut c_void, out: *mut u8) -> i32 {
        say(out, HELD.with_borrow(|held| held.stops))
    }
    extern "system" fn set_stops(_: *mut c_void, on: u8) -> i32 {
        HELD.with_borrow_mut(|held| held.stops = on);
        0
    }
    extern "system" fn fan_ranges(_: *mut c_void, speed: *mut Range, celsius: *mut Range) -> i32 {
        say(speed, Range { least: 15, most: 100, step: 1 });
        say(celsius, Range { least: 25, most: 110, step: 1 })
    }
    fn list(which: usize) -> *mut c_void {
        object(calls(&[(3, five as *const c_void), (11, state_at as *const c_void)]), which)
    }
    extern "system" fn states(_: *mut c_void, out: *mut *mut c_void) -> i32 {
        put(out, list(0))
    }
    extern "system" fn empty(_: *mut c_void, out: *mut *mut c_void) -> i32 {
        HELD.with_borrow_mut(|held| held.coming = vec![[0; 2]; 5]);
        put(out, list(100))
    }
    extern "system" fn five(_: *mut c_void) -> u32 {
        5
    }
    extern "system" fn state_at(this: *mut c_void, at: u32, out: *mut *mut c_void) -> i32 {
        let some = [(3, get_speed as *const c_void), (4, set_speed as *const c_void), (5, get_celsius as *const c_void), (6, set_celsius as *const c_void)];
        put(out, object(calls(&some), number(this) + at as usize))
    }
    extern "system" fn get_speed(this: *mut c_void, out: *mut i32) -> i32 {
        say(out, HELD.with_borrow(|held| held.curve[number(this)][1]))
    }
    extern "system" fn get_celsius(this: *mut c_void, out: *mut i32) -> i32 {
        say(out, HELD.with_borrow(|held| held.curve[number(this)][0]))
    }
    extern "system" fn set_speed(this: *mut c_void, value: i32) -> i32 {
        HELD.with_borrow_mut(|held| held.coming[number(this) - 100][1] = value);
        0
    }
    extern "system" fn set_celsius(this: *mut c_void, value: i32) -> i32 {
        HELD.with_borrow_mut(|held| held.coming[number(this) - 100][0] = value);
        0
    }
    extern "system" fn valid(_: *mut c_void, _: *mut c_void, _: *mut i32) -> i32 {
        0
    }
    extern "system" fn set_states(_: *mut c_void, given: *mut c_void) -> i32 {
        assert_eq!(number(given), 100);
        HELD.with_borrow_mut(|held| held.curve = held.coming.clone());
        0
    }
    extern "system" fn monitor(_: *mut c_void, out: *mut *mut c_void) -> i32 {
        put(out, object(calls(&[(18, metrics as *const c_void)]), 0))
    }
    extern "system" fn metrics(_: *mut c_void, card: *mut c_void, out: *mut *mut c_void) -> i32 {
        assert_eq!(number(card), 1);
        put(out, object(calls(&[(7, celsius as *const c_void), (11, rpm as *const c_void)]), 0))
    }
    extern "system" fn celsius(_: *mut c_void, out: *mut f64) -> i32 {
        say(out, 61.0)
    }
    extern "system" fn rpm(_: *mut c_void, out: *mut i32) -> i32 {
        say(out, 1320)
    }

    #[test]
    fn a_pretend_card_is_read_given_a_curve_and_put_back() {
        let before = vec![[40, 20], [55, 30], [65, 45], [80, 70], [95, 100]];
        HELD.with_borrow_mut(|held| (held.curve, held.stops) = (before.clone(), 1));
        let system = object(calls(&[(1, gpus as *const c_void), (8, tuning as *const c_void), (9, monitor as *const c_void)]), 0);
        // SAFETY: the pretend one above.
        let amd = unsafe { Amd::over(system) }.unwrap();
        assert_eq!(amd.names(), ["AMD Radeon RX 7800 XT"], "the one in the processor is left out");
        assert_eq!((amd.now(0), amd.limits(0)), (Now { celsius: Some(61.0), rpm: Some(1320) }, Ok((15, 100))));
        let was = amd.curve(0).unwrap();
        assert_eq!((was.points[2], was.points.len(), was.may_stop), ((65, 45), 5, Some(true)));
        let new = amd.shape(0, &[(40.0, 30), (80.0, 80)]).unwrap();
        amd.set_curve(0, &new).unwrap();
        HELD.with_borrow(|held| assert_eq!((held.curve.first(), held.curve.last(), held.stops), (Some(&[40, 30]), Some(&[85, 100]), 0)));
        amd.set_curve(0, &was).unwrap();
        HELD.with_borrow(|held| assert_eq!((&held.curve, held.stops), (&before, 1)));
        assert_eq!(amd.set_curve(0, &FanCurve { points: vec![(40, 50)], may_stop: None }), Err(4), "not the number of points the card has");
        assert!(HELD.with_borrow(|held| held.released) > 20, "everything handed out is given back");
    }

    #[test]
    fn a_curve_never_falls_and_is_at_full_speed_when_too_hot() {
        let fit = |points: &[(f32, u8)]| shaped(points, 5, (15, 100), (25, 110), true).unwrap();
        let odd = fit(&[(80.0, 40), (30.0, 60), (60.0, 20)]);
        assert!(odd.points.windows(2).all(|pair| pair[0].0 < pair[1].0 && pair[0].1 <= pair[1].1), "{odd:?}");
        assert_eq!(odd.points.last(), Some(&(85, 100)));
        // One speed throughout is still full speed at the end; and one that starts under the least may stop them.
        let steady = fit(&[(0.0, 50), (100.0, 50)]);
        assert_eq!((&steady.points[..4].iter().map(|point| point.1).collect::<Vec<_>>()[..], steady.may_stop), (&[50, 50, 50, 50][..], Some(false)));
        assert_eq!(fit(&[(40.0, 0), (80.0, 80)]).may_stop, Some(true));
        assert_eq!(shaped(&[(50.0, 50)], 5, (15, 100), (25, 110), true), None);
    }

    /// On a real PC, reads only: whether AMD's library is there and what it says.
    #[test]
    #[ignore]
    fn amd_on_this_pc() {
        match shared() {
            Some(amd) => {
                for (at, name) in amd.names().iter().enumerate() {
                    println!("{name}: {:?} {:?} {:?}", amd.now(at), amd.limits(at), amd.curve(at));
                }
            }
            None => println!("no AMD card of its own, or no driver"),
        }
    }
}
