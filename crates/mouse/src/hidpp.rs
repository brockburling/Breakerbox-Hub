//! HID++ 2.0 requests and answers, over whatever carries the reports.

/// What carries HID++ reports: twenty bytes each way, leading byte 0x11.
pub trait Channel {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String>;
    /// The next report from the device, or `None` when none comes in
    /// time.
    fn receive(&mut self) -> Result<Option<Vec<u8>>, String>;
    /// Lets go of every report that has come in so far. Each program and
    /// each part of one is given every report the device sends, so what
    /// waits here before a question is asked is never its answer.
    fn clear(&mut self) {}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The device answered with one of HID++'s own error numbers.
    Refused(u8),
    /// A receiver's way of saying the mouse behind it isn't there
    /// (switched off, asleep, or out of reach).
    NotThere(u8),
    NoAnswer,
    Channel(String),
}

/// Breakerbox's mark on its requests, so its answers can be told from
/// those meant for another program.
/// Each device opened has a mark of its own (1 to 15), in each running
/// copy: two with the same one take each other's answers for their own
/// (the page's questions and the lights', on one mouse).
fn mark() -> u8 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    if cfg!(test) { 0x0B } else { ((std::process::id() / 4).wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)) % 15) as u8 + 1 }
}
/// How long reports that aren't the answer are let pass before giving
/// up: a mouse in use sends plenty of its own. And the most of them, for
/// a device that never stops.
const PATIENCE: std::time::Duration = std::time::Duration::from_millis(600);
const MOST: usize = 4000;

/// One question at a time, whoever in Breakerbox asks: a small device
/// has room for one, and can drop a second that comes before its answer.
static ASKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    /// The last question on this thread that had no answer: what was asked, and what came instead.
    static MISSED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// For the log: the last question this thread got no answer to.
pub fn missed() -> String {
    MISSED.with(|missed| missed.borrow().clone())
}

/// One device: `index` is 0xFF for a device plugged in itself, or 1 to 6
/// for one behind a receiver.
pub struct Device<C: Channel> {
    channel: C,
    index: u8,
    mark: u8,
}

/// The numbers of the features Breakerbox uses.
pub mod feature {
    pub const FEATURE_SET: u16 = 0x0001;
    pub const FIRMWARE: u16 = 0x0003;
    pub const NAME: u16 = 0x0005;
    pub const BATTERY_LEVEL: u16 = 0x1000;
    pub const BATTERY_VOLTAGE: u16 = 0x1001;
    pub const BATTERY_UNIFIED: u16 = 0x1004;
    pub const DPI: u16 = 0x2201;
    pub const DPI_EXTENDED: u16 = 0x2202;
    pub const REPORT_RATE: u16 = 0x8060;
    pub const REPORT_RATE_EXTENDED: u16 = 0x8061;
    pub const COLOR_LIGHTS: u16 = 0x8070;
    pub const PROFILES: u16 = 0x8100;
    pub const BUTTON_SPY: u16 = 0x8110;
}

impl<C: Channel> Device<C> {
    pub fn new(channel: C, index: u8) -> Device<C> {
        Device { channel, index, mark: mark() }
    }

    /// The channel, back again.
    pub fn into_channel(self) -> C {
        self.channel
    }

