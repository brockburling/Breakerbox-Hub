//! The memory's lights, for the engine: PawnIO and the sticks behind the
//! engine's own words for them.

use crate::engine::Memory;
use breakerbox_core::{MemoryLights, MemoryState};
use breakerbox_memory::keeper::{Keeper, Standing};
use breakerbox_memory::pawnio::Piix4;

/// PawnIO's own signed module for AMD boards' SMBus, unchanged.
const MODULE: &[u8] = include_bytes!("../../../third_party/pawnio/modules/SmbusPIIX4.bin");

struct Real<F: FnMut() -> Result<Piix4, String> + Send>(Keeper<Piix4, F>);

impl<F: FnMut() -> Result<Piix4, String> + Send> Memory for Real<F> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> MemoryLights {
        let status = self.0.round(wanted, held);
        MemoryLights {
            sticks: status.sticks.min(255) as u8,
            state: match status.standing {
                Standing::Off => MemoryState::Off,
                Standing::InCharge => MemoryState::InCharge,
                Standing::HeldBy(app) => MemoryState::HeldBy(app),
                Standing::NotFound => MemoryState::NotFound,
                Standing::Problem(why) => MemoryState::Problem(why),
            },
        }
    }
}

/// The memory's lights. Nothing is opened until they are switched on:
/// PawnIO is reached only for the moment a color is sent.
pub fn open() -> Box<dyn Memory> {
    // Sent from a thread of its own, for the same reason as the card's.
    let mut real = Real(Keeper::new(|| Piix4::open(MODULE)));
    let first = MemoryLights { sticks: 0, state: MemoryState::Off };
    Box::new(crate::behind::Behind::new(first, move |wanted, held| real.round(wanted, held)))
}
