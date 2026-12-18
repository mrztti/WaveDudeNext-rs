//! The painter's view of the parts. The geometry of each kind is in [`crate::parts`].

use crate::model::Simulation;
pub use crate::parts::{clamp_index, fiber_path, Material, Prepared};

/// Wave parameters the painter needs to turn design frequencies into wavelengths.
#[derive(Clone, Copy, Debug)]
pub struct WaveContext {
    pub wave_speed: f64,
    pub source_frequency_scale: f64,
}

impl Default for WaveContext {
    fn default() -> Self {
        WaveContext { wave_speed: 1.0, source_frequency_scale: 2.0 }
    }
}

impl WaveContext {
    pub fn wavelength(&self, level: f64) -> f64 {
        let w = Simulation::wavelength(level, self.wave_speed, self.source_frequency_scale);
        if w.is_finite() && w > 0.0 {
            w
        } else {
            16.0
        }
    }
}