    /// Asks function `function` of the feature at `place`, and gives the
    /// sixteen bytes of its answer.
    pub fn ask(&mut self, place: u8, function: u8, bytes: &[u8]) -> Result<[u8; 16], Error> {
        let mut report = [0u8; 20];
        report[..4].copy_from_slice(&[0x11, self.index, place, (function << 4) | self.mark]);
        let fits = bytes.len().min(16);
        report[4..4 + fits].copy_from_slice(&bytes[..fits]);
        let _alone = ASKING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.channel.clear();
        self.channel.send(&report).map_err(Error::Channel)?;
        let began = std::time::Instant::now();
        let (mut others, mut first) = (0usize, Vec::<String>::new());
        while others < MOST && began.elapsed() < PATIENCE {
            let Some(answer) = self.channel.receive().map_err(Error::Channel)? else { break };
            others += 1;
            if first.len() < 5 {
                first.push(answer.iter().take(6).map(|byte| format!("{byte:02x}")).collect());
            }
            if answer.len() < 7 || answer[1] != self.index {
                continue;
            }
            // A receiver's own refusal, in the older HID++ 1.0 shape.
            if answer[2] == 0x8F && answer[3] == place && answer[4] == report[3] {
                return Err(Error::NotThere(answer[5]));
            }
            if answer[2] == 0xFF && answer[3] == place && answer[4] == report[3] {
                return Err(Error::Refused(answer[5]));
            }
            if answer[2] == place && answer[3] == report[3] {
                let mut out = [0u8; 16];
                let have = answer.len().min(20) - 4;
                out[..have].copy_from_slice(&answer[4..4 + have]);
                return Ok(out);
            }
        }
        let said = format!("asked {:02x} {:02x} {:02x}, {others} other reports in {} ms: {}", report[1], report[2], report[3], began.elapsed().as_millis(), first.join(" "));
        MISSED.with(|missed| *missed.borrow_mut() = said);
        Err(Error::NoAnswer)
    }

    /// Where the device keeps a feature, or `None` when it hasn't got it.
    pub fn place_of(&mut self, feature: u16) -> Result<Option<u8>, Error> {
        let answer = self.ask(0, 0, &feature.to_be_bytes())?;
        Ok((answer[0] != 0).then_some(answer[0]))
    }

    /// Whose settings the mouse follows: the ones stored in it, or the
    /// PC's. `None` when it stores none. A read.
    pub fn settings_from(&mut self) -> Result<Option<SettingsFrom>, Error> {
        let Some(place) = self.place_of(feature::PROFILES)? else { return Ok(None) };
        Ok(match self.ask(place, 2, &[])?[0] {
            1 => Some(SettingsFrom::Mouse),
            2 => Some(SettingsFrom::Pc),
            _ => None,
        })
    }

    /// Tells the mouse whose settings to follow: the profile stored in
    /// it, or the PC's (it then runs on plain settings until a program
    /// tells it otherwise). Changes nothing stored. `false` when the
    /// mouse stores no profiles.
    pub fn set_settings_from(&mut self, from: SettingsFrom) -> Result<bool, Error> {
        let Some(place) = self.place_of(feature::PROFILES)? else { return Ok(false) };
        self.ask(place, 1, &[if from == SettingsFrom::Mouse { 1 } else { 2 }])?;
        Ok(true)
    }

    /// The device's own firmware version, such as "25.01.0018": the
    /// main one, where it lists several. A read.
    pub fn firmware(&mut self) -> Result<Option<String>, Error> {
        let Some(place) = self.place_of(feature::FIRMWARE)? else { return Ok(None) };
        let count = self.ask(place, 0, &[])?[0];
        for which in 0..count.min(8) {
            let said = self.ask(place, 1, &[which])?;
            // Kind 0 is the program it runs; the others are its loader and its parts.
            // Then three letters, the version, and the build, each as it is written.
            if said[0] & 0x0F == 0 {
                return Ok(Some(format!("{:02X}.{:02X}.{:02X}{:02X}", said[4], said[5], said[6], said[7])));
            }
        }
        Ok(None)
    }

    /// Has the mouse report every button it feels to the PC, besides
    /// what the button does by itself, or stop doing so. Nothing is
    /// stored. Gives the feature's place (its reports carry it), or
    /// `None` when the mouse hasn't got it.
    pub fn report_buttons(&mut self, on: bool) -> Result<Option<u8>, Error> {
        let Some(place) = self.place_of(feature::BUTTON_SPY)? else { return Ok(None) };
        self.ask(place, if on { 1 } else { 2 }, &[])?;
        Ok(Some(place))
    }

