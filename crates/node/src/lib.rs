//! Corsair's lighting controllers for light strips: the LS100 and the
//! Lighting Node family it belongs to. How they are spoken to is known
//! from the open project OpenRGB; the code is Breakerbox's own.
//!
//! The controller takes 64-byte messages. A channel is first put under
//! the PC's control; then the colors go in as all the reds, all the
//! greens and all the blues, fifty lights at a time, and a last message
//! shows them. Left alone for more than a few seconds it goes back to
//! its own effect, so the last message is sent again every so often.

pub mod keeper;

/// What carries the controller's messages: 64 bytes out (with a zero in
/// front for the report number), the answer back.
pub trait Port {
    fn exchange(&mut self, message: &[u8; 65]) -> Result<Vec<u8>, String>;
}

const FIRMWARE: u8 = 0x02;
const DIRECT: u8 = 0x32;
const SHOW: u8 = 0x33;
const CONTROL: u8 = 0x38;
const BY_ITSELF: u8 = 0x01;
const BY_THE_PC: u8 = 0x02;
/// The most lights one message carries.
const AT_A_TIME: usize = 50;
/// The most lights a channel is sent: where a light starts has to fit
/// one byte.
pub const MOST_LIGHTS: usize = 150;
/// The controller's two sockets for strips. Which one a strip is on
/// isn't something it tells, so both are driven.
pub const CHANNELS: [u8; 2] = [0, 1];

fn message(bytes: &[u8]) -> [u8; 65] {
    let mut message = [0u8; 65];
    message[1..=bytes.len()].copy_from_slice(bytes);
    message
}

/// The messages that set a channel's lights, first to last, and show
/// them. Lights past the most a channel is sent are left out.
pub fn color_messages(channel: u8, colors: &[[u8; 3]]) -> Vec<[u8; 65]> {
    let colors = &colors[..colors.len().min(MOST_LIGHTS)];
    let mut messages = Vec::new();
    for (piece, lights) in colors.chunks(AT_A_TIME).enumerate() {
        for part in 0..3u8 {
            let mut bytes = vec![DIRECT, channel, (piece * AT_A_TIME) as u8, lights.len() as u8, part];
            bytes.extend(lights.iter().map(|color| color[part as usize]));
            messages.push(message(&bytes));
        }
    }
    messages.push(message(&[SHOW, 0xFF]));
    messages
}

/// The messages that set the lights on both sockets and show them. Each
/// socket is put under the PC's control again first, every time: told
/// only once, the user's own controller went on showing its own effect.
pub fn color_messages_everywhere(colors: &[[u8; 3]]) -> Vec<[u8; 65]> {
    let mut messages = Vec::new();
    for channel in CHANNELS {
        messages.push(message(&[CONTROL, channel, BY_THE_PC]));
        let mut one = color_messages(channel, colors);
        one.pop();
        messages.extend(one);
    }
    messages.push(message(&[SHOW, 0xFF]));
    messages
}

pub struct Node<P: Port> {
    port: P,
}

impl<P: Port> Node<P> {
    pub fn new(port: P) -> Node<P> {
        Node { port }
    }

    /// The controller's firmware version: a read, to see it is there.
    pub fn firmware(&mut self) -> Result<(u8, u8, u8), String> {
        let answer = self.port.exchange(&message(&[FIRMWARE]))?;
        match answer.as_slice() {
            [_, major, minor, patch, ..] => Ok((*major, *minor, *patch)),
            _ => Err("the controller's answer was too short".to_string()),
        }
    }

    /// Puts a channel under the PC's control.
    pub fn take(&mut self, channel: u8) -> Result<(), String> {
        self.port.exchange(&message(&[CONTROL, channel, BY_THE_PC])).map(|_| ())
    }

    /// Hands a channel back to the controller's own effect.
    pub fn give_back(&mut self, channel: u8) -> Result<(), String> {
        self.port.exchange(&message(&[CONTROL, channel, BY_ITSELF])).map(|_| ())
    }

