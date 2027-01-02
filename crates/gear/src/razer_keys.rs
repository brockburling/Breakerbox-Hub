//! A Razer keypad's keys taken over through Razer's own driver, so that
//! each can be given another job while Razer Synapse is closed.
//!
//! Why a driver at all: a Tartarus sends ordinary keys, and only a
//! driver inside Windows can hold back one keyboard's keys and not
//! another's. Synapse leaves such a driver installed (its services are
//! RzCommon and RzDev_ plus the product's number). That driver keeps a
//! table of keys to hold back, and says so each time one of them is
//! pressed or let go. Breakerbox fills that table, and presses the new
//! key itself.
//!
//! Nothing here is Razer's or anyone else's code. How the driver is
//! talked to (its door's id, the five message numbers, where each
//! number sits in an entry and in a word from the driver) is known from
//! UnSynapsed's source (github.com/remesis/UnSynapsed, MIT), whose
//! authors worked it out on real devices. It hasn't been tried by
//! Breakerbox's author on a real keypad: everything unexpected ends the
//! takeover and hands the keys back.

/// The id of the door Razer's driver offers for each device it filters.
pub const DOOR: u128 = 0xe3be005d_d130_4910_88ff_09ae02f680e9;

/// The driver's messages.
const WAIT: u32 = 0x8888_3018;
const ADD: u32 = 0x8888_3024;
const REMOVE: u32 = 0x8888_302c;
const READ: u32 = 0x8888_3030;
const ENABLE: u32 = 0x8888_3034;

/// One line of the driver's table, and one word from the driver.
pub const ENTRY: usize = 0x124;
pub const WORD: usize = 0x130;

/// A keypad's key as Breakerbox numbers them: 1 to 20 as printed on a
/// Tartarus V2, then the thumb button, then the thumb pad's four ways.
pub const THUMB: u8 = 21;
pub const UP: u8 = 22;
pub const DOWN: u8 = 23;
pub const LEFT: u8 = 24;
pub const RIGHT: u8 = 25;

/// What each key sends by itself: the key's code as Windows counts
/// keys (set 1), and whether the code is one of the "extended" ones.
pub const KEYS: [(u8, u16, bool); 25] = [
    (1, 0x02, false),
    (2, 0x03, false),
    (3, 0x04, false),
    (4, 0x05, false),
    (5, 0x06, false),
    (6, 0x0F, false),
    (7, 0x10, false),
    (8, 0x11, false),
    (9, 0x12, false),
    (10, 0x13, false),
    (11, 0x3A, false),
    (12, 0x1E, false),
    (13, 0x1F, false),
    (14, 0x20, false),
    (15, 0x21, false),
    (16, 0x2A, false),
    (17, 0x2C, false),
    (18, 0x2D, false),
    (19, 0x2E, false),
    (20, 0x39, false),
    (THUMB, 0x38, false),
    (UP, 0x48, true),
    (DOWN, 0x50, true),
    (LEFT, 0x4B, true),
    (RIGHT, 0x4D, true),
];

/// The products this is written for.
pub fn known(product: u16) -> bool {
    product == 0x022B
}

/// What a key is called on the page.
pub fn name(key: u8) -> String {
    match key {
        1..=20 => format!("{key:02}"),
        THUMB => "Thumb button".to_string(),
        UP => "Thumb pad up".to_string(),
        DOWN => "Thumb pad down".to_string(),
        LEFT => "Thumb pad left".to_string(),
        RIGHT => "Thumb pad right".to_string(),
        _ => format!("Key {key}"),
    }
}

/// The driver's door, as far as this needs it. A made-up one stands in for tests.
pub trait Filter {
    /// One message and its answer: how many bytes came back.
    fn ask(&self, code: u32, told: &[u8], answer: &mut [u8]) -> std::io::Result<usize>;
    /// The driver's next word, if one came within `wait_ms`.
    fn next(&mut self, code: u32, size: usize, wait_ms: u32) -> std::io::Result<Option<Vec<u8>>>;
}

fn entry(code: u16, extended: bool) -> [u8; ENTRY] {
    let mut line = [0u8; ENTRY];
    // A key (1), its code, and 2 for an extended one.
    line[4..8].copy_from_slice(&1u32.to_le_bytes());
    line[10..12].copy_from_slice(&code.to_le_bytes());
    line[12..14].copy_from_slice(&(if extended { 2u16 } else { 0 }).to_le_bytes());
    line
}