    /// Which button each button acts as (numbered from 1; 0 is none), or
    /// `None` when the mouse can't say. A read.
    pub fn acts_as(&mut self) -> Result<Option<[u8; 16]>, Error> {
        let Some(place) = self.place_of(feature::BUTTON_SPY)? else { return Ok(None) };
        self.ask(place, 3, &[]).map(Some)
    }

    /// Sets which button each button acts as. Nothing is stored: a mouse
    /// that is switched off and on is as it was. `false` when it can't.
    pub fn set_acts_as(&mut self, map: &[u8; 16]) -> Result<bool, Error> {
        let Some(place) = self.place_of(feature::BUTTON_SPY)? else { return Ok(false) };
        self.ask(place, 4, map)?;
        Ok(true)
    }

    /// Sets the pointer speed, in DPI. Not kept in the mouse. `false`
    /// when the mouse hasn't the feature.
    pub fn set_dpi(&mut self, dpi: u16) -> Result<bool, Error> {
        let Some(place) = self.place_of(feature::DPI)? else { return Ok(false) };
        let [high, low] = dpi.to_be_bytes();
        self.ask(place, 3, &[0, high, low])?;
        Ok(true)
    }

    /// Sets how often the mouse reports, as milliseconds between
    /// reports (1 is 1000 times a second). Not kept in the mouse.
    pub fn set_report_rate(&mut self, milliseconds: u8) -> Result<bool, Error> {
        let Some(place) = self.place_of(feature::REPORT_RATE)? else { return Ok(false) };
        self.ask(place, 2, &[milliseconds])?;
        Ok(true)
    }

    /// How many lit zones the device has, or `None` when it has no
    /// lights of this kind. A read.
    pub fn light_zones(&mut self) -> Result<Option<u8>, Error> {
        let Some(place) = self.place_of(feature::COLOR_LIGHTS)? else { return Ok(None) };
        Ok(Some(self.ask(place, 0, &[])?[0]))
    }

    /// Sets one zone to one color, for now only: nothing is kept in the
    /// device, which shows its own lighting again once it is next
    /// powered. `false` when it has no lights of this kind.
    pub fn light(&mut self, zone: u8, color: [u8; 3]) -> Result<bool, Error> {
        let Some(place) = self.place_of(feature::COLOR_LIGHTS)? else { return Ok(false) };
        const ONE_COLOR: u8 = 1;
        self.ask(place, 3, &[zone, ONE_COLOR, color[0], color[1], color[2]])?;
        Ok(true)
    }

    /// The version of HID++ it speaks, as (major, minor).
    pub fn protocol(&mut self) -> Result<(u8, u8), Error> {
        let answer = self.ask(0, 1, &[0, 0, 0x5A])?;
        Ok((answer[0], answer[1]))
    }

    /// Every feature the device has, in the order it keeps them.
    pub fn features(&mut self) -> Result<Vec<u16>, Error> {
        let Some(set) = self.place_of(feature::FEATURE_SET)? else { return Ok(Vec::new()) };
        let count = self.ask(set, 0, &[])?[0];
        (0..=count).map(|place| self.ask(set, 1, &[place]).map(|answer| u16::from_be_bytes([answer[0], answer[1]]))).collect()
    }

    /// The name the device gives itself.
    pub fn name(&mut self) -> Result<Option<String>, Error> {
        let Some(place) = self.place_of(feature::NAME)? else { return Ok(None) };
        let length = self.ask(place, 0, &[])?[0] as usize;
        let mut name = Vec::new();
        while name.len() < length {
            let part = self.ask(place, 1, &[name.len() as u8])?;
            name.extend(part.iter().take(length - name.len()));
        }
        Ok(Some(String::from_utf8_lossy(&name).trim_end_matches('\0').to_string()))
    }

