//! Elgato's Stream Decks: which keys are held and dials turned, and the
//! pictures on the keys.
//!
//! Known from Elgato's own published papers for the current ones
//! (docs.elgato.com/streamdeck/hid) and, for the first and the Mini,
//! from the open project elgato-streamdeck (MPL-2.0), both read
//! 2026-12-27. The code is Breakerbox's own. The pictures are shown, not
//! stored: unplugged, it goes back to Elgato's own logo.

use crate::Wire;

pub const ELGATO: u16 = 0x0FD9;

/// How a picture has to lie for the key to show it the right way up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lie {
    AsItIs,
    /// Turned half round.
    Upside,
    /// Turned a quarter and mirrored (the Mini).
    Quarter,
    /// Turned three quarters (the Plus XL).
    Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    /// The first one: a BMP in two pieces, and its keys count from the right.
    First,
    Mini,
    /// Everything since: JPEG in pieces of a thousand.
    Now,
    /// Keys and nothing to show on them.
    Pedal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    pub name: &'static str,
    pub across: u8,
    pub down: u8,
    pub dials: u8,
    /// The Neo's two plain buttons, after its keys.
    pub plain: u8,
    /// The width and height of a key's picture.
    pub size: usize,
    sort: Sort,
    lie: Lie,
}

const fn now(name: &'static str, across: u8, down: u8, dials: u8, plain: u8, size: usize, lie: Lie) -> Model {
    Model { name, across, down, dials, plain, size, sort: Sort::Now, lie }
}

pub fn model(vid: u16, pid: u16) -> Option<Model> {
    if vid != ELGATO {
        return None;
    }
    Some(match pid {
        0x0060 => Model { name: "Stream Deck", across: 5, down: 3, dials: 0, plain: 0, size: 72, sort: Sort::First, lie: Lie::Upside },
        0x006D | 0x0080 | 0x00A5 | 0x00B9 => now("Stream Deck", 5, 3, 0, 0, 72, Lie::Upside),
        0x0063 | 0x0090 | 0x00B3 | 0x00B8 => Model { name: "Stream Deck Mini", across: 3, down: 2, dials: 0, plain: 0, size: 80, sort: Sort::Mini, lie: Lie::Quarter },
        0x006C | 0x008F | 0x00BA => now("Stream Deck XL", 8, 4, 0, 0, 96, Lie::Upside),
        0x009A => now("Stream Deck Neo", 4, 2, 0, 2, 96, Lie::Upside),
        0x0084 => now("Stream Deck +", 4, 2, 4, 0, 120, Lie::AsItIs),
        0x00C6 => now("Stream Deck + XL", 9, 4, 6, 0, 120, Lie::Side),
        0x0086 => Model { name: "Stream Deck Pedal", across: 3, down: 1, dials: 0, plain: 0, size: 0, sort: Sort::Pedal, lie: Lie::AsItIs },
        _ => return None,
    })
}

impl Model {
    pub fn keys(&self) -> u8 {
        self.across * self.down
    }

    pub fn shows(&self) -> bool {
        self.sort != Sort::Pedal
    }
}

/// Something done on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    /// A key by its place, counted from the top left; the Neo's plain buttons come after.
    Key(u8, bool),
    Dial(u8, bool),
    /// Turned this many steps, to the right or (under 0) to the left.
    Turned(u8, i8),
}

pub struct Deck {
    wire: Box<dyn Wire>,
    pub model: Model,
    held: Vec<bool>,
    dials: Vec<bool>,
}

impl Deck {
    pub fn new(vid: u16, pid: u16, wire: Box<dyn Wire>) -> Result<Deck, String> {
        let model = model(vid, pid).ok_or("not a Stream Deck Breakerbox knows")?;
        Ok(Deck { wire, model, held: vec![false; usize::from(model.keys() + model.plain)], dials: vec![false; model.dials.into()] })
    }

    /// Waits for something to be done on it, half a second at most.
    pub fn listen(&mut self) -> Result<Vec<Done>, String> {
        Ok(self.wire.read()?.map(|report| self.take_in(&report)).unwrap_or_default())
    }

