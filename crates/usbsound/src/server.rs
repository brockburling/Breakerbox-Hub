//! The listening side: answers USB/IP clients on this PC, and moves each
//! device's sound at the pace a real USB device would, one packet a
//! millisecond by this PC's clock. One server holds any number of
//! devices, each in a place of its own ("1-1", "1-2", ...), added and
//! taken away while it runs.

use crate::device::{CHANNELS, Device, PACKET_BYTES, PACKET_FRAMES, SOUND_ENDPOINT, Way};
use crate::wire::{self, Command, Opening, Slot, Submit};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Where a microphone's sound comes from: asked to fill the next
/// stretch (left and right values in turn) at the moment it is handed
/// to the PC.
pub type Source = Box<dyn FnMut(&mut [i16]) + Send>;

/// Where a speaker's sound goes: handed each stretch programs have
/// played (left and right values in turn) the moment it arrives, which
/// is ahead of its turn to be heard: Windows sends a few stretches
/// early, and a real device would play them one after another.
pub type Sink = Box<dyn FnMut(&[i16]) + Send>;

enum Sound {
    Out(Source),
    In(Sink),
}

/// A stream this far behind its clock starts its clock afresh instead
/// of catching up. A full processor can hold the driver's side up for
/// some hundredths of a second: caught up with, that much sound isn't lost.
const TOO_LATE: Duration = Duration::from_millis(80);

/// What the server has seen of one device, for the trial's notes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// A client has the device now.
    pub attached: bool,
    /// The PC has asked for the sound to flow.
    pub streaming: bool,
    /// Requests for sound (or bringing sound) answered so far.
    pub answered: u64,
    /// Milliseconds of sound the PC asks for, or sends, at a time.
    pub packets_at_a_time: u32,
    /// The most requests ever waiting at once.
    pub waiting_most: u32,
    /// The latest an answer ever left, in microseconds.
    pub late_most_us: u64,
    /// The same, split by whose doing it was, in microseconds: this side
    /// woken late, this side held up writing, and the PC's side asking late.
    pub woken_late_us: u64,
    pub write_most_us: u64,
    pub asked_late_us: u64,
    /// Times the stream's clock was started (once per recording, if all is well).
    pub starts: u32,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One device and everything about it.
struct Held {
    bus_name: String,
    device: Mutex<Device>,
    sound: Mutex<Sound>,
    seen: Mutex<Seen>,
    /// The connection of the client that has it, so taking the device
    /// away can close it.
    client: Mutex<Option<TcpStream>>,
}

struct Shared {
    stop: AtomicBool,
    /// Called first on every thread that carries sound.
    live: fn(),
    devices: Mutex<Vec<Arc<Held>>>,
    /// Every open connection by a number of its own, so stopping can close them.
    open: Mutex<Vec<(u64, TcpStream)>>,
    next: AtomicU64,
}

pub struct Server {
    port: u16,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Starts listening on this PC only (127.0.0.1), with no device
    /// yet. `port` 0 lets the system choose one (for tests); clients
    /// look on `wire::PORT`.
    pub fn listen(port: u16) -> io::Result<Server> {
        Server::listen_with(port, || {})
    }

