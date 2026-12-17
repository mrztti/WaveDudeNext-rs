//! Source drives for engines that apply their sources elsewhere than on the host (the GPU engine).
//!
//! The host evaluates every source's value for a step in double precision, exactly as the CPU engine does, and
//! the device only blends the values into the field. A cell hit by several sources receives them one after the
//! other in the original order (image sources first, then emitters), which [`SourceTable`] guarantees without
//! any ordering between threads: each device thread owns one cell and walks that cell's entries.

use super::emitter::{Emitter, EmitterState};
use super::scene::SceneData;
use std::collections::HashMap;

/// Set on a table entry whose drive is added to the field rather than blended in.
pub const ADDITIVE: u32 = 0x8000_0000;
/// A drive value at or above this means "this source does nothing at this step" (a detached emitter).
/// A finite sentinel, because fast-math shaders may not honour NaN.
pub const SKIP_DRIVE: f32 = 3.0e38;
/// Number of image levels in the drive vector (levels 1..=255 are used, slot 0 is spare).
pub const LEVEL_SLOTS: usize = 256;

/// Evaluates the per-step drive vector: 256 image level values, then one value per emitter.
pub struct SourceDriver {
    emitters: Vec<Emitter>,
    states: Vec<EmitterState>,
    levels_used: [bool; 256],
    has_image: bool,
    image_scale: f64,
    freq_scale: f64,
}

impl SourceDriver {
    pub fn new(scene: &SceneData, emitters: Vec<Emitter>, freq_scale: f64) -> SourceDriver {
        let mut levels_used = [false; 256];
        for s in scene.image_sources() {
            levels_used[s.level as usize] = true;
        }
        let states = emitters.iter().map(|e| e.initial_state()).collect();
        SourceDriver {
            emitters,
            states,
            levels_used,
            has_image: !scene.image_sources().is_empty(),
            image_scale: scene.image_scale,
            freq_scale,
        }
    }

    /// Length of the vector [`fill`](Self::fill) writes.
    pub fn len(&self) -> usize {
        LEVEL_SLOTS + self.emitters.len()
    }
    pub fn emitters(&self) -> &[Emitter] {
        &self.emitters
    }
    pub fn levels_used(&self) -> &[bool; 256] {
        &self.levels_used
    }
    pub fn reset(&mut self) {
        self.states = self.emitters.iter().map(|e| e.initial_state()).collect();
    }

    /// Writes the drives of step `t` (the number of steps already made) into `out`, which is `len()` long.
    pub fn fill(&mut self, t: f64, out: &mut [f32]) {
        out[..LEVEL_SLOTS].fill(0.0);
        if self.has_image {
            for level in 1..LEVEL_SLOTS {
                if self.levels_used[level] {
                    let f = level as f64 / 255.0 * 0.5 * self.freq_scale;
                    out[level] = ((f * t).sin() * self.image_scale) as f32;
                }
            }
        }
        for (i, (e, st)) in self.emitters.iter().zip(self.states.iter_mut()).enumerate() {
            out[LEVEL_SLOTS + i] = e.drive(st, t, self.freq_scale).unwrap_or(SKIP_DRIVE);
        }
    }
}

/// The cells that carry sources, each with the drive slots that apply to it in order (compressed rows).
#[derive(Clone, Debug, Default)]
pub struct SourceTable {
    /// Padded-grid index of each distinct source cell.
    pub cells: Vec<u32>,
    /// `cells.len() + 1` offsets into `entries`.
    pub starts: Vec<u32>,
    /// Slots of the drive vector, cell by cell, in application order.
    pub entries: Vec<u32>,
}

impl SourceTable {
    pub fn build(scene: &SceneData, emitters: &[Emitter]) -> SourceTable {
        let mut order: Vec<u32> = Vec::new();
        let mut per_cell: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut add = |cell: usize, slot: usize| {
            let c = cell as u32;
            per_cell.entry(c).or_insert_with(|| {
                order.push(c);
                Vec::new()
            }).push(slot as u32);
        };
        for s in scene.image_sources() {
            add(scene.index(s.x as i32, s.y as i32), s.level as usize);
        }
        for (i, e) in emitters.iter().enumerate() {
            let flag = if e.additive { ADDITIVE } else { 0 };
            add(scene.index(e.x as i32, e.y as i32), (LEVEL_SLOTS + i) | flag as usize);
        }
        let mut t = SourceTable::default();
        t.starts.push(0);
        for c in order {
            t.cells.push(c);
            t.entries.extend_from_slice(&per_cell[&c]);
            t.starts.push(t.entries.len() as u32);
        }
        t
    }
}
