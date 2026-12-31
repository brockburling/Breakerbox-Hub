//! Whole messages for the hub, and its answers read back.
//!
//! A message is 513 bytes: `00 00 01`, a command, its data, zeros. An
//! answer is 512 bytes; what it is about sits at bytes 4 and 5, and its
//! contents start at byte 6.

/// A message to the hub, with the byte Windows wants in front of it.
pub const WRITE_SIZE: usize = 513;
/// An answer from the hub.
pub const READ_SIZE: usize = 512;

/// What an answer is about, and what a write carries.
pub const SPEEDS: [u8; 2] = [0x25, 0x00];
pub const TEMPERATURES: [u8; 2] = [0x10, 0x00];
pub const DEVICES: [u8; 2] = [0x21, 0x00];
pub const SET_SPEED: [u8; 2] = [0x07, 0x00];
pub const COLOUR: [u8; 2] = [0x12, 0x00];

/// How much of a long write fits in one message.
const PIECE: usize = 508;

/// The hub's doors: one is opened, used and closed again for each thing
/// asked of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// What is plugged into the hub.
    Devices = 0x36,
    Temperatures = 0x21,
    Speeds = 0x17,
    SetSpeed = 0x18,
    /// The lights. Opened its own way (`open_colour`) and left open.
    Colour = 0x22,
}

/// A whole message: `00 00 01`, the command, its data, zeros.
pub fn packet(command: &[u8], data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; WRITE_SIZE];
    bytes[2] = 0x01;
    bytes[3..3 + command.len()].copy_from_slice(command);
    bytes[3 + command.len()..3 + command.len() + data.len()].copy_from_slice(data);
    bytes
}

/// Asks which firmware the hub runs. Changes nothing.
pub fn firmware() -> Vec<u8> {
    packet(&[0x02, 0x13], &[])
}

/// Tells the hub a program is in charge now (its lights go dark until a
/// colour is sent).
pub fn take_charge() -> Vec<u8> {
    packet(&[0x01, 0x03, 0x00, 0x02], &[])
}

/// Tells the hub to work by itself again, from what is stored in it.
pub fn give_back() -> Vec<u8> {
    packet(&[0x01, 0x03, 0x00, 0x01], &[])
}

pub fn open(endpoint: Endpoint) -> Vec<u8> {
    packet(&[0x0D, 0x01], &[endpoint as u8])
}

pub fn close(endpoint: Endpoint) -> Vec<u8> {
    packet(&[0x05, 0x01, 0x01], &[endpoint as u8])
}

/// Opens the door the lights are written through.
pub fn open_colour() -> Vec<u8> {
    packet(&[0x0D, 0x00], &[Endpoint::Colour as u8])
}

/// The messages that set every light on the hub: `rgb` holds three bytes
/// a light, in channel order. The whole is its length, two zeros, what it
/// is, and the colours; it goes out in pieces, the first under the colour
/// write command and the rest under "more of the same".
pub fn colour_messages(rgb: &[u8]) -> Vec<Vec<u8>> {
    let length = (rgb.len() + COLOUR.len()) as u16;
    let mut whole = Vec::with_capacity(6 + rgb.len());
    whole.extend_from_slice(&length.to_le_bytes());
    whole.extend_from_slice(&[0, 0]);
    whole.extend_from_slice(&COLOUR);
    whole.extend_from_slice(rgb);
    whole.chunks(PIECE).enumerate().map(|(index, piece)| packet(if index == 0 { &[0x06, 0x00] } else { &[0x07, 0x00] }, piece)).collect()
}

/// Asks for what the open endpoint holds.
pub fn read() -> Vec<u8> {
    packet(&[0x08, 0x01], &[])
}

/// Writes to the open endpoint: how long what follows is (low byte
/// first), two zeros, what kind of thing it is, and the thing itself.
pub fn write(kind: [u8; 2], payload: &[u8]) -> Vec<u8> {
    let length = (payload.len() + kind.len()) as u16;
    let mut data = Vec::with_capacity(6 + payload.len());
    data.extend_from_slice(&length.to_le_bytes());
    data.extend_from_slice(&[0, 0]);
    data.extend_from_slice(&kind);
    data.extend_from_slice(payload);
    packet(&[0x06, 0x01], &data)
}

