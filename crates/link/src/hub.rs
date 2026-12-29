//! Talking to the hub: which messages go out, in what order, for each
//! thing Breakerbox asks of it. How they reach the hub is the
//! `Transport`'s business.

use crate::frames::{self, Attached, Endpoint, Firmware, FrameError};
use std::time::Duration;

/// How a message reaches the hub and its answer comes back: one whole
/// message out, one whole answer in.
pub trait Transport {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>, TransportError>;

    /// Takes this program's turn at the device, where turns are taken.
    /// Every message of one question and its answer goes out inside one
    /// turn.
    fn lock(&mut self) -> Result<(), TransportError> {
        Ok(())
    }

    /// Ends the turn.
    fn unlock(&mut self) {}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// The hub isn't there any more (unplugged, or Windows took it away).
    Gone,
    /// It didn't answer in time.
    NoAnswer,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubError {
    Transport(TransportError),
    /// It answered, but not with something that could be read.
    Frame(FrameError),
    /// The hub said no: a write it kept refusing, or a question it
    /// won't answer while it is working by itself.
    Refused,
}

impl From<TransportError> for HubError {
    fn from(err: TransportError) -> Self {
        HubError::Transport(err)
    }
}

impl From<FrameError> for HubError {
    fn from(err: FrameError) -> Self {
        HubError::Frame(err)
    }
}

impl std::fmt::Display for HubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HubError::Transport(TransportError::Gone) => write!(f, "the hub isn't there"),
            HubError::Transport(TransportError::NoAnswer) => write!(f, "the hub didn't answer"),
            HubError::Transport(TransportError::Other(why)) => write!(f, "the hub couldn't be reached: {why}"),
            HubError::Frame(why) => write!(f, "{why}"),
            HubError::Refused => write!(f, "the hub kept refusing"),
        }
    }
}

/// A write the hub refuses is tried this many more times.
const MORE_TRIES: u32 = 20;

/// The hub, through some way of reaching it.
pub struct Hub<T: Transport> {
    transport: T,
    /// Between tries of a refused write.
    between_tries: Duration,
    /// After the hub is told a program is in charge, before anything else
    /// is asked of it.
    after_taking_charge: Duration,
    /// Whether the door for colors has been opened and left open. It is
    /// opened once: closing it, even for a moment, may let a fan go
    /// back to its own effect.
    colours_open: bool,
}

impl<T: Transport> Hub<T> {
    pub fn new(transport: T) -> Self {
        Self { transport, between_tries: Duration::from_millis(100), after_taking_charge: Duration::from_millis(500), colours_open: false }
    }