    /// Sets a channel's lights and shows them.
    pub fn colors(&mut self, channel: u8, colors: &[[u8; 3]]) -> Result<(), String> {
        color_messages(channel, colors).iter().try_for_each(|message| self.port.exchange(message).map(|_| ()))
    }

    /// Sets the lights on both sockets and shows them.
    pub fn colors_everywhere(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        color_messages_everywhere(colors).iter().try_for_each(|message| self.port.exchange(message).map(|_| ()))
    }

    /// Hands both sockets back to the controller's own effect.
    pub fn give_back_everywhere(&mut self) -> Result<(), String> {
        CHANNELS.into_iter().try_for_each(|channel| self.give_back(channel))
    }

    /// Shows the lights again as they are: what keeps the controller
    /// from going back to its own effect.
    pub fn still_here(&mut self) -> Result<(), String> {
        self.port.exchange(&message(&[SHOW, 0xFF])).map(|_| ())
    }
}

#[cfg(test)]
pub(crate) mod made_up {
    use super::Port;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A made-up controller: notes every message it is sent.
    #[derive(Clone, Default)]
    pub struct Seen(pub Rc<RefCell<Vec<[u8; 65]>>>);

    impl Port for Seen {
        fn exchange(&mut self, message: &[u8; 65]) -> Result<Vec<u8>, String> {
            self.0.borrow_mut().push(*message);
            Ok(vec![0, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::made_up::Seen;
    use super::*;

    #[test]
    fn colors_go_as_reds_greens_and_blues_then_a_message_to_show_them() {
        let messages = color_messages(0, &[[1, 2, 3], [4, 5, 6]]);
        assert_eq!(messages.len(), 4);
        assert_eq!(&messages[0][..9], &[0, 0x32, 0, 0, 2, 0, 1, 4, 0]);
        assert_eq!(&messages[1][..9], &[0, 0x32, 0, 0, 2, 1, 2, 5, 0]);
        assert_eq!(&messages[2][..9], &[0, 0x32, 0, 0, 2, 2, 3, 6, 0]);
        assert_eq!(&messages[3][..4], &[0, 0x33, 0xFF, 0]);
    }

    #[test]
    fn more_than_fifty_lights_go_fifty_at_a_time_each_piece_saying_where_it_starts() {
        let messages = color_messages(1, &[[9, 9, 9]; 120]);
        assert_eq!(messages.len(), 3 * 3 + 1);
        let starts: Vec<(u8, u8, u8)> = messages[..9].iter().map(|message| (message[2], message[3], message[4])).collect();
        assert_eq!(starts, [(1, 0, 50), (1, 0, 50), (1, 0, 50), (1, 50, 50), (1, 50, 50), (1, 50, 50), (1, 100, 20), (1, 100, 20), (1, 100, 20)]);
        assert_eq!(color_messages(0, &[[1, 1, 1]; 999]).len(), 3 * 3 + 1, "never more than a channel is sent");
    }

    #[test]
    fn both_sockets_are_taken_and_colored_every_time_then_shown_once() {
        let messages = color_messages_everywhere(&[[1, 2, 3]; 2]);
        let heads: Vec<[u8; 3]> = messages.iter().map(|message| [message[1], message[2], message[3]]).collect();
        assert_eq!(heads, [[0x38, 0, 2], [0x32, 0, 0], [0x32, 0, 0], [0x32, 0, 0], [0x38, 1, 2], [0x32, 1, 0], [0x32, 1, 0], [0x32, 1, 0], [0x33, 0xFF, 0]]);
    }

    #[test]
    fn a_channel_is_taken_and_handed_back_by_name() {
        let seen = Seen::default();
        let mut node = Node::new(seen.clone());
        assert_eq!(node.firmware(), Ok((1, 2, 3)));
        node.take(0).unwrap();
        node.still_here().unwrap();
        node.give_back(0).unwrap();
        let sent: Vec<[u8; 4]> = seen.0.borrow().iter().map(|message| [message[1], message[2], message[3], message[4]]).collect();
        assert_eq!(sent, [[0x02, 0, 0, 0], [0x38, 0, 2, 0], [0x33, 0xFF, 0, 0], [0x38, 0, 1, 0]]);
    }
}
