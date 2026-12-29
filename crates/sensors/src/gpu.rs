//! Graphics card temperatures, asked of the NVIDIA driver. No extra driver
//! is needed, and nothing is changed on the card.

use crate::Source;
use breakerbox_core::Reading;
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;

/// The NVIDIA cards in this PC.
pub struct Gpu {
    nvml: Nvml,
}

impl Gpu {
    /// `None` when the NVIDIA library can't be loaded or finds no card (a PC
    /// without one, or without its driver).
    pub fn open() -> Option<Gpu> {
        let nvml = Nvml::init().ok()?;
        (nvml.device_count().ok()? > 0).then_some(Gpu { nvml })
    }
}

impl Source for Gpu {
    fn read(&mut self) -> Vec<Reading> {
        let count = self.nvml.device_count().unwrap_or(0);
        let mut readings = Vec::new();
        for index in 0..count {
            let Ok(card) = self.nvml.device_by_index(index) else { continue };
            let Ok(celsius) = card.temperature(TemperatureSensor::Gpu) else { continue };
            let label = card.name().unwrap_or_else(|_| "Graphics card".to_string());
            readings.push(Reading { id: format!("gpu{index}"), label, celsius: celsius as f32 });
        }
        readings
    }
}
