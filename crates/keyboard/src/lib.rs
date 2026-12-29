//! Corsair's newer keyboards (the K70 PRO and its kin): their lights.
//! How they are spoken to is known from the open project OpenRGB; the
//! code is Breakerbox's own.
//!
//! The keyboard is asked to let the PC draw its lights, and the colors
//! then go in as one block: red, green and blue for each light in turn.
//! Nothing is saved to the keyboard; handed back, it shows the lighting
//! stored in it again. Left without colors for about a minute it goes
//! back by itself, so they are sent again every so often.

pub mod keeper;
pub mod layout;
pub mod remap;

/// What carries the keyboard's messages. A message is given with a zero
/// in front (the report number); the answer comes back without it.
pub trait Port {
    fn exchange(&mut self, message: &[u8]) -> Result<Vec<u8>, String>;
    /// Sends a message that isn't answered.
    fn send(&mut self, message: &[u8]) -> Result<(), String>;
    /// How long one message is, the zero in front included.
    fn size(&self) -> usize;
}

/// Wired, as the K70 PRO is.
const WIRED: u8 = 0x08;
const SET: u8 = 0x01;
const GET: u8 = 0x02;
const END: u8 = 0x05;
const BLOCK: u8 = 0x06;
const BLOCK_MORE: u8 = 0x07;
const BEGIN: u8 = 0x0D;
/// Who draws the lights: the keyboard itself, or the PC.
const WHO_DRAWS: u8 = 0x03;
const ITSELF: u8 = 0x01;
const THE_PC: u8 = 0x02;
const LIGHTS: u8 = 0x22;
/// The number the way in to the lights is opened under.
const OURS: u8 = 1;
const LIGHTS_ASKED: u8 = 0x5F;
/// What the block of colors starts with.
const DIRECT: [u8; 2] = [0x12, 0x00];
/// Things that can be read.
pub const PRODUCT: u8 = 0x12;
pub const FIRMWARE: u8 = 0x13;
/// The K70 PRO's lights: every place in its grid, lit or not.
pub const K70_PRO_LIGHTS: usize = 7 * 21;

pub struct Keyboard<P: Port> {
    port: P,
}

impl<P: Port> Keyboard<P> {
    pub fn new(port: P) -> Keyboard<P> {
        Keyboard { port }
    }

    fn message(&self, bytes: &[u8]) -> Vec<u8> {
        let mut message = vec![0u8; self.port.size()];
        message[1..=bytes.len()].copy_from_slice(bytes);
        message
    }

    /// Reads one of the keyboard's values. Changes nothing.
    pub fn read(&mut self, what: u8) -> Result<u32, String> {
        let message = self.message(&[WIRED, GET, what]);
        let answer = self.port.exchange(&message)?;
        match answer.as_slice() {
            // The answer names what was asked, then says how it went.
            [_, _, 0, a, b, c, d, ..] => Ok(u32::from_le_bytes([*a, *b, *c, *d])),
            [_, _, refused, ..] => Err(format!("the keyboard refused (code {refused})")),
            _ => Err("the keyboard's answer was too short".to_string()),
        }
    }

    /// Sends a request and sees that the keyboard took it.
    fn ask(&mut self, bytes: &[u8]) -> Result<(), String> {
        let message = self.message(bytes);
        match self.port.exchange(&message)?.as_slice() {
            [_, _, 0, ..] => Ok(()),
            [_, _, refused, ..] => Err(format!("the keyboard refused (code {refused})")),
            _ => Err("the keyboard's answer was too short".to_string()),
        }
    }

    /// Who draws the lights now: 1 the keyboard, 2 the PC. A read.
    pub fn who_draws(&mut self) -> Result<u32, String> {
        self.read(WHO_DRAWS)
    }

    /// Asks the keyboard to let the PC draw its lights.
    pub fn take(&mut self) -> Result<(), String> {
        self.ask(&[WIRED, SET, WHO_DRAWS, 0, THE_PC])?;
        // Asked as the keyboard's own program asks; what it answers
        // doesn't matter.
        let message = self.message(&[WIRED, GET, LIGHTS_ASKED]);
        self.port.exchange(&message).map(|_| ())
    }

    /// Hands the lights back: the keyboard shows what is stored in it.
    pub fn give_back(&mut self) -> Result<(), String> {
        self.ask(&[WIRED, SET, WHO_DRAWS, 0, ITSELF])
    }