/// The keys taken: held back by the driver until this is let go.
pub struct Taken<F: Filter> {
    door: F,
    ours: Vec<[u8; ENTRY]>,
    enabled: bool,
    /// Lines another program had left in the driver's table, cleared when the keys were taken: how many, and the start of the first, for the log.
    pub left_by_others: Option<(usize, Vec<u8>)>,
}

impl<F: Filter> Taken<F> {
    /// Takes every key of the keypad. Refused, with nothing changed,
    /// when the driver's table isn't empty: someone else (Synapse) is
    /// using the table.
    pub fn take(door: F) -> Result<Taken<F>, String> {
        let mut taken = Taken { door, ours: Vec::new(), enabled: false, left_by_others: None };
        if taken.line(0)?.is_some() {
            // Lines left in the table. The door is open for this program alone, so whoever put them
            // there is gone (seen on a real PC: Razer Synapse's own lines stay in the driver after
            // Synapse and its services are closed). Breakerbox's own, from a run cut short, are
            // cleared the careful way; anyone else's are read out and removed one by one.
            (taken.ours, taken.enabled) = (KEYS.iter().map(|(_, code, extended)| entry(*code, *extended)).collect(), true);
            if taken.give_back().is_err() {
                taken.left_by_others = Some(taken.clear_all()?);
            }
        }
        let went = taken.fill();
        if let Err(why) = went {
            let back = taken.give_back();
            return Err(match back {
                Ok(()) => why,
                Err(worse) => format!("{why} And the keys may not have been handed back ({worse}): unplug the keypad and plug it back in."),
            });
        }
        Ok(taken)
    }

    fn fill(&mut self) -> Result<(), String> {
        for (_, code, extended) in KEYS {
            let line = entry(code, extended);
            self.ours.push(line);
            self.door.ask(ADD, &line, &mut []).map_err(|error| format!("Razer's driver didn't take a key: {error}."))?;
        }
        let kept = self.same_at_the_start().map_err(|why| format!("{why} (after the keys were given)"))?;
        if kept != self.ours.len() {
            return Err(format!("Razer's driver kept {kept} of {} keys.", self.ours.len()));
        }
        self.enabled = true;
        self.door.ask(ENABLE, &1u32.to_le_bytes(), &mut []).map_err(|error| format!("Razer's driver wouldn't start holding the keys: {error}."))?;
        Ok(())
    }

    /// Empties a table nobody is using any more, whatever is in it.
    fn clear_all(&mut self) -> Result<(usize, Vec<u8>), String> {
        let _ = self.door.ask(ENABLE, &0u32.to_le_bytes(), &mut []);
        let mut lines = Vec::new();
        while let Some(line) = self.line(lines.len())? {
            lines.push(line);
            if lines.len() > 2048 {
                return Err("Razer's driver table is longer than anything this was written for.".into());
            }
        }
        for line in lines.iter().rev() {
            self.door.ask(REMOVE, &line[..32], &mut []).map_err(|error| format!("Razer's driver still holds another program's keys, and wouldn't let go of one: {error}. Restart your PC with Razer Synapse closed."))?;
        }
        if self.line(0)?.is_some() {
            return Err("Razer's driver still holds another program's keys. Restart your PC with Razer Synapse closed.".into());
        }
        Ok((lines.len(), lines.first().map(|line| line[..32].to_vec()).unwrap_or_default()))
    }

    /// One line of the driver's table, or none past its end.
    fn line(&self, at: usize) -> Result<Option<[u8; ENTRY]>, String> {
        let mut line = [0u8; ENTRY];
        match self.door.ask(READ, &(at as u32).to_le_bytes(), &mut line) {
            Ok(ENTRY) => Ok(Some(line)),
            Ok(_) => Err("Razer's driver answered with something this wasn't written for.".into()),
            // "A device attached to the system is not functioning" is how the driver says "no such line".
            Err(error) if error.raw_os_error() == Some(31) => Ok(None),
            Err(error) => Err(format!("Razer's driver couldn't be asked: {error}.")),
        }
    }

    /// How many lines at the start of the table are ours, in order. An
    /// error when one that should be ours isn't: someone else changed the
    /// table, and nothing more is touched.
    fn same_at_the_start(&self) -> Result<usize, String> {
        for at in 0..=self.ours.len() {
            let Some(line) = self.line(at)? else { return Ok(at) };
            if self.ours.get(at) != Some(&line) {
                return Err("Razer's driver table was changed by another program.".into());
            }
        }
        Err("Razer's driver table is longer than what was put in.".into())
    }