/// Why an answer couldn't be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// Not even long enough to say what it is about.
    TooShort,
    /// About something other than what was asked.
    WrongKind { wanted: [u8; 2], got: [u8; 2] },
    /// It says it holds more than it does.
    CutOff,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FrameError::TooShort => write!(f, "the hub's answer was too short to read"),
            FrameError::WrongKind { wanted, got } => write!(f, "the hub answered about {got:02X?} when asked about {wanted:02X?}"),
            FrameError::CutOff => write!(f, "the hub's answer ended before its contents did"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub major: u8,
    pub minor: u8,
    pub build: u16,
}

pub fn parse_firmware(answer: &[u8]) -> Result<Firmware, FrameError> {
    if answer.len() < 8 {
        return Err(FrameError::TooShort);
    }
    Ok(Firmware { major: answer[4], minor: answer[5], build: u16::from_le_bytes([answer[6], answer[7]]) })
}

/// How many things an answer of `kind` says it holds. They start at byte 7.
fn count_of(answer: &[u8], kind: [u8; 2]) -> Result<usize, FrameError> {
    if answer.len() < 7 {
        return Err(FrameError::TooShort);
    }
    let got = [answer[4], answer[5]];
    if got != kind {
        return Err(FrameError::WrongKind { wanted: kind, got });
    }
    Ok(answer[6] as usize)
}

/// One number for each place on the hub: `None` where the hub says there
/// is nothing to read.
fn numbers(answer: &[u8], kind: [u8; 2]) -> Result<Vec<Option<i16>>, FrameError> {
    let count = count_of(answer, kind)?;
    // Three bytes each: whether there is a value (0 means yes), then the
    // value, low byte first.
    let (entries, _) = answer[7..].as_chunks::<3>();
    let entries = entries.get(..count).ok_or(FrameError::CutOff)?;
    Ok(entries.iter().map(|&[status, low, high]| (status == 0).then(|| i16::from_le_bytes([low, high]))).collect())
}

/// Fan and pump speeds in turns a minute, one for each place on the hub.
pub fn parse_speeds(answer: &[u8]) -> Result<Vec<Option<u16>>, FrameError> {
    Ok(numbers(answer, SPEEDS)?.into_iter().map(|rpm| rpm.and_then(|rpm| u16::try_from(rpm).ok())).collect())
}

/// Temperatures in degrees Celsius, one for each place on the hub.
pub fn parse_temperatures(answer: &[u8]) -> Result<Vec<Option<f32>>, FrameError> {
    Ok(numbers(answer, TEMPERATURES)?.into_iter().map(|tenths| tenths.map(|tenths| tenths as f32 / 10.0)).collect())
}

/// What kind of thing is plugged into the hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fan,
    /// A liquid cooler or a pump: what it reports as its speed is the
    /// pump's.
    Cooler,
    /// Something with no speed of its own to set: a cooler's screen, a
    /// water block, a power supply. It may have lights.
    Part,
    /// Something this code doesn't know, by the hub's number for it.
    Other(u8),
}

impl Kind {
    /// By the lists of the open projects OpenRGB and OpenLinkHub (read 2026-12-30).
    fn of(number: u8, model: u8) -> Kind {
        match (number, model) {
            // QX, LX, RX RGB MAX, RX MAX, RX RGB, RX, the XG3's and the VRM's own.
            (0x01..=0x04 | 0x0F | 0x13 | 0x0A | 0x10, _) | (0x1A, 0) => Kind::Fan,
            // H-series and TITAN coolers, XD5 and XD6 pumps.
            (0x07 | 0x11 | 0x0C | 0x19, _) | (0x1A, 1) => Kind::Cooler,
            // Lit cases, coolers' screens, power supplies, water blocks, the XD5's screen.
            (0x05 | 0x06 | 0x0B | 0x09 | 0x0D | 0x0E, _) | (0x1A, 8) => Kind::Part,
            (other, _) => Kind::Other(other),
        }
    }
}