    /// The same, with `live` called first on every thread that carries
    /// sound: where the system is told to run it on time even while the
    /// processor is full. Left out, a busy PC lets these threads wait,
    /// and what plays through a speaker here breaks up.
    pub fn listen_with(port: u16, live: fn()) -> io::Result<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared { stop: AtomicBool::new(false), live, devices: Mutex::new(Vec::new()), open: Mutex::new(Vec::new()), next: AtomicU64::new(0) });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("usb sound: listening".to_string()).spawn(move || {
            while !theirs.stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let shared = theirs.clone();
                        let _ = std::thread::Builder::new().name("usb sound: a client".to_string()).spawn(move || {
                            let _ = client(&shared, stream);
                        });
                    }
                    // A driver asks once for a device and then stays: a tenth of a second is soon enough.
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
        Ok(Server { port, shared, thread: Some(thread) })
    }

    /// A server with one microphone, at "1-1".
    pub fn start(name: &str, port: u16, source: Source) -> io::Result<Server> {
        let server = Server::listen(port)?;
        server.add(Device::new(Way::Records, name), Sound::Out(source));
        Ok(server)
    }

    /// A server with one speaker, at "1-1": what programs play into it
    /// goes to `sink`.
    pub fn start_playing(name: &str, port: u16, sink: Sink) -> io::Result<Server> {
        let server = Server::listen(port)?;
        server.add(Device::new(Way::Plays, name), Sound::In(sink));
        Ok(server)
    }

    /// Adds a microphone and says where it sits ("1-2", say): the name
    /// a client attaches it by. `serial` is what Windows remembers it
    /// by: the same for the same channel every time.
    pub fn add_microphone(&self, name: &str, serial: &str, source: Source) -> String {
        self.add(Device::new(Way::Records, name).with_serial(serial), Sound::Out(source))
    }

    /// Adds a speaker, the same way.
    pub fn add_speaker(&self, name: &str, serial: &str, sink: Sink) -> String {
        self.add(Device::new(Way::Plays, name).with_serial(serial), Sound::In(sink))
    }

    fn add(&self, device: Device, sound: Sound) -> String {
        let mut devices = held(&self.shared.devices);
        // The lowest place nobody sits in.
        let place = (1u32..).find(|place| !devices.iter().any(|held| held.bus_name == format!("1-{place}"))).unwrap_or(1);
        let device = device.placed(place);
        let bus_name = device.bus_name();
        devices.push(Arc::new(Held { bus_name: bus_name.clone(), device: Mutex::new(device), sound: Mutex::new(sound), seen: Mutex::new(Seen::default()), client: Mutex::new(None) }));
        bus_name
    }

    /// Takes a device away: to the PC, it has been unplugged. (A client
    /// that wants it back has to be told to stop asking: see the notes
    /// on usbip-win2.)
    pub fn remove(&self, bus_name: &str) {
        let mut devices = held(&self.shared.devices);
        if let Some(at) = devices.iter().position(|held| held.bus_name == bus_name) {
            let gone = devices.remove(at);
            if let Some(stream) = held(&gone.client).take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// What has been seen of the device at `bus_name`.
    pub fn seen_of(&self, bus_name: &str) -> Option<Seen> {
        let device = held(&self.shared.devices).iter().find(|held| held.bus_name == bus_name).cloned()?;
        let mut seen = *held(&device.seen);
        seen.streaming = held(&device.device).streaming();
        Some(seen)
    }

    /// The same for the device at "1-1".
    pub fn seen(&self) -> Seen {
        self.seen_of("1-1").unwrap_or_default()
    }
}

impl Drop for Server {
    /// Stops listening and closes every connection: to the PC, every
    /// device has been unplugged.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for (_, stream) in held(&self.shared.open).drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Requests for sound that are waiting for their moment.
struct Waiting {
    queue: Mutex<VecDeque<Submit>>,
    changed: Condvar,
    over: AtomicBool,
}

fn client(shared: &Arc<Shared>, stream: TcpStream) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    let number = shared.next.fetch_add(1, Ordering::Relaxed);
    held(&shared.open).push((number, stream.try_clone()?));
    let outcome = serve(shared, stream);
    // Let go of: a second hold on it would keep it open for as long as the server runs.
    held(&shared.open).retain(|(has, _)| *has != number);
    outcome
}

/// What one client came for: the list, or a device, until it has gone.
fn serve(shared: &Arc<Shared>, mut stream: TcpStream) -> io::Result<()> {
    if shared.stop.load(Ordering::Relaxed) {
        return stream.shutdown(Shutdown::Both);
    }
    match wire::read_opening(&mut stream)? {
        Opening::List => {
            let listed: Vec<wire::Listed> = held(&shared.devices).iter().map(|device| held(&device.device).listed()).collect();
            stream.write_all(&wire::list_reply(&listed))
        }
        Opening::Import(name) => {
            let device = held(&shared.devices).iter().find(|held| held.bus_name == name).cloned();
            // One client at a time, like a real device with one plug.
            let free = device.filter(|device| {
                let mut seen = held(&device.seen);
                !std::mem::replace(&mut seen.attached, true)
            });
            let Some(device) = free else {
                return stream.write_all(&wire::import_reply(None));
            };
            *held(&device.client) = Some(stream.try_clone()?);
            let listed = held(&device.device).listed();
            let outcome = stream.write_all(&wire::import_reply(Some(&listed))).and_then(|()| attached(&device, stream, shared.live));
            *held(&device.client) = None;
            held(&device.seen).attached = false;
            // Unplugged: the next client starts from a fresh device.
            let _ = held(&device.device).control([0x00, 9, 0, 0, 0, 0, 0, 0], &[]);
            outcome
        }
    }
}

/// The conversation with a client that has the device, until it ends.
fn attached(device: &Arc<Held>, mut stream: TcpStream, live: fn()) -> io::Result<()> {
    live();
    let out = Arc::new(Mutex::new(stream.try_clone()?));
    let waiting = Arc::new(Waiting { queue: Mutex::new(VecDeque::new()), changed: Condvar::new(), over: AtomicBool::new(false) });
    let pacer = {
        let (device, out, waiting) = (device.clone(), out.clone(), waiting.clone());
        std::thread::Builder::new().name("usb sound: its clock".to_string()).spawn(move || {
            live();
            pace(&device, &out, &waiting);
        })?
    };
    let way = held(&device.device).way();
    let outcome = (|| -> io::Result<()> {
        loop {
            match wire::read_command(&mut stream)? {
                Command::Submit(submit) if submit.endpoint == 0 => {
                    let answer = held(&device.device).control(submit.setup, &submit.sent);
                    let reply = match answer {
                        Ok(data) => wire::submit_reply(submit.seq, 0, submit.sent.len() as u32, &data, &[]),
                        Err(_) => wire::submit_reply(submit.seq, wire::REFUSED, 0, &[], &[]),
                    };
                    held(&out).write_all(&reply)?;
                }
                Command::Submit(mut submit) if submit.endpoint == SOUND_ENDPOINT && submit.incoming == (way == Way::Records) && !submit.slots.is_empty() => {
                    // What programs played goes on at once; the request
                    // itself waits its turn, which keeps the pace.
                    if let Sound::In(sink) = &mut *held(&device.sound) {
                        let samples: Vec<i16> = submit.sent.as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
                        sink(&samples[..samples.len() - samples.len() % CHANNELS]);
                    }
                    submit.sent = Vec::new();
                    let mut queue = held(&waiting.queue);
                    queue.push_back(submit);
                    let now = queue.len() as u32;
                    drop(queue);
                    waiting.changed.notify_one();
                    let mut seen = held(&device.seen);
                    seen.waiting_most = seen.waiting_most.max(now);
                }
                Command::Submit(submit) => held(&out).write_all(&wire::submit_reply(submit.seq, wire::REFUSED, 0, &[], &[]))?,
                Command::Unlink { seq, which } => {
                    // Forgotten only if it hasn't been answered: the
                    // clock takes a request off the queue at the moment
                    // it answers it.
                    let mut queue = held(&waiting.queue);
                    let before = queue.len();
                    queue.retain(|submit| submit.seq != which);
                    let status = if queue.len() < before { wire::UNLINKED } else { 0 };
                    // Written while the queue is held, so the clock can't answer the same request in between.
                    held(&out).write_all(&wire::unlink_reply(seq, status))?;
                }
            }
        }
    })();
    {
        // Said with the queue held, so the clock can't miss it on its way to sleep.
        let _queue = held(&waiting.queue);
        waiting.over.store(true, Ordering::Relaxed);
        waiting.changed.notify_all();
    }
    let _ = pacer.join();
    let _ = stream.shutdown(Shutdown::Both);
    outcome
}

/// Answers the waiting requests, each when the milliseconds it covers
/// have passed. A microphone's are filled from the source at that
/// moment; a speaker's sound was passed on when it arrived.
fn pace(device: &Held, out: &Mutex<TcpStream>, waiting: &Waiting) {
    // When the packet after the last one answered begins.
    let mut next: Option<Instant> = None;
    let mut samples: Vec<i16> = Vec::new();
    let mut bytes: Vec<u8> = Vec::new();
    loop {
        let (seq, packets) = {
            let mut queue = held(&waiting.queue);
            loop {
                if waiting.over.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(first) = queue.front() {
                    break (first.seq, first.slots.len() as u32);
                }
                queue = waiting.changed.wait_timeout(queue, Duration::from_secs(1)).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
            }
        };
        let now = Instant::now();
        let (begins, fresh) = match next {
            Some(at) if now < at + TOO_LATE => (at, false),
            _ => (now, true),
        };
        let ends = begins + Duration::from_millis(1) * packets;
        let (mut woken, mut asked) = (Duration::ZERO, Duration::ZERO);
        match ends.checked_duration_since(Instant::now()) {
            Some(wait) => {
                std::thread::sleep(wait);
                woken = ends.elapsed();
            }
            None => asked = ends.elapsed(),
        }
        let mut queue = held(&waiting.queue);
        // Unlinked while this waited: its time isn't counted.
        if queue.front().map(|first| first.seq) != Some(seq) {
            continue;
        }
        let Some(submit) = queue.pop_front() else { continue };
        // Each packet holds a whole number of frames, never more than a millisecond's worth.
        let mut slots: Vec<Slot> = submit.slots.clone();
        let mut frames = 0usize;
        for slot in &mut slots {
            let fits = (slot.length as usize).min(PACKET_BYTES) / (CHANNELS * 2);
            // Sound that was brought is all taken; sound asked for is cut to what fits.
            slot.actual = if submit.incoming { (fits * CHANNELS * 2) as u32 } else { slot.length };
            slot.status = 0;
            frames += fits;
        }
        bytes.clear();
        if submit.incoming {
            samples.clear();
            samples.resize(frames * CHANNELS, 0);
            if let Sound::Out(source) = &mut *held(&device.sound) {
                source(&mut samples);
            }
            bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
        }
        let late = Instant::now().saturating_duration_since(ends);
        let writing = Instant::now();
        let sent = held(out).write_all(&wire::submit_reply(submit.seq, 0, submit.length, &bytes, &slots));
        let writing = writing.elapsed();
        drop(queue);
        if sent.is_err() {
            return;
        }
        next = Some(ends);
        let mut seen = held(&device.seen);
        seen.answered += 1;
        seen.packets_at_a_time = packets;
        seen.late_most_us = seen.late_most_us.max(late.as_micros() as u64);
        seen.woken_late_us = seen.woken_late_us.max(woken.as_micros() as u64);
        seen.write_most_us = seen.write_most_us.max(writing.as_micros() as u64);
        seen.asked_late_us = seen.asked_late_us.max(asked.as_micros() as u64);
        seen.starts += u32::from(fresh);
        debug_assert!(frames <= packets as usize * PACKET_FRAMES);
    }
}