    /// How full the battery is, in percent, and whether it is charging.
    pub fn battery(&mut self) -> Result<Option<Battery>, Error> {
        if let Some(place) = self.place_of(feature::BATTERY_UNIFIED)? {
            let answer = self.ask(place, 1, &[])?;
            return Ok(Some(Battery { percent: charge(answer[0], answer[1]), charging: matches!(answer[2], 1..=3), millivolts: None }));
        }
        if let Some(place) = self.place_of(feature::BATTERY_VOLTAGE)? {
            let answer = self.ask(place, 0, &[])?;
            return Ok(Some(Battery { percent: None, charging: answer[2] & 0x80 != 0, millivolts: Some(u16::from_be_bytes([answer[0], answer[1]])) }));
        }
        if let Some(place) = self.place_of(feature::BATTERY_LEVEL)? {
            let answer = self.ask(place, 0, &[])?;
            return Ok(Some(Battery { percent: Some(answer[0]).filter(|percent| *percent > 0), charging: matches!(answer[2], 1..=4), millivolts: None }));
        }
        Ok(None)
    }

    /// The pointer speed now, in DPI, from the plain DPI feature.
    pub fn dpi(&mut self) -> Result<Option<u16>, Error> {
        let Some(place) = self.place_of(feature::DPI)? else { return Ok(None) };
        let answer = self.ask(place, 2, &[0])?;
        Ok(Some(u16::from_be_bytes([answer[1], answer[2]])))
    }

    /// The pointer speeds the sensor can do, from the plain DPI feature.
    pub fn dpi_choices(&mut self) -> Result<Option<DpiChoices>, Error> {
        let Some(place) = self.place_of(feature::DPI)? else { return Ok(None) };
        let answer = self.ask(place, 1, &[0])?;
        Ok(Some(dpi_choices(&answer[1..])))
    }

    /// How often it reports, in milliseconds between reports, and the
    /// choices it has, from the plain report-rate feature.
    pub fn report_rate(&mut self) -> Result<Option<(u8, Vec<u8>)>, Error> {
        let Some(place) = self.place_of(feature::REPORT_RATE)? else { return Ok(None) };
        let choices = self.ask(place, 0, &[])?[0];
        let now = self.ask(place, 1, &[])?[0];
        Ok(Some((now, (0..8).filter(|bit| choices & (1 << bit) != 0).map(|bit| bit + 1).collect())))
    }
}

/// What a mouse says of its own memory: how many profiles it holds,
/// how many buttons each covers, and how its memory is cut up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Memory {
    /// The kinds of memory, profile and macro: the mouse's own numbers
    /// for how each is laid out.
    pub kinds: [u8; 3],
    pub profiles: u8,
    pub buttons: u8,
    pub sectors: u8,
    /// How many bytes one sector holds; its last two are a check sum.
    pub sector_size: u16,
}

impl<C: Channel> Device<C> {
    /// What the mouse says of its memory. A read. `None` when it has none.
    pub fn memory(&mut self) -> Result<Option<Memory>, Error> {
        let Some(place) = self.place_of(feature::PROFILES)? else { return Ok(None) };
        let said = self.ask(place, 0, &[])?;
        Ok(Some(Memory { kinds: [said[0], said[1], said[2]], profiles: said[3], buttons: said[5], sectors: said[6], sector_size: u16::from_be_bytes([said[7], said[8]]) }))
    }

    /// One sector of the mouse's memory, whole. A read: nothing in the
    /// mouse changes. Sixteen bytes come at a time, and the last lot is
    /// asked for so that it ends where the sector does (the mouse refuses
    /// to read past the end).
    pub fn sector(&mut self, sector: u16, size: u16) -> Result<Vec<u8>, Error> {
        let Some(place) = self.place_of(feature::PROFILES)? else { return Err(Error::NoAnswer) };
        let size = usize::from(size.max(16));
        let mut bytes = vec![0u8; size];
        let mut at = 0;
        while at < size {
            let from = at.min(size - 16);
            let [sector_high, sector_low] = sector.to_be_bytes();
            let [from_high, from_low] = (from as u16).to_be_bytes();
            let said = self.ask(place, 5, &[sector_high, sector_low, from_high, from_low])?;
            bytes[from..from + 16].copy_from_slice(&said);
            at = from + 16;
        }
        Ok(bytes)
    }