/// One thing plugged into the hub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attached {
    /// Its place on the hub, counted from 1.
    pub channel: u8,
    pub kind: Kind,
    /// The hub's own number for what kind of thing it is.
    pub number: u8,
    pub model: u8,
    /// Its own serial, which stays with it wherever it is plugged in.
    pub serial: String,
}

impl Attached {
    /// How many lights it has, each set with three bytes of colour. A
    /// kind this code doesn't know is taken to have none.
    pub fn lights(&self) -> usize {
        match (self.number, self.model) {
            (0x01, _) => 34,
            (0x02, _) => 18,
            (0x03 | 0x0F, _) | (0x1A, 0) => 8,
            (0x07 | 0x11, _) | (0x1A, 1) => 20,
            // The XD5's screen (0x0E) is the pump listed once more: its lights are the pump's.
            (0x0C | 0x19 | 0x0A, _) | (0x05, 1) => 22,
            (0x06 | 0x09, _) => 24,
            (0x0D, _) => 16,
            (0x05, 2) => 160,
            (0x1A, 8) => 32,
            _ => 0,
        }
    }
}

/// What is plugged into the hub. Each place has eight bytes (its kind at
/// 2, its model at 3, the length of its serial at 7) and then its serial;
/// an empty place has the eight bytes alone, with a length of nothing.
pub fn parse_attached(answer: &[u8]) -> Result<Vec<Attached>, FrameError> {
    let count = count_of(answer, DEVICES)?;
    let mut found = Vec::new();
    let mut at = 7;
    for channel in 1..=count {
        let head = answer.get(at..at + 8).ok_or(FrameError::CutOff)?;
        let length = head[7] as usize;
        at += 8;
        if length == 0 {
            continue;
        }
        let serial = answer.get(at..at + length).ok_or(FrameError::CutOff)?;
        at += length;
        found.push(Attached {
            channel: channel as u8,
            kind: Kind::of(head[2], head[3]),
            number: head[2],
            model: head[3],
            serial: String::from_utf8_lossy(serial).trim_end_matches('\0').to_string(),
        });
    }
    Ok(found)
}

