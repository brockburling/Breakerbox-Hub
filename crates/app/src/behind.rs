//! Lights sent from a thread of their own, so a slow device never holds
//! up the engine: the engine says what is wanted and hears how things
//! stood the last time the device was spoken to.

use crate::engine::{Card, Keys, Memory, Strips};
use breakerbox_core::{CardLights, MemoryLights, StripLights};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

type Wanted = (Option<[u8; 3]>, Option<String>);

/// `T` is how the device says it stands: the strips' and keyboard's
/// word, the graphics card's, or the memory's.
pub struct Behind<T: Clone + Send + 'static> {
    wanted: Option<Sender<Wanted>>,
    standing: Arc<Mutex<T>>,
    thread: Option<JoinHandle<()>>,
}

impl<T: Clone + Send + 'static> Behind<T> {
    /// `work` is one round with the device itself. It runs on a thread
    /// of its own, always with the newest thing wanted: what was asked
    /// for meanwhile and never sent is skipped. `first` is what is said
    /// until the device has been spoken to once.
    pub fn new(first: T, mut work: impl FnMut(Option<[u8; 3]>, Option<&str>) -> T + Send + 'static) -> Behind<T> {
        let (wanted, asked) = mpsc::channel::<Wanted>();
        let standing = Arc::new(Mutex::new(first));
        let told = standing.clone();
        let thread = std::thread::spawn(move || {
            while let Ok(mut newest) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    newest = newer;
                }
                let now = work(newest.0, newest.1.as_deref());
                *told.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = now;
            }
            // `work` is dropped here, and with it the device is handed
            // back, before the thread ends.
        });
        Behind { wanted: Some(wanted), standing, thread: Some(thread) }
    }

    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> T {
        if let Some(sender) = &self.wanted {
            let _ = sender.send((wanted, held.map(str::to_string)));
        }
        self.standing.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }
}

impl Strips for Behind<StripLights> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        Behind::round(self, wanted, held)
    }
}

impl Keys for Behind<StripLights> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        Behind::round(self, wanted, held)
    }
}

impl Card for Behind<CardLights> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> CardLights {
        Behind::round(self, wanted, held)
    }
}

impl Memory for Behind<MemoryLights> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> MemoryLights {
        Behind::round(self, wanted, held)
    }
}

impl<T: Clone + Send + 'static> Drop for Behind<T> {
    /// Waits for the thread, so the device has been handed back by the
    /// time Breakerbox closes.
    fn drop(&mut self) {
        self.wanted = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::MemoryState;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn a_slow_device_doesnt_hold_up_whoever_asks_and_gets_the_newest_color() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let seen = sent.clone();
        let mut behind = Behind::new(StripLights { state: MemoryState::Off }, move |wanted, _| {
            std::thread::sleep(Duration::from_millis(60));
            seen.lock().unwrap().push(wanted);
            StripLights { state: if wanted.is_some() { MemoryState::InCharge } else { MemoryState::Off } }
        });
        let start = Instant::now();
        for step in 0..10u8 {
            behind.round(Some([step, 0, 0]), None);
        }
        assert!(start.elapsed() < Duration::from_millis(40), "asking waited for the device: {:?}", start.elapsed());
        std::thread::sleep(Duration::from_millis(300));
        let sent = sent.lock().unwrap().clone();
        assert!(sent.len() < 10, "every color was sent, stale ones too: {sent:?}");
        assert_eq!(sent.last(), Some(&Some([9, 0, 0])), "the newest color wasn't the last sent");
        assert_eq!(behind.round(Some([9, 0, 0]), None).state, MemoryState::InCharge, "how things stand wasn't passed on");
    }

    #[test]
    fn closing_waits_until_the_device_has_been_let_go() {
        struct Device(Arc<AtomicBool>);
        impl Drop for Device {
            fn drop(&mut self) {
                std::thread::sleep(Duration::from_millis(50));
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let let_go = Arc::new(AtomicBool::new(false));
        let device = Device(let_go.clone());
        let mut behind = Behind::new(StripLights { state: MemoryState::Off }, move |_, _| {
            let _ = &device;
            StripLights { state: MemoryState::InCharge }
        });
        behind.round(Some([1, 1, 1]), None);
        drop(behind);
        assert!(let_go.load(Ordering::SeqCst), "Breakerbox would have closed with the device still held");
    }
}