    /// The next key pressed or let go, if one was within `wait_ms`:
    /// which key, and whether it went down.
    pub fn next(&mut self, wait_ms: u32) -> Result<Option<(u8, bool)>, String> {
        let Some(word) = self.door.next(WAIT, WORD, wait_ms).map_err(|error| format!("Razer's driver stopped answering: {error}."))? else { return Ok(None) };
        read(&word).map(Some).ok_or_else(|| "Razer's driver said something this wasn't written for.".to_string())
    }

    /// Hands every key back to the keypad. Also done when this is dropped.
    pub fn give_back(&mut self) -> Result<(), String> {
        let stopped = if std::mem::take(&mut self.enabled) { self.door.ask(ENABLE, &0u32.to_le_bytes(), &mut []).map(drop).map_err(|error| error.to_string()) } else { Ok(()) };
        let mut cleared = Ok(());
        if !self.ours.is_empty() {
            match self.same_at_the_start() {
                Ok(ours) => {
                    for at in (0..ours).rev() {
                        // Only the start of a line names it.
                        if let Err(error) = self.door.ask(REMOVE, &self.ours[at][..32], &mut []) {
                            cleared = Err(error.to_string());
                            break;
                        }
                    }
                    if cleared.is_ok() && !matches!(self.line(0), Ok(None)) {
                        cleared = Err("the table wasn't empty afterwards".to_string());
                    }
                }
                Err(why) => cleared = Err(why),
            }
            self.ours.clear();
        }
        stopped.and(cleared)
    }
}

impl<F: Filter> Drop for Taken<F> {
    fn drop(&mut self) {
        let _ = self.give_back();
    }
}

