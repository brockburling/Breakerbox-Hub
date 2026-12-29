//! The lighting controller ASUS puts on its graphics cards (made by ENE),
//! on the card's own wire. How it is spoken to is known from the open
//! project OpenRGB; this code is Breakerbox's own.
//!
//! The controller has numbered registers. To reach one, its number is
//! written to command 0x00 (high half first), then a byte is read from
//! command 0x81 or written to command 0x01. Breakerbox names the register
//! before every byte, and never uses the controller's "save" (which
//! writes to its lasting memory): what Breakerbox sets is gone when the
//! card loses power or is handed back.

/// A wire a controller sits on: bytes read from or written to a command
/// of the device. `Err` is the wire's own number for what went wrong.
pub trait Wire {
    fn read(&mut self, command: u8, data: &mut [u8]) -> Result<(), i32>;
    fn write(&mut self, command: u8, data: &[u8]) -> Result<(), i32>;
}

const NAME: u16 = 0x1000;
const CONFIG: u16 = 0x1C00;
/// Whether colours come from outside (1) or from its own effects (0).
const DIRECT: u16 = 0x8020;
const APPLY: u16 = 0x80A0;
const APPLY_NOW: u8 = 0x01;
/// Where the second generation keeps the colours it is handed: three
/// bytes a light, as red, blue, green.
const COLOURS: u16 = 0x8100;
/// The most lights that room holds.
const MOST_LIGHTS: usize = 32;
/// Where in its table a graphics card's controller says how many lights
/// it has.
const LIGHTS_IN_CONFIG: usize = 3;
/// The family of controller Breakerbox knows how to hand colours to.
/// Another is left alone.
const KNOWN: &str = "AUMA0-E6K5-";

/// A lighting controller found on a wire.
pub struct Controller<W: Wire> {
    wire: W,
    /// What the controller calls itself.
    pub name: String,
    /// How many lights it says it has.
    pub lights: usize,
    /// Its table of settings, as read.
    pub config: Vec<u8>,
}

impl<W: Wire> Controller<W> {
    /// Looks for a controller on `wire`. Only reads until one of a known
    /// family is recognised: sixteen bytes that read 0 to 15 are how it
    /// is known to be there at all.
    pub fn find(mut wire: W) -> Result<Option<Controller<W>>, i32> {
        for place in 0..16u8 {
            let mut byte = [0u8];
            if wire.read(0xA0 + place, &mut byte).is_err() || byte[0] != place {
                return Ok(None);
            }
        }
        let mut controller = Controller { wire, name: String::new(), lights: 0, config: Vec::new() };
        let mut name = Vec::new();
        for place in 0..16 {
            name.push(controller.register(NAME + place)?);
        }
        controller.name = name.iter().take_while(|byte| **byte != 0).map(|byte| *byte as char).collect();
        if !controller.name.starts_with(KNOWN) {
            return Ok(None);
        }
        for place in 0..64 {
            let byte = controller.register(CONFIG + place)?;
            controller.config.push(byte);
        }
        controller.lights = (controller.config[LIGHTS_IN_CONFIG] as usize).min(MOST_LIGHTS);
        Ok(Some(controller))
    }

    fn point_at(&mut self, register: u16) -> Result<(), i32> {
        self.wire.write(0x00, &register.to_be_bytes())
    }

    fn register(&mut self, register: u16) -> Result<u8, i32> {
        self.point_at(register)?;
        let mut byte = [0u8];
        self.wire.read(0x81, &mut byte)?;
        Ok(byte[0])
    }

    fn set(&mut self, register: u16, value: u8) -> Result<(), i32> {
        self.point_at(register)?;
        self.wire.write(0x01, &[value])
    }

    /// Takes the lights over: colours come from Breakerbox from now on.
    pub fn take(&mut self) -> Result<(), i32> {
        self.set(DIRECT, 1)?;
        self.set(APPLY, APPLY_NOW)
    }

    /// Hands the lights back to the controller's own saved effect.
    pub fn give_back(&mut self) -> Result<(), i32> {
        self.set(DIRECT, 0)?;
        self.set(APPLY, APPLY_NOW)
    }

    /// Sets the lights, first to last, each as red, green, blue. Lights
    /// beyond those given keep what they had; colours beyond the lights
    /// it has are left out.
    pub fn colours(&mut self, colours: &[[u8; 3]]) -> Result<(), i32> {
        for (light, [red, green, blue]) in colours.iter().take(self.lights).enumerate() {
            let at = COLOURS + 3 * light as u16;
            self.set(at, *red)?;
            self.set(at + 1, *blue)?;
            self.set(at + 2, *green)?;
        }
        Ok(())
    }

    /// The wire, back again.
    pub fn into_wire(self) -> W {
        self.wire
    }
}

#[cfg(test)]
pub(crate) mod made_up {
    use super::*;
    use std::collections::BTreeMap;