/// What a speed write carries: how many, then for each, in channel order,
/// its channel, a zero for "percent", the percent, and a zero.
pub fn speed_payload(targets: &[(u8, u8)]) -> Vec<u8> {
    let mut targets = targets.to_vec();
    targets.sort_by_key(|&(channel, _)| channel);
    let mut payload = vec![targets.len() as u8];
    for (channel, percent) in targets {
        payload.extend_from_slice(&[channel, 0x00, percent.min(100), 0x00]);
    }
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer as the hub gives it: `kind` at bytes 4 and 5, `body`
    /// from byte 6, zeros to the end.
    fn answer(kind: [u8; 2], body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; READ_SIZE];
        bytes[4..6].copy_from_slice(&kind);
        bytes[6..6 + body.len()].copy_from_slice(body);
        bytes
    }

    /// One place on the hub in the list of what is attached.
    fn place(kind: u8, model: u8, serial: &str) -> Vec<u8> {
        let mut bytes = vec![0, 0, kind, model, 0, 0, 0, serial.len() as u8];
        bytes.extend_from_slice(serial.as_bytes());
        bytes
    }

    #[test]
    fn a_packet_starts_00_00_01_then_the_command() {
        let sent = packet(&[0xAA, 0xBB], &[1, 2, 3]);
        assert_eq!(sent.len(), WRITE_SIZE);
        assert_eq!(sent[..8], [0x00, 0x00, 0x01, 0xAA, 0xBB, 1, 2, 3]);
        assert!(sent[8..].iter().all(|&byte| byte == 0), "the rest is zeros");
    }

    #[test]
    fn the_fixed_commands_are_the_hubs_own() {
        assert_eq!(firmware()[..5], [0, 0, 1, 0x02, 0x13]);
        assert_eq!(take_charge()[..7], [0, 0, 1, 0x01, 0x03, 0x00, 0x02]);
        assert_eq!(give_back()[..7], [0, 0, 1, 0x01, 0x03, 0x00, 0x01]);
        assert_eq!(read()[..5], [0, 0, 1, 0x08, 0x01]);
    }

    #[test]
    fn an_endpoint_is_opened_and_closed_by_its_number() {
        assert_eq!(open(Endpoint::Speeds)[..6], [0, 0, 1, 0x0D, 0x01, 0x17]);
        assert_eq!(close(Endpoint::Speeds)[..7], [0, 0, 1, 0x05, 0x01, 0x01, 0x17]);
        assert_eq!(open(Endpoint::Temperatures)[5], 0x21);
        assert_eq!(open(Endpoint::Devices)[5], 0x36);
        assert_eq!(open(Endpoint::SetSpeed)[5], 0x18);
    }

    #[test]
    fn a_write_carries_its_length_then_its_kind() {
        // One fan, on channel 5, to 60 percent.
        let sent = write(SET_SPEED, &[1, 5, 0, 60, 0]);
        assert_eq!(sent[..16], [0, 0, 1, 0x06, 0x01, 0x07, 0x00, 0x00, 0x00, 0x07, 0x00, 1, 5, 0, 60, 0]);
        assert_eq!(sent.len(), WRITE_SIZE);
    }

    #[test]
    fn firmware_is_read_from_bytes_4_to_7() {
        let mut bytes = vec![0u8; READ_SIZE];
        bytes[4..8].copy_from_slice(&[3, 11, 0x86, 0x02]);
        assert_eq!(parse_firmware(&bytes), Ok(Firmware { major: 3, minor: 11, build: 646 }));
        assert_eq!(parse_firmware(&bytes[..7]), Err(FrameError::TooShort));
    }

    #[test]
    fn speeds_come_three_bytes_each_and_a_bad_status_is_no_value() {
        // Three places: 650 RPM, nothing there, 2436 RPM.
        let bytes = answer(SPEEDS, &[3, 0, 0x8A, 0x02, 1, 0, 0, 0, 0x84, 0x09]);
        assert_eq!(parse_speeds(&bytes), Ok(vec![Some(650), None, Some(2436)]));
    }

    #[test]
    fn temperatures_are_tenths_and_can_be_below_zero() {
        // 33.6 degrees, nothing there, and five below (a probe in the cold).
        let bytes = answer(TEMPERATURES, &[3, 0, 0x50, 0x01, 1, 0, 0, 0, 0xCE, 0xFF]);
        assert_eq!(parse_temperatures(&bytes), Ok(vec![Some(33.6), None, Some(-5.0)]));
    }

    #[test]
    fn an_answer_of_another_kind_is_refused() {
        let bytes = answer(TEMPERATURES, &[1, 0, 0x50, 0x01]);
        assert_eq!(parse_speeds(&bytes), Err(FrameError::WrongKind { wanted: SPEEDS, got: TEMPERATURES }));
    }

    #[test]
    fn an_answer_cut_short_is_refused_not_read_past() {
        // It says nine places and holds two.
        let whole = answer(SPEEDS, &[9, 0, 0x8A, 0x02, 0, 0x8A, 0x02]);
        assert_eq!(parse_speeds(&whole[..13]), Err(FrameError::CutOff));
        assert_eq!(parse_speeds(&whole[..5]), Err(FrameError::TooShort));
        assert_eq!(parse_attached(&answer(DEVICES, &[2, 0, 0, 1, 0, 0, 0, 0, 4, b'A'])[..17]), Err(FrameError::CutOff));
    }

    #[test]
    fn empty_places_on_the_hub_are_skipped_and_channels_count_from_one() {
        let mut body = vec![3];
        body.extend(place(0x01, 0, "FAN-A"));
        body.extend([0u8; 8]); // nothing on channel 2
        body.extend(place(0x01, 0, "FAN-C"));
        let found = parse_attached(&answer(DEVICES, &body)).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].channel, found[0].serial.as_str()), (1, "FAN-A"));
        assert_eq!((found[1].channel, found[1].serial.as_str()), (3, "FAN-C"));
    }

    #[test]
    fn fans_coolers_and_anything_else_are_told_apart() {
        let mut body = vec![4];
        body.extend(place(0x01, 0, "QX"));
        body.extend(place(0x07, 0, "H100i"));
        body.extend(place(0x0F, 0, "RX"));
        body.extend(place(0x09, 1, "BLOCK"));
        let found = parse_attached(&answer(DEVICES, &body)).unwrap();
        let kinds: Vec<Kind> = found.iter().map(|attached| attached.kind).collect();
        assert_eq!(kinds, [Kind::Fan, Kind::Cooler, Kind::Fan, Kind::Part]);
        assert_eq!(found[3].model, 1);
    }

    #[test]
    fn each_kind_of_thing_has_its_number_of_lights() {
        let mut body = vec![4];
        body.extend(place(0x01, 0, "QX"));
        body.extend(place(0x07, 0, "H100i"));
        body.extend(place(0x13, 0, "RX"));
        body.extend(place(0x55, 0, "NEW"));
        let found = parse_attached(&answer(DEVICES, &body)).unwrap();
        let lights: Vec<usize> = found.iter().map(Attached::lights).collect();
        assert_eq!(lights, [34, 20, 0, 0], "a QX fan, the cooler, a fan with no lights, something unknown");
    }

    #[test]
    fn a_coolers_screen_is_no_pump_and_its_lights_are_counted() {
        let body: Vec<u8> = [vec![3], place(0x07, 5, "COOLER"), place(0x06, 0, "SCREEN"), place(0x11, 2, "TITAN")].concat();
        let found = parse_attached(&answer(DEVICES, &body)).unwrap();
        assert_eq!(found.iter().map(|thing| (thing.kind, thing.lights())).collect::<Vec<_>>(), [(Kind::Cooler, 20), (Kind::Part, 24), (Kind::Cooler, 20)]);
    }

    #[test]
    fn a_short_colour_message_is_one_piece() {
        // Two lights, both a dim white.
        let pieces = colour_messages(&[102, 102, 102, 102, 102, 102]);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0][..17], [0, 0, 1, 0x06, 0x00, 8, 0, 0, 0, 0x12, 0x00, 102, 102, 102, 102, 102, 102]);
        assert!(pieces[0][17..].iter().all(|&byte| byte == 0));
        assert_eq!(pieces[0].len(), WRITE_SIZE);
    }

    #[test]
    fn a_long_colour_message_goes_out_in_pieces_of_508() {
        // This PC's hub: seven QX fans and the cooler, 258 lights.
        let lights = 7 * 34 + 20;
        let rgb = vec![102u8; lights * 3];
        let pieces = colour_messages(&rgb);
        assert_eq!(pieces.len(), 2, "774 bytes of color and 6 in front make 780: 508 and 272");
        // The first: its command, how long the whole is (776, low byte
        // first), two zeros, what it is, then colour to the end.
        assert_eq!(pieces[0][..11], [0, 0, 1, 0x06, 0x00, 0x08, 0x03, 0, 0, 0x12, 0x00]);
        assert!(pieces[0][11..513].iter().all(|&byte| byte == 102), "502 bytes of color fill the first piece");
        // The second: the command for "more of the same", then the rest.
        assert_eq!(pieces[1][..5], [0, 0, 1, 0x07, 0x00]);
        assert!(pieces[1][5..5 + 272].iter().all(|&byte| byte == 102));
        assert!(pieces[1][5 + 272..].iter().all(|&byte| byte == 0));
        assert!(pieces.iter().all(|piece| piece.len() == WRITE_SIZE));
    }

    #[test]
    fn the_colour_door_is_opened_its_own_way() {
        assert_eq!(open_colour()[..6], [0, 0, 1, 0x0D, 0x00, 0x22]);
        assert_eq!(close(Endpoint::Colour)[..7], [0, 0, 1, 0x05, 0x01, 0x01, 0x22]);
    }

    #[test]
    fn speeds_go_out_in_channel_order_as_percent() {
        assert_eq!(speed_payload(&[(7, 45), (1, 60), (13, 100)]), [3, 1, 0, 60, 0, 7, 0, 45, 0, 13, 0, 100, 0]);
        assert_eq!(speed_payload(&[(1, 250)]), [1, 1, 0, 100, 0], "never more than all of it");
        assert_eq!(speed_payload(&[]), [0]);
    }
}