    /// The same hub with other waits (tests use none).
    pub fn with_waits(mut self, between_tries: Duration, after_taking_charge: Duration) -> Self {
        self.between_tries = between_tries;
        self.after_taking_charge = after_taking_charge;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// One turn at the hub: everything `ask` sends goes out with the
    /// shared lock held, and the lock is let go whatever comes of it.
    fn turn<R>(&mut self, ask: impl FnOnce(&mut T) -> Result<R, HubError>) -> Result<R, HubError> {
        self.transport.lock()?;
        let answer = ask(&mut self.transport);
        self.transport.unlock();
        answer
    }

    /// Which firmware the hub runs. Changes nothing on it.
    pub fn firmware(&mut self) -> Result<Firmware, HubError> {
        self.turn(|hub| Ok(frames::parse_firmware(&taken(hub.exchange(&frames::firmware())?)?)?))
    }

    /// Tells the hub a program is in charge. Its lights go dark until a
    /// colour is sent, and it does what it is told until it is given back
    /// or stops hearing from the program.
    pub fn take_charge(&mut self) -> Result<(), HubError> {
        self.colours_open = false;
        self.turn(|hub| Ok(hub.exchange(&frames::take_charge()).map(drop)?))?;
        std::thread::sleep(self.after_taking_charge);
        Ok(())
    }

    /// Tells the hub to work by itself again.
    pub fn give_back(&mut self) -> Result<(), HubError> {
        self.colours_open = false;
        self.turn(|hub| Ok(hub.exchange(&frames::give_back()).map(drop)?))
    }

    /// The hub's raw answer for one of its doors: closed first in case it
    /// was left open, opened, read, and closed again.
    pub fn raw(&mut self, endpoint: Endpoint) -> Result<Vec<u8>, HubError> {
        self.turn(|hub| {
            hub.exchange(&frames::close(endpoint))?;
            hub.exchange(&frames::open(endpoint))?;
            let answer = hub.exchange(&frames::read());
            let closed = hub.exchange(&frames::close(endpoint));
            let answer = answer?;
            closed?;
            taken(answer)
        })
    }

    /// Sets every light on the hub to one colour. `attached` is the list
    /// the hub gave: the lights go in channel order, as many for each
    /// thing as its kind has.
    pub fn set_colour(&mut self, attached: &[Attached], rgb: [u8; 3]) -> Result<(), HubError> {
        self.set_colours(attached, |_| rgb)
    }

    /// Sets the lights of each thing on the hub to a colour of its own.
    pub fn set_colours(&mut self, attached: &[Attached], colour_of: impl Fn(&Attached) -> [u8; 3]) -> Result<(), HubError> {
        self.set_lights(attached, |thing, _| colour_of(thing))
    }

    /// The same, with a colour for each light of each thing: lights are
    /// counted from 0 in the order the thing itself has them.
    pub fn set_lights(&mut self, attached: &[Attached], colour_of: impl Fn(&Attached, usize) -> [u8; 3]) -> Result<(), HubError> {
        let mut in_order: Vec<&Attached> = attached.iter().collect();
        in_order.sort_by_key(|thing| thing.channel);
        let colours: Vec<u8> = in_order.iter().flat_map(|thing| (0..thing.lights()).flat_map(|light| colour_of(thing, light))).collect();
        let messages = frames::colour_messages(&colours);
        let was_open = std::mem::take(&mut self.colours_open);
        let done = self.turn(|hub| {
            if was_open {
                match send_all(hub, &messages) {
                    // Shut behind our back: opened again below.
                    Err(HubError::Refused) => {}
                    done => return done,
                }
            }
            // Closed first in case someone left it open; then left open,
            // as the hub expects of this door.
            hub.exchange(&frames::close(Endpoint::Colour))?;
            hub.exchange(&frames::open_colour())?;
            send_all(hub, &messages)
        });
        self.colours_open = done.is_ok();
        done
    }

    /// What is plugged into the hub.
    pub fn attached(&mut self) -> Result<Vec<Attached>, HubError> {
        Ok(frames::parse_attached(&self.raw(Endpoint::Devices)?)?)
    }

    /// Speeds in turns a minute, one for each place on the hub.
    pub fn speeds(&mut self) -> Result<Vec<Option<u16>>, HubError> {
        Ok(frames::parse_speeds(&self.raw(Endpoint::Speeds)?)?)
    }

    /// Temperatures in degrees Celsius, one for each place on the hub.
    pub fn temperatures(&mut self) -> Result<Vec<Option<f32>>, HubError> {
        Ok(frames::parse_temperatures(&self.raw(Endpoint::Temperatures)?)?)
    }

    /// Sets speeds, as (channel, percent), all in one message. The hub
    /// takes them only while a program is in charge. A write it refuses
    /// is tried again a few times.
    pub fn set_speeds(&mut self, targets: &[(u8, u8)]) -> Result<(), HubError> {
        let message = frames::write(frames::SET_SPEED, &frames::speed_payload(targets));
        let between_tries = self.between_tries;
        self.turn(|hub| {
            hub.exchange(&frames::close(Endpoint::SetSpeed))?;
            hub.exchange(&frames::open(Endpoint::SetSpeed))?;
            let written = write_until_taken(hub, &message, between_tries);
            let closed = hub.exchange(&frames::close(Endpoint::SetSpeed));
            written?;
            closed?;
            Ok(())
        })
    }
}

fn send_all<T: Transport>(hub: &mut T, messages: &[Vec<u8>]) -> Result<(), HubError> {
    for message in messages {
        taken(hub.exchange(message)?)?;
    }
    Ok(())
}

/// An answer, unless the hub marked it as a no (anything but zero at
/// byte 3). A refused answer still holds whatever the hub's last answer
/// left there, so it is never handed on to be read.
fn taken(answer: Vec<u8>) -> Result<Vec<u8>, HubError> {
    if answer.get(3).is_some_and(|&status| status != 0) { Err(HubError::Refused) } else { Ok(answer) }
}

/// Writes until the hub takes it. The hub marks an answer it isn't happy
/// with at byte 3.
fn write_until_taken<T: Transport>(hub: &mut T, message: &[u8], between_tries: Duration) -> Result<(), HubError> {
    for attempt in 0..=MORE_TRIES {
        if attempt > 0 {
            std::thread::sleep(between_tries);
        }
        let answer = hub.exchange(message)?;
        if answer.get(3).is_none_or(|&status| status == 0) {
            return Ok(());
        }
    }
    Err(HubError::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Scripted, Thing};
    use crate::frames::{Endpoint, Firmware, Kind};
    use std::time::Duration;

    /// A hub with two fans and a cooler on it that a program is already
    /// in charge of, and a driver that doesn't wait between tries.
    fn hub() -> Hub<Scripted> {
        let mut hub = hub_by_itself();
        hub.transport_mut().in_charge = true;
        hub
    }

    /// The same hub working by itself, as it is found.
    fn hub_by_itself() -> Hub<Scripted> {
        let mut scripted = Scripted::default();
        scripted.plug(1, Thing::new(0x01, "FAN-A", 650, 25.6));
        scripted.plug(2, Thing::new(0x01, "FAN-B", 486, 27.6));
        scripted.plug(4, Thing::new(0x07, "COOLER", 2436, 33.6));
        Hub::new(scripted).with_waits(Duration::ZERO, Duration::ZERO)
    }

    /// The commands sent so far, each as its bytes after the `00 00 01`
    /// and up to the first of the zeros that fill the message.
    fn sent(hub: &Hub<Scripted>) -> Vec<Vec<u8>> {
        hub.transport().sent.iter().map(|packet| packet[3..7].to_vec()).collect()
    }

    #[test]
    fn the_firmware_is_asked_for_and_read() {
        let mut hub = hub();
        assert_eq!(hub.firmware(), Ok(Firmware { major: 3, minor: 11, build: 646 }));
    }

    #[test]
    fn reading_speeds_closes_opens_reads_and_closes() {
        let mut hub = hub();
        let speeds = hub.speeds().unwrap();
        assert_eq!(speeds, [None, Some(650), Some(486), None, Some(2436)], "place 0 is the hub itself: nothing there");
        let door = Endpoint::Speeds as u8;
        assert_eq!(sent(&hub), [[0x05, 0x01, 0x01, door], [0x0D, 0x01, door, 0], [0x08, 0x01, 0, 0], [0x05, 0x01, 0x01, door]]);
    }

    #[test]
    fn temperatures_are_read_the_same_way_through_their_own_door() {
        let mut hub = hub();
        assert_eq!(hub.temperatures().unwrap(), [None, Some(25.6), Some(27.6), None, Some(33.6)]);
        assert_eq!(sent(&hub)[1], [0x0D, 0x01, Endpoint::Temperatures as u8, 0]);
    }

    #[test]
    fn the_list_of_what_is_attached_comes_back_whole() {
        let mut hub = hub();
        let attached = hub.attached().unwrap();
        let seen: Vec<(u8, Kind, &str)> = attached.iter().map(|thing| (thing.channel, thing.kind, thing.serial.as_str())).collect();
        assert_eq!(seen, [(1, Kind::Fan, "FAN-A"), (2, Kind::Fan, "FAN-B"), (4, Kind::Cooler, "COOLER")]);
    }

    #[test]
    fn setting_speeds_writes_one_message_for_all_fans() {
        let mut hub = hub();
        hub.set_speeds(&[(2, 45), (1, 60), (4, 70)]).unwrap();
        let door = Endpoint::SetSpeed as u8;
        assert_eq!(sent(&hub), [[0x05, 0x01, 0x01, door], [0x0D, 0x01, door, 0], [0x06, 0x01, 15, 0], [0x05, 0x01, 0x01, door]]);
        let set: Vec<(u8, u8)> = hub.transport().set.iter().map(|(&channel, &percent)| (channel, percent)).collect();
        assert_eq!(set, [(1, 60), (2, 45), (4, 70)]);
    }

    #[test]
    fn a_refused_write_is_tried_again() {
        let mut hub = hub();
        hub.transport_mut().refuse_writes = 2;
        hub.set_speeds(&[(1, 60)]).unwrap();
        let writes = sent(&hub).iter().filter(|command| command[..2] == [0x06, 0x01]).count();
        assert_eq!(writes, 3, "refused twice, taken the third time");
        assert_eq!(hub.transport().set.get(&1), Some(&60));
    }

    #[test]
    fn a_write_refused_every_time_is_given_up_and_the_door_closed() {
        let mut hub = hub();
        hub.transport_mut().refuse_writes = 1000;
        assert_eq!(hub.set_speeds(&[(1, 60)]), Err(HubError::Refused));
        let commands = sent(&hub);
        let writes = commands.iter().filter(|command| command[..2] == [0x06, 0x01]).count();
        assert_eq!(writes, 21, "the first try and twenty more");
        assert_eq!(commands.last().unwrap()[..3], [0x05, 0x01, 0x01], "the door is closed behind it all the same");
        assert!(hub.transport().set.is_empty());
    }

    #[test]
    fn a_hub_that_has_gone_is_an_error_not_a_hang() {
        let mut hub = hub();
        hub.transport_mut().gone = true;
        assert_eq!(hub.speeds(), Err(HubError::Transport(TransportError::Gone)));
        assert_eq!(hub.set_speeds(&[(1, 60)]), Err(HubError::Transport(TransportError::Gone)));
    }

    #[test]
    fn a_hub_working_by_itself_refuses_to_be_read() {
        // As the real one did at first contact: `08 03` and nothing new
        // behind it. What was left in its answer is never read as if it
        // were the answer.
        let mut hub = hub_by_itself();
        assert_eq!(hub.firmware(), Ok(Firmware { major: 3, minor: 11, build: 646 }), "the firmware it does give");
        assert_eq!(hub.speeds(), Err(HubError::Refused));
        assert_eq!(hub.temperatures(), Err(HubError::Refused));
        assert_eq!(hub.attached(), Err(HubError::Refused));
        hub.take_charge().unwrap();
        assert_eq!(hub.speeds().unwrap(), [None, Some(650), Some(486), None, Some(2436)]);
    }

    #[test]
    fn the_colour_goes_to_every_light_in_one_go() {
        let mut hub = hub();
        let attached = hub.attached().unwrap();
        hub.transport_mut().sent.clear();
        hub.set_colour(&attached, [102, 102, 102]).unwrap();
        // Two QX fans and the cooler: 34 + 34 + 20 lights.
        assert_eq!(hub.transport().colours, vec![102u8; 88 * 3]);
        assert_eq!(sent(&hub), [[0x05, 0x01, 0x01, 0x22], [0x0D, 0x00, 0x22, 0], [0x06, 0x00, 10, 1]], "the door closed in case, opened, and one piece written");
    }

    #[test]
    fn the_door_for_colors_is_opened_once_and_again_only_when_it_was_shut() {
        let mut hub = hub();
        let attached = hub.attached().unwrap();
        let opened = |hub: &Hub<Scripted>| sent(hub).iter().filter(|command| command[..3] == [0x0D, 0x00, 0x22]).count();
        for _ in 0..3 {
            hub.set_colour(&attached, [9, 9, 9]).unwrap();
            hub.speeds().unwrap();
        }
        assert_eq!(opened(&hub), 1);
        // Shut behind its back: opened again, within the same send.
        hub.transport_mut().shut_colours();
        hub.set_colour(&attached, [7, 7, 7]).unwrap();
        assert_eq!((opened(&hub), hub.transport().colours[0]), (2, 7));
        hub.take_charge().unwrap();
        hub.set_colour(&attached, [5, 5, 5]).unwrap();
        assert_eq!(opened(&hub), 3, "after taking charge it starts shut");
    }

    #[test]
    fn taking_charge_and_giving_back_send_their_commands() {
        let mut hub = hub_by_itself();
        assert!(!hub.transport().in_charge);
        hub.take_charge().unwrap();
        assert!(hub.transport().in_charge);
        hub.give_back().unwrap();
        assert!(!hub.transport().in_charge);
        assert_eq!(sent(&hub), [[0x01, 0x03, 0x00, 0x02], [0x01, 0x03, 0x00, 0x01]]);
    }

    #[test]
    fn every_conversation_with_the_hub_is_held_under_the_lock() {
        // Other tools that read Corsair devices take turns through a
        // shared lock; a whole question and its answer happen inside one
        // turn, never a message at a time.
        let mut hub = hub();
        hub.firmware().unwrap();
        hub.speeds().unwrap();
        hub.set_speeds(&[(1, 60)]).unwrap();
        hub.take_charge().unwrap();
        hub.give_back().unwrap();
        let scripted = hub.transport();
        assert!(!scripted.spoken_to_unlocked, "a message went out without the lock held");
        assert_eq!(scripted.turns, 5, "one turn for each thing asked");
        assert!(!scripted.locked, "the lock was left held");
    }

    #[test]
    fn the_lock_is_let_go_when_the_hub_fails_too() {
        let mut hub = hub();
        hub.transport_mut().answer_wrongly = true;
        assert!(hub.speeds().is_err());
        assert!(!hub.transport().locked, "the lock was left held after a failure");
        hub.transport_mut().lock_is_busy = true;
        assert_eq!(hub.firmware(), Err(HubError::Transport(TransportError::NoAnswer)), "someone else kept the lock");
        assert!(hub.transport().sent.len() == 4, "nothing more was sent without the lock");
    }

    #[test]
    fn an_answer_about_something_else_is_an_error() {
        let mut hub = hub();
        hub.transport_mut().answer_wrongly = true;
        assert!(matches!(hub.speeds(), Err(HubError::Frame(_))));
    }

    #[test]
    fn each_thing_can_be_given_a_colour_of_its_own() {
        let mut hub = hub();
        let attached = hub.attached().unwrap();
        let chosen = attached[1].serial.clone();
        hub.set_colours(&attached, |thing| if thing.serial == chosen { [9, 9, 9] } else { [0, 0, 0] }).unwrap();
        let colours = &hub.transport().colours;
        let before: usize = attached[..1].iter().map(|thing| thing.lights() * 3).sum();
        let own = attached[1].lights() * 3;
        assert!(colours[..before].iter().all(|&byte| byte == 0));
        assert!(colours[before..before + own].iter().all(|&byte| byte == 9));
        assert!(colours[before + own..].iter().all(|&byte| byte == 0));
        assert_eq!(colours.len(), attached.iter().map(|thing| thing.lights() * 3).sum::<usize>());
    }
}