    /// Writes one sector of the mouse's memory, whole: where and how
    /// much is said first, then the bytes sixteen at a time (the last lot
    /// filled out with nothing), then that it is done. The bytes must end
    /// with their check sum, or the mouse won't use the sector. Changes
    /// what the mouse keeps: only ever on the user's say.
    pub fn write_sector(&mut self, sector: u16, bytes: &[u8]) -> Result<(), Error> {
        let Some(place) = self.place_of(feature::PROFILES)? else { return Err(Error::NoAnswer) };
        let [sector_high, sector_low] = sector.to_be_bytes();
        let [count_high, count_low] = (bytes.len() as u16).to_be_bytes();
        self.ask(place, 6, &[sector_high, sector_low, 0, 0, count_high, count_low])?;
        for piece in bytes.chunks(16) {
            let mut lot = [0u8; 16];
            lot[..piece.len()].copy_from_slice(piece);
            self.ask(place, 7, &lot)?;
        }
        self.ask(place, 8, &[])?;
        Ok(())
    }
}

/// The check sum a sector of the mouse's memory ends with, worked out
/// over everything before it (the kind known as CRC-16/CCITT-FALSE).
pub fn check_sum(bytes: &[u8]) -> u16 {
    let mut sum = 0xFFFFu16;
    for byte in bytes {
        sum ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            sum = if sum & 0x8000 != 0 { (sum << 1) ^ 0x1021 } else { sum << 1 };
        }
    }
    sum
}

/// Whether a sector's last two bytes are the check sum of the rest.
pub fn sums_up(sector: &[u8]) -> bool {
    sector.len() > 2 && check_sum(&sector[..sector.len() - 2]).to_be_bytes() == sector[sector.len() - 2..]
}

/// Whose settings a mouse follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsFrom {
    /// The profile stored in the mouse itself.
    Mouse,
    /// What the PC tells it.
    Pc,
}