    /// A made-up controller: registers behind a pointer, as the real one
    /// has, and a note of everything written.
    #[derive(Default)]
    pub struct MadeUp {
        pub registers: BTreeMap<u16, u8>,
        pub pointer: u16,
        /// Whether the sixteen bytes it is known by read as they should.
        pub known_by: bool,
        pub writes: Vec<(u8, Vec<u8>)>,
    }

    impl MadeUp {
        pub fn named(name: &str, lights: u8) -> MadeUp {
            let mut made = MadeUp { known_by: true, ..MadeUp::default() };
            for (place, byte) in name.bytes().enumerate() {
                made.registers.insert(NAME + place as u16, byte);
            }
            made.registers.insert(CONFIG + 2, 99);
            made.registers.insert(CONFIG + 3, lights);
            made
        }
    }

    impl MadeUp {
        fn read(&mut self, command: u8, data: &mut [u8]) -> Result<(), i32> {
            data[0] = match command {
                0xA0..=0xAF if self.known_by => command - 0xA0,
                0x81 => self.registers.get(&self.pointer).copied().unwrap_or(0),
                _ => 0xFF,
            };
            Ok(())
        }
        fn write(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
            self.writes.push((command, data.to_vec()));
            match command {
                0x00 => self.pointer = u16::from_be_bytes([data[0], data[1]]),
                0x01 => {
                    self.registers.insert(self.pointer, data[0]);
                }
                _ => {}
            }
            Ok(())
        }
    }

    impl Wire for &mut MadeUp {
        fn read(&mut self, command: u8, data: &mut [u8]) -> Result<(), i32> {
            MadeUp::read(self, command, data)
        }
        fn write(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
            MadeUp::write(self, command, data)
        }
    }

    /// The same made-up controller, reached from more than one place.
    impl Wire for std::rc::Rc<std::cell::RefCell<MadeUp>> {
        fn read(&mut self, command: u8, data: &mut [u8]) -> Result<(), i32> {
            self.borrow_mut().read(command, data)
        }
        fn write(&mut self, command: u8, data: &[u8]) -> Result<(), i32> {
            self.borrow_mut().write(command, data)
        }
    }
}

#[cfg(test)]
pub(crate) const TEST_DIRECT: u16 = DIRECT;
#[cfg(test)]
pub(crate) const TEST_COLOURS: u16 = COLOURS;

#[cfg(test)]
mod tests {
    use super::made_up::MadeUp;
    use super::*;

    #[test]
    fn a_cards_controller_is_found_with_its_name_and_its_lights() {
        let mut made = MadeUp::named("AUMA0-E6K5-0107", 5);
        let found = Controller::find(&mut made).unwrap().expect("it is there");
        assert_eq!((found.name.as_str(), found.lights, found.config.len()), ("AUMA0-E6K5-0107", 5, 64));
    }

    #[test]
    fn nothing_is_written_where_no_controller_answers() {
        let mut made = MadeUp { known_by: false, ..MadeUp::default() };
        assert!(Controller::find(&mut made).unwrap().is_none());
        assert!(made.writes.is_empty(), "something was written to a wire with no known controller: {:?}", made.writes);
    }

    #[test]
    fn a_controller_of_a_family_breakerbox_doesnt_know_is_left_alone() {
        let mut made = MadeUp::named("LED-0116", 5);
        assert!(Controller::find(&mut made).unwrap().is_none());
        assert!(made.writes.iter().all(|(command, _)| *command == 0x00), "more than naming registers was written: {:?}", made.writes);
    }

    #[test]
    fn colours_go_in_as_red_blue_green_once_the_lights_are_taken() {
        let mut made = MadeUp::named("AUMA0-E6K5-0107", 2);
        let mut found = Controller::find(&mut made).unwrap().unwrap();
        found.take().unwrap();
        found.colours(&[[1, 2, 3], [4, 5, 6], [7, 8, 9]]).unwrap();
        drop(found);
        assert_eq!((made.registers[&DIRECT], made.registers[&APPLY]), (1, 1));
        let stored: Vec<u8> = (0..6).map(|place| made.registers[&(COLOURS + place)]).collect();
        assert_eq!(stored, [1, 3, 2, 4, 6, 5]);
        assert!(!made.registers.contains_key(&(COLOURS + 6)), "a color went to a light it doesn't have");
    }

    #[test]
    fn handing_back_turns_its_own_effect_on_again_and_nothing_is_ever_saved() {
        let mut made = MadeUp::named("AUMA0-E6K5-0107", 2);
        let mut found = Controller::find(&mut made).unwrap().unwrap();
        found.take().unwrap();
        found.colours(&[[255, 0, 0], [0, 255, 0]]).unwrap();
        found.give_back().unwrap();
        drop(found);
        assert_eq!(made.registers[&DIRECT], 0);
        // 0xAA to the apply register would write its lasting memory.
        let mut pointer = 0;
        for (command, data) in &made.writes {
            match command {
                0x00 => pointer = u16::from_be_bytes([data[0], data[1]]),
                _ => assert!(!(pointer == APPLY && data[0] == 0xAA), "the controller was told to save"),
            }
        }
    }
}
