//! The graphics card's lights, for the engine: NVIDIA's library and the
//! card's controller behind the engine's own words for them.

use crate::engine::Card;
use breakerbox_core::{CardLights, CardState};
use breakerbox_nvidia::keeper::{Keeper, Standing};
use breakerbox_nvidia::{ASUS, CardWire, Nvapi};
use std::sync::Arc;

/// The wire the lights' controller sits on, on ASUS built cards.
const WIRE: u8 = 1;
const ADDRESS: u8 = 0x67;

struct Real<F: FnMut() -> Option<CardWire> + Send>(Keeper<CardWire, F>);

impl<F: FnMut() -> Option<CardWire> + Send> Card for Real<F> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> CardLights {
        let status = self.0.round(wanted, held);
        CardLights {
            name: status.name,
            lights: status.lights.min(255) as u8,
            state: match status.standing {
                Standing::Off => CardState::Off,
                Standing::InCharge => CardState::InCharge,
                Standing::HeldBy(app) => CardState::HeldBy(app),
                Standing::NotFound => CardState::NotFound,
                Standing::Problem(number) => CardState::Problem(number),
            },
        }
    }
}

/// The card's lights, where NVIDIA's library is there to reach them by.
/// Loading the library says nothing to the card: that waits until its
/// lights are switched on.
pub fn open() -> Option<Box<dyn Card>> {
    let nvapi = Arc::new(Nvapi::load()?);
    let keeper = Keeper::new(move || {
        let card = nvapi.cards().into_iter().find(|card| card.builder() == ASUS)?;
        Some(CardWire { nvapi: nvapi.clone(), card, port: WIRE, address: ADDRESS })
    });
    // Sent from a thread of its own: the card's wire is slow, and a
    // moving effect asks many times a second.
    let mut real = Real(keeper);
    let first = CardLights { name: String::new(), lights: 0, state: CardState::Off };
    Some(Box::new(crate::behind::Behind::new(first, move |wanted, held| real.round(wanted, held))))
}