    fn take_in(&mut self, report: &[u8]) -> Vec<Done> {
        let mut all = Vec::new();
        let old = matches!(self.model.sort, Sort::First | Sort::Mini);
        match (report.get(1), old) {
            (_, true) | (Some(0), false) => {
                let from = if old { 1 } else { 4 };
                for place in 0..self.held.len() {
                    let down = report.get(from + self.said_as(place as u8) as usize).is_some_and(|state| *state != 0);
                    if self.held[place] != down {
                        self.held[place] = down;
                        all.push(Done::Key(place as u8, down));
                    }
                }
            }
            (Some(3), false) => {
                for dial in 0..self.dials.len() {
                    let value = report.get(5 + dial).copied().unwrap_or(0);
                    if report.get(4) == Some(&1) {
                        if value != 0 {
                            all.push(Done::Turned(dial as u8, value as i8));
                        }
                    } else if self.dials[dial] != (value != 0) {
                        self.dials[dial] = value != 0;
                        all.push(Done::Dial(dial as u8, value != 0));
                    }
                }
            }
            _ => {}
        }
        all
    }

    /// The number a key has on the device. The first one counts each row from the right.
    fn said_as(&self, place: u8) -> u8 {
        if self.model.sort == Sort::First {
            let across = self.model.across;
            place / across * across + (across - 1 - place % across)
        } else {
            place
        }
    }

    pub fn brightness(&mut self, percent: u8) -> Result<(), String> {
        let percent = percent.min(100);
        match self.model.sort {
            Sort::First | Sort::Mini => {
                let mut bytes = vec![0u8; 17];
                bytes[..6].copy_from_slice(&[0x05, 0x55, 0xAA, 0xD1, 0x01, percent]);
                self.wire.set_feature(&bytes)
            }
            Sort::Now => {
                let mut bytes = vec![0u8; 32];
                bytes[..3].copy_from_slice(&[0x03, 0x08, percent]);
                self.wire.set_feature(&bytes)
            }
            Sort::Pedal => Ok(()),
        }
    }

    /// Elgato's own logo again.
    pub fn let_go(&mut self) {
        let _ = match self.model.sort {
            Sort::First | Sort::Mini => {
                let mut bytes = vec![0u8; 17];
                bytes[..2].copy_from_slice(&[0x0B, 0x63]);
                self.wire.set_feature(&bytes)
            }
            Sort::Now => {
                let mut bytes = vec![0u8; 32];
                bytes[..2].copy_from_slice(&[0x03, 0x02]);
                self.wire.set_feature(&bytes)
            }
            Sort::Pedal => Ok(()),
        };
    }

    /// Shows a picture on a key: `size` times `size` dots, row by row from the top left.
    pub fn picture(&mut self, place: u8, dots: &[[u8; 3]]) -> Result<(), String> {
        let size = self.model.size;
        if !self.model.shows() || place >= self.model.keys() || dots.len() != size * size {
            return Err("no such picture".into());
        }
        let laid = laid(dots, size, self.model.lie);
        let key = self.said_as(place);
        match self.model.sort {
            Sort::Now => {
                let file = crate::jpeg::encode(&laid, size, size);
                let pieces = file.chunks(1024 - 8).count();
                for (at, piece) in file.chunks(1024 - 8).enumerate() {
                    let mut bytes = vec![0u8; 1024];
                    bytes[..8].copy_from_slice(&[0x02, 0x07, key, u8::from(at + 1 == pieces), piece.len() as u8, (piece.len() >> 8) as u8, at as u8, (at >> 8) as u8]);
                    bytes[8..8 + piece.len()].copy_from_slice(piece);
                    self.wire.write(&bytes)?;
                }
                Ok(())
            }
            sort => {
                // Never the pedal, which was seen to above.
                let file = bmp(&laid, size);
                // The first takes it in two halves, the Mini in pieces of a thousand.
                let (long, most) = if sort == Sort::First { (8191, file.len().div_ceil(2)) } else { (1024, 1024 - 16) };
                let pieces = file.chunks(most).count();
                for (at, piece) in file.chunks(most).enumerate() {
                    let mut bytes = vec![0u8; long];
                    let number = if sort == Sort::First { at as u8 + 1 } else { at as u8 };
                    bytes[..6].copy_from_slice(&[0x02, 0x01, number, 0, u8::from(at + 1 == pieces), key + 1]);
                    bytes[16..16 + piece.len()].copy_from_slice(piece);
                    self.wire.write(&bytes)?;
                }
                Ok(())
            }
        }
    }
}

fn laid(dots: &[[u8; 3]], size: usize, lie: Lie) -> Vec<[u8; 3]> {
    let last = size - 1;
    (0..size * size)
        .map(|at| {
            let (x, y) = (at % size, at / size);
            let (from_x, from_y) = match lie {
                Lie::AsItIs => (x, y),
                Lie::Upside => (last - x, last - y),
                Lie::Quarter => (last - y, last - x),
                Lie::Side => (last - y, x),
            };
            dots[from_y * size + from_x]
        })
        .collect()
}