    /// Sets every light, first to last.
    pub fn colors(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let mut block = DIRECT.to_vec();
        block.extend(colors.iter().flatten());
        let size = self.port.size();
        // The way in to the lights is opened under a number of
        // Breakerbox's choosing and closed under the same one. Closed
        // first as well, whatever the answer: left open (by a send that
        // was cut short) it can't be opened again, as the user's own
        // keyboard showed.
        let message = self.message(&[WIRED, END, 1, OURS]);
        self.port.exchange(&message)?;
        self.ask(&[WIRED, BEGIN, OURS, LIGHTS])?;
        // The first message says how long the block is and carries its
        // start; any more carry the rest and aren't answered.
        let (first, rest) = block.split_at(block.len().min(size - 8));
        let mut message = self.message(&[WIRED, BLOCK, OURS, block.len() as u8, (block.len() >> 8) as u8]);
        message[8..8 + first.len()].copy_from_slice(first);
        self.port.exchange(&message)?;
        for piece in rest.chunks(size - 4) {
            let mut message = self.message(&[WIRED, BLOCK_MORE, OURS]);
            message[4..4 + piece.len()].copy_from_slice(piece);
            self.port.send(&message)?;
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.ask(&[WIRED, END, 1, OURS])
    }
}

#[cfg(test)]
pub(crate) mod made_up {
    use super::Port;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A made-up keyboard: notes every message it is sent.
    #[derive(Clone)]
    pub struct Seen {
        pub sent: Rc<RefCell<Vec<Vec<u8>>>>,
        pub size: usize,
    }

    impl Seen {
        pub fn new(size: usize) -> Seen {
            Seen { sent: Default::default(), size }
        }
    }

    impl Port for Seen {
        fn exchange(&mut self, message: &[u8]) -> Result<Vec<u8>, String> {
            self.sent.borrow_mut().push(message.to_vec());
            Ok(vec![0, message[2], 0, 0xD4, 0x1B, 0, 0, 0])
        }
        fn send(&mut self, message: &[u8]) -> Result<(), String> {
            self.sent.borrow_mut().push(message.to_vec());
            Ok(())
        }
        fn size(&self) -> usize {
            self.size
        }
    }
}

#[cfg(test)]
mod tests {
    use super::made_up::Seen;
    use super::*;

    fn heads(seen: &Seen) -> Vec<Vec<u8>> {
        seen.sent.borrow().iter().map(|message| message[..6].to_vec()).collect()
    }

    #[test]
    fn a_value_is_read_low_byte_first_and_a_refusal_is_said() {
        let seen = Seen::new(1025);
        let mut keyboard = Keyboard::new(seen.clone());
        assert_eq!(keyboard.read(PRODUCT), Ok(0x1BD4));
        assert_eq!(heads(&seen), [[0, 0x08, 0x02, 0x12, 0, 0]]);
        assert_eq!(seen.sent.borrow()[0].len(), 1025);

        struct Refusing;
        impl Port for Refusing {
            fn exchange(&mut self, _: &[u8]) -> Result<Vec<u8>, String> {
                Ok(vec![0, 0x02, 5, 0, 0, 0, 0])
            }
            fn send(&mut self, _: &[u8]) -> Result<(), String> {
                Ok(())
            }
            fn size(&self) -> usize {
                65
            }
        }
        assert_eq!(Keyboard::new(Refusing).read(PRODUCT), Err("the keyboard refused (code 5)".to_string()));
    }

    #[test]
    fn the_lights_are_taken_and_handed_back_by_who_draws_them() {
        let seen = Seen::new(1025);
        let mut keyboard = Keyboard::new(seen.clone());
        keyboard.take().unwrap();
        keyboard.give_back().unwrap();
        assert_eq!(heads(&seen), [[0, 0x08, 0x01, 0x03, 0, 0x02], [0, 0x08, 0x02, 0x5F, 0, 0], [0, 0x08, 0x01, 0x03, 0, 0x01]]);
    }

    #[test]
    fn colors_go_as_one_block_between_a_begin_and_an_end() {
        let seen = Seen::new(1025);
        let mut keyboard = Keyboard::new(seen.clone());
        keyboard.colors(&[[1, 2, 3]; K70_PRO_LIGHTS]).unwrap();
        let sent = seen.sent.borrow();
        assert_eq!(sent.len(), 4);
        assert_eq!(&sent[0][..5], &[0, 0x08, 0x05, 1, 1], "closed first, in case it was left open");
        assert_eq!(&sent[1][..5], &[0, 0x08, 0x0D, 1, 0x22]);
        let sent = &sent[1..];
        // 2 + 147 × 3 = 443 bytes, said low byte first.
        assert_eq!(&sent[1][..13], &[0, 0x08, 0x06, 1, 0xBB, 0x01, 0, 0, 0x12, 0x00, 1, 2, 3]);
        assert_eq!(&sent[1][8 + 440..8 + 444], &[1, 2, 3, 0]);
        assert_eq!(&sent[2][..5], &[0, 0x08, 0x05, 1, 1], "closed under the number it was opened under");
    }

    #[test]
    fn a_block_too_long_for_one_message_goes_on_in_more() {
        let seen = Seen::new(65);
        let mut keyboard = Keyboard::new(seen.clone());
        keyboard.colors(&[[7, 8, 9]; 40]).unwrap();
        let sent = seen.sent.borrow();
        // 122 bytes: 57 in the first, 61 in the next, 4 in the last.
        assert_eq!(sent.len(), 6);
        let sent = &sent[1..];
        assert_eq!(&sent[1][..10], &[0, 0x08, 0x06, 1, 122, 0, 0, 0, 0x12, 0x00]);
        assert_eq!(&sent[2][..7], &[0, 0x08, 0x07, 1, 8, 9, 7]);
        assert_eq!(&sent[3][..9], &[0, 0x08, 0x07, 1, 9, 7, 8, 9, 0]);
    }
}