/// A battery's charge from the two numbers a mouse gives: percent, and
/// one of four rough steps (8 full, 4 good, 2 low, 1 nearly empty). A
/// mouse that only knows steps says 0 percent, and one that has just
/// woken can say 0 for both: a running mouse is never at nothing, so a
/// zero is never taken at its word. Seen on a G502 X on a POWERPLAY
/// mat: now and then it said 0 %, at 82 %.
fn charge(percent: u8, steps: u8) -> Option<u8> {
    match (percent, steps) {
        (0, steps) if steps & 8 != 0 => Some(90),
        (0, steps) if steps & 4 != 0 => Some(50),
        (0, steps) if steps & 2 != 0 => Some(20),
        (0, steps) if steps & 1 != 0 => Some(5),
        (0, _) => None,
        (percent, _) => Some(percent.min(100)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
    pub millivolts: Option<u16>,
}

/// The speeds a sensor can be set to: single values, and a range with a
/// step when it gives one.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DpiChoices {
    pub values: Vec<u16>,
    /// (lowest, highest, step).
    pub range: Option<(u16, u16, u16)>,
}

/// Reads a sensor's list of speeds: 16-bit numbers, high byte first,
/// ending at a zero. A number with its top three bits set is not a speed
/// but the step between the speed before it and the one after.
fn dpi_choices(bytes: &[u8]) -> DpiChoices {
    let numbers: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes(*pair)).take_while(|number| *number != 0).collect();
    let mut choices = DpiChoices::default();
    let mut at = 0;
    while at < numbers.len() {
        match (numbers.get(at + 1), numbers.get(at + 2)) {
            (Some(step), Some(high)) if step >> 13 == 0b111 => {
                choices.range = Some((numbers[at], *high, step & 0x1FFF));
                at += 3;
            }
            _ => {
                choices.values.push(numbers[at]);
                at += 1;
            }
        }
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_sum_is_the_well_known_one() {
        // The standard check value for this kind of sum.
        assert_eq!(check_sum(b"123456789"), 0x29B1);
        let mut sector = vec![7u8; 30];
        let sum = check_sum(&sector).to_be_bytes();
        sector.extend(sum);
        assert!(sums_up(&sector));
        sector[3] = 8;
        assert!(!sums_up(&sector));
    }

    use std::collections::VecDeque;

    /// A made-up mouse behind a receiver at index 1: it knows a few
    /// features and answers as HID++ 2.0 does.
    #[derive(Default)]
    struct MadeUp {
        answers: VecDeque<Vec<u8>>,
        sent: Vec<[u8; 20]>,
        /// Reports of its own it sends before each answer.
        chatter: usize,
        asleep: bool,
    }

    impl Channel for &mut MadeUp {
        fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
            self.sent.push(*report);
            for _ in 0..self.chatter {
                self.answers.push_back(vec![0x11, 1, 0x05, 0x00, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
            let (place, function) = (report[2], report[3]);
            if self.asleep {
                self.answers.push_back(vec![0x10, 1, 0x8F, place, function, 0x09, 0]);
                return Ok(());
            }
            let mut answer = vec![0x11, 1, place, function];
            let body: Vec<u8> = match (place, function >> 4, &report[4..6]) {
                (0, 0, [0x00, 0x05]) => vec![3],
                (0, 0, [0x10, 0x04]) => vec![4],
                (0, 0, [0x22, 0x01]) => vec![5],
                (0, 0, [0x80, 0x60]) => vec![6],
                (0, 0, [0x80, 0x70]) => vec![7],
                (0, 0, [0x81, 0x00]) => vec![8],
                (8, 2, _) => vec![1],
                (8, 1, _) => vec![],
                (5, 3, _) => report[4..7].to_vec(),
                (6, 2, _) => vec![],
                (7, 0, _) => vec![2],
                (7, 3, _) => report[4..9].to_vec(),
                (0, 0, _) => vec![0],
                (0, 1, _) => vec![4, 2, 0x5A],
                (3, 0, _) => vec![18],
                (3, 1, [0, _]) => b"G502 X LIGHTSPEE".to_vec(),
                (3, 1, [16, _]) => b"D\0".to_vec(),
                (4, 1, _) => vec![77, 0x08, 1],
                (5, 1, _) => vec![0, 0x00, 0x64, 0xE0, 0x32, 0x64, 0x00, 0, 0],
                (5, 2, _) => vec![0, 0x03, 0xE8, 0x06, 0x40],
                (6, 0, _) => vec![0b1000_1011],
                (6, 1, _) => vec![1],
                _ => {
                    self.answers.push_back(vec![0x11, 1, 0xFF, place, function, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                    return Ok(());
                }
            };
            answer.extend(body);
            answer.resize(20, 0);
            self.answers.push_back(answer);
            Ok(())
        }
        fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(self.answers.pop_front())
        }
    }

    #[test]
    fn a_request_names_the_device_the_features_place_and_the_function() {
        let mut made = MadeUp::default();
        assert_eq!(Device::new(&mut made, 1).protocol(), Ok((4, 2)));
        assert_eq!(&made.sent[0][..7], &[0x11, 1, 0, 0x1B, 0, 0, 0x5A]);
    }

    #[test]
    fn the_mouse_says_its_name_battery_speed_and_report_rate() {
        let mut made = MadeUp::default();
        let mut mouse = Device::new(&mut made, 1);
        assert_eq!(mouse.name(), Ok(Some("G502 X LIGHTSPEED".to_string())));
        assert_eq!(mouse.battery(), Ok(Some(Battery { percent: Some(77), charging: true, millivolts: None })));
        assert_eq!((charge(82, 8), charge(0, 8), charge(0, 2), charge(0, 1), charge(0, 0)), (Some(82), Some(90), Some(20), Some(5), None), "a zero is never taken at its word");
        assert_eq!(mouse.dpi(), Ok(Some(1000)));
        assert_eq!(mouse.dpi_choices(), Ok(Some(DpiChoices { values: Vec::new(), range: Some((100, 25600, 50)) })));
        assert_eq!(mouse.report_rate(), Ok(Some((1, vec![1, 2, 4, 8]))));
    }

    #[test]
    fn a_feature_it_hasnt_got_is_nothing_not_an_error() {
        let mut made = MadeUp::default();
        let mut mouse = Device::new(&mut made, 1);
        assert_eq!(mouse.place_of(feature::DPI_EXTENDED), Ok(None));
    }

    #[test]
    fn the_mouses_own_reports_are_let_pass_on_the_way_to_the_answer() {
        let mut made = MadeUp { chatter: 5, ..MadeUp::default() };
        let mut mouse = Device::new(&mut made, 1);
        assert_eq!(mouse.dpi(), Ok(Some(1000)));
    }

    #[test]
    fn a_mouse_that_is_asleep_a_refusal_and_silence_are_told_apart() {
        let mut asleep = MadeUp { asleep: true, ..MadeUp::default() };
        assert_eq!(Device::new(&mut asleep, 1).protocol(), Err(Error::NotThere(9)));
        let mut made = MadeUp::default();
        assert_eq!(Device::new(&mut made, 1).ask(9, 3, &[]), Err(Error::Refused(2)));
        let mut silent = MadeUp::default();
        assert_eq!(Device::new(&mut silent, 2).protocol(), Err(Error::NoAnswer), "an answer for another device isn't ours");
    }

    #[test]
    fn a_list_of_single_speeds_is_read_as_such() {
        assert_eq!(dpi_choices(&[0x03, 0x20, 0x06, 0x40, 0x0C, 0x80, 0, 0]), DpiChoices { values: vec![800, 1600, 3200], range: None });
    }

    #[test]
    fn a_devices_lights_are_counted_and_set_to_a_color_that_isnt_saved() {
        let mut made_up = MadeUp::default();
        let mut device = Device::new(&mut made_up, 1);
        assert_eq!(device.light_zones(), Ok(Some(2)));
        assert_eq!(device.light(1, [10, 20, 30]), Ok(true));
        let sent = made_up.sent.last().expect("a request");
        // The zone, "one color", the color; all else zero, the byte that
        // would ask for it to be kept included.
        assert_eq!(&sent[2..], &[7, 0x30 | mark(), 1, 1, 10, 20, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn dpi_and_report_rate_are_set_and_the_mouse_says_whose_settings_it_follows() {
        let mut made_up = MadeUp::default();
        let mut device = Device::new(&mut made_up, 1);
        assert_eq!(device.settings_from(), Ok(Some(SettingsFrom::Mouse)));
        assert_eq!(device.set_dpi(1650), Ok(true));
        assert_eq!(&made_up.sent.last().expect("a request")[2..8], &[5, 0x30 | mark(), 0, 0x06, 0x72, 0]);
        let mut device = Device::new(&mut made_up, 1);
        assert_eq!(device.set_report_rate(2), Ok(true));
        assert_eq!(&made_up.sent.last().expect("a request")[2..6], &[6, 0x20 | mark(), 2, 0]);
        // Told to follow the PC, then its own memory again.
        let mut device = Device::new(&mut made_up, 1);
        assert_eq!(device.set_settings_from(SettingsFrom::Pc), Ok(true));
        assert_eq!(&made_up.sent.last().expect("a request")[2..5], &[8, 0x10 | mark(), 2]);
        let mut device = Device::new(&mut made_up, 1);
        assert_eq!(device.set_settings_from(SettingsFrom::Mouse), Ok(true));
        assert_eq!(&made_up.sent.last().expect("a request")[2..5], &[8, 0x10 | mark(), 1]);
    }
}