/// A plain BMP file: 24 bits a dot, the bottom row first. `size` is a
/// multiple of four, so no row needs filling up.
fn bmp(dots: &[[u8; 3]], size: usize) -> Vec<u8> {
    let long = size * size * 3;
    let mut file = Vec::with_capacity(54 + long);
    file.extend(b"BM");
    for value in [54 + long as u32, 0, 54, 40, size as u32, size as u32, 1 | 24 << 16, 0, long as u32, 3780, 3780, 0, 0] {
        file.extend(value.to_le_bytes());
    }
    file.extend(dots.chunks(size).rev().flatten().flat_map(|[red, green, blue]| [*blue, *green, *red]));
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{answering, bench};

    #[test]
    fn keys_and_dials_are_heard_once_each_way() {
        let mut down = vec![0u8; 512];
        (down[0], down[2], down[4 + 5]) = (0x01, 8, 1);
        let up = {
            let mut up = down.clone();
            up[4 + 5] = 0;
            up
        };
        let mut turned = vec![0u8; 512];
        (turned[0], turned[1], turned[4], turned[6]) = (0x01, 3, 1, 0xFE);
        let mut pressed = vec![0u8; 512];
        (pressed[0], pressed[1], pressed[8]) = (0x01, 3, 1);
        let (wire, _) = answering(&[&down, &down, &up, &turned, &pressed]);
        let mut deck = Deck::new(ELGATO, 0x0084, wire).unwrap();
        let heard: Vec<Vec<Done>> = (0..6).map(|_| deck.listen().unwrap()).collect();
        assert_eq!(heard, [vec![Done::Key(5, true)], vec![], vec![Done::Key(5, false)], vec![Done::Turned(1, -2)], vec![Done::Dial(3, true)], vec![]]);
        // The first one counts its rows from the right.
        let mut first = vec![0u8; 17];
        (first[0], first[1]) = (0x01, 1);
        let (wire, _) = answering(&[&first]);
        assert_eq!(Deck::new(ELGATO, 0x0060, wire).unwrap().listen().unwrap(), [Done::Key(4, true)]);
    }

    #[test]
    fn a_picture_goes_out_in_pieces_and_comes_back_whole() {
        let (wire, seen) = bench();
        let mut deck = Deck::new(ELGATO, 0x006C, wire).unwrap();
        // Something with enough in it to need several pieces.
        let dots: Vec<[u8; 3]> = (0..96 * 96).map(|at| [(at * 37 % 251) as u8, (at / 96) as u8 * 2, (at % 96) as u8 * 2]).collect();
        deck.picture(9, &dots).unwrap();
        let sent = seen.written();
        assert!(sent.len() > 1 && sent.iter().all(|piece| piece.len() == 1024 && piece[..3] == [0x02, 0x07, 9]));
        assert_eq!(sent.iter().map(|piece| piece[3]).collect::<Vec<_>>(), (0..sent.len()).map(|at| u8::from(at + 1 == sent.len())).collect::<Vec<_>>());
        let file: Vec<u8> = sent.iter().flat_map(|piece| piece[8..8 + usize::from(u16::from_le_bytes([piece[4], piece[5]]))].to_vec()).collect();
        assert_eq!((&file[..2], &file[file.len() - 2..]), (&[0xFF, 0xD8][..], &[0xFF, 0xD9][..]));
        assert!(deck.picture(32, &dots).is_err() && deck.picture(0, &dots[1..]).is_err());
    }

    #[test]
    fn the_mini_gets_a_bmp_turned_its_way() {
        let (wire, seen) = bench();
        let mut deck = Deck::new(ELGATO, 0x0090, wire).unwrap();
        let mut dots = vec![[0u8; 3]; 80 * 80];
        dots[0] = [1, 2, 3];
        deck.picture(2, &dots).unwrap();
        let sent = seen.written();
        let file: Vec<u8> = sent.iter().flat_map(|piece| piece[16..].to_vec()).collect();
        assert_eq!((&sent[0][..6], &file[..2], u32::from_le_bytes(file[2..6].try_into().unwrap())), (&[0x02, 0x01, 0, 0, 0, 3][..], &b"BM"[..], 54 + 80 * 80 * 3));
        // The top left dot lies at the bottom right, which a BMP has at the end of its first row.
        assert_eq!(file[54 + 79 * 3..54 + 80 * 3], [3, 2, 1]);
        deck.brightness(70).unwrap();
        assert_eq!(seen.features()[0][..6], [0x05, 0x55, 0xAA, 0xD1, 0x01, 70]);
    }
}