/// A word from the driver: which key, and whether it went down. `None`
/// for anything else than a key this took.
fn read(word: &[u8]) -> Option<(u8, bool)> {
    if word.len() < 28 {
        return None;
    }
    let number = |at: usize| u16::from_le_bytes([word[at], word[at + 1]]);
    let (kind, source) = (u32::from_le_bytes([word[8], word[9], word[10], word[11]]), u32::from_le_bytes([word[16], word[17], word[18], word[19]]));
    let (unit, code, flags) = (number(20), number(22), number(24));
    // A key event (2) from a key (1), not one the driver made up itself (unit ABCD); flags: 1 let go, 2 extended.
    if kind != 2 || source != 1 || unit == 0xABCD || flags & !3 != 0 {
        return None;
    }
    let extended = flags & 2 != 0;
    KEYS.iter().find(|(_, has, wide)| *has == code && *wide == extended).map(|(key, _, _)| (*key, flags & 1 == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    /// A driver made up for tests: a table, whether it holds keys, and words to say.
    #[derive(Default)]
    struct Made {
        table: Vec<[u8; ENTRY]>,
        holding: bool,
        words: VecDeque<Vec<u8>>,
        /// Refuses the add of this many-th line.
        refuse_add_at: Option<usize>,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Made>>);

    impl Filter for Fake {
        fn ask(&self, code: u32, told: &[u8], answer: &mut [u8]) -> std::io::Result<usize> {
            let mut made = self.0.borrow_mut();
            match code {
                READ => {
                    let at = u32::from_le_bytes(told.try_into().unwrap()) as usize;
                    let Some(line) = made.table.get(at) else { return Err(std::io::Error::from_raw_os_error(31)) };
                    answer.copy_from_slice(line);
                    Ok(ENTRY)
                }
                ADD => {
                    if made.refuse_add_at == Some(made.table.len()) {
                        return Err(std::io::Error::from_raw_os_error(5));
                    }
                    made.table.push(told.try_into().unwrap());
                    Ok(0)
                }
                REMOVE => {
                    assert_eq!(told.len(), 32);
                    let at = made.table.iter().position(|line| line[..32] == *told).expect("a line that is there");
                    made.table.remove(at);
                    Ok(0)
                }
                ENABLE => {
                    made.holding = u32::from_le_bytes(told.try_into().unwrap()) == 1;
                    Ok(0)
                }
                other => panic!("an unknown message {other:#x}"),
            }
        }

        fn next(&mut self, code: u32, size: usize, _wait_ms: u32) -> std::io::Result<Option<Vec<u8>>> {
            assert_eq!((code, size), (WAIT, WORD));
            Ok(self.0.borrow_mut().words.pop_front())
        }
    }

    fn word(code: u16, flags: u16) -> Vec<u8> {
        let mut word = vec![0u8; WORD];
        word[8..12].copy_from_slice(&2u32.to_le_bytes());
        word[16..20].copy_from_slice(&1u32.to_le_bytes());
        word[22..24].copy_from_slice(&code.to_le_bytes());
        word[24..26].copy_from_slice(&flags.to_le_bytes());
        word
    }

    #[test]
    fn every_key_is_taken_heard_and_handed_back() {
        let driver = Fake::default();
        let mut taken = Taken::take(driver.clone()).unwrap();
        {
            let made = driver.0.borrow();
            assert!(made.holding && made.table.len() == 25);
            // Key 01 sends "1" (code 2); the pad's up is an extended 48.
            assert_eq!((&made.table[0][4..8], &made.table[0][10..14]), (&[1, 0, 0, 0][..], &[2, 0, 0, 0][..]));
            assert_eq!(&made.table[21][10..14], &[0x48, 0, 2, 0]);
        }
        driver.0.borrow_mut().words.extend([word(0x10, 0), word(0x10, 1), word(0x48, 2), word(0x48, 3), word(0x38, 0)]);
        let heard: Vec<_> = std::iter::from_fn(|| taken.next(0).unwrap()).collect();
        assert_eq!(heard, [(7, true), (7, false), (UP, true), (UP, false), (THUMB, true)]);
        // The numpad's 8 has the pad's code without "extended": not a key of the keypad's.
        driver.0.borrow_mut().words.push_back(word(0x48, 0));
        assert!(taken.next(0).is_err(), "a key that wasn't taken ends it");
        drop(taken);
        let made = driver.0.borrow();
        assert!(!made.holding && made.table.is_empty(), "everything handed back");
    }

    #[test]
    fn lines_a_closed_program_left_behind_are_cleared_first() {
        let driver = Fake::default();
        {
            let mut made = driver.0.borrow_mut();
            // As Razer Synapse leaves them: some keys of its own, and still holding.
            made.table.extend([entry(0x1E, false), entry(0x44, false), entry(0x48, true)]);
            made.holding = true;
        }
        let taken = Taken::take(driver.clone()).unwrap();
        assert_eq!(taken.left_by_others.as_ref().map(|(count, first)| (*count, first.len())), Some((3, 32)));
        assert!(driver.0.borrow().table.len() == 25 && driver.0.borrow().table[0] == entry(0x02, false));
        drop(taken);
        assert!(driver.0.borrow().table.is_empty());
    }

    #[test]
    fn lines_left_by_breakerbox_itself_are_cleared_and_the_keys_taken_again() {
        let driver = Fake::default();
        {
            let mut made = driver.0.borrow_mut();
            // Cut short after twelve keys had gone in, and still holding them.
            made.table = KEYS.iter().take(12).map(|(_, code, extended)| entry(*code, *extended)).collect();
            made.holding = true;
        }
        let taken = Taken::take(driver.clone()).unwrap();
        assert!(driver.0.borrow().table.len() == 25 && driver.0.borrow().holding);
        drop(taken);
        assert!(driver.0.borrow().table.is_empty());
    }

    #[test]
    fn a_key_the_driver_refuses_ends_it_with_everything_handed_back() {
        let driver = Fake::default();
        driver.0.borrow_mut().refuse_add_at = Some(9);
        assert!(Taken::take(driver.clone()).err().unwrap().contains("didn't take a key"));
        let made = driver.0.borrow();
        assert!(made.table.is_empty() && !made.holding);
    }

    #[test]
    fn a_table_someone_else_changed_is_not_emptied() {
        let driver = Fake::default();
        let mut taken = Taken::take(driver.clone()).unwrap();
        // Another program swaps a line for one of its own.
        driver.0.borrow_mut().table[3] = entry(0x44, false);
        assert!(taken.give_back().is_err());
        assert_eq!(driver.0.borrow().table.len(), 25, "none of the lines is removed once the table isn't ours alone");
    }

    #[test]
    fn only_a_keys_own_word_is_read() {
        assert_eq!(read(&word(0x02, 0)), Some((1, true)));
        assert_eq!(read(&word(0x39, 1)), Some((20, false)));
        let mut odd = word(0x02, 0);
        odd[8] = 3;
        assert_eq!(read(&odd), None);
        let mut made_up = word(0x02, 0);
        made_up[20..22].copy_from_slice(&0xABCDu16.to_le_bytes());
        assert_eq!(read(&made_up), None);
        assert_eq!(read(&word(0x02, 4)), None);
        assert_eq!(read(&[0; 10]), None);
        assert!(known(0x022B) && !known(0x0244));
        assert_eq!((name(3), name(THUMB)), ("03".to_string(), "Thumb button".to_string()));
    }
}
