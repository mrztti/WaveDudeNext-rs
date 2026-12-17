//! The scene as the card holds it: compact material maps (a byte index into the table of distinct c² values,
//! a 16-bit index into the table of damping values), as the original does to save memory bandwidth.

use std::collections::HashMap;
use wavedude_core::engine::{sub_step_damping, SceneData};

pub struct SceneTables {
    /// One byte per cell, four to a word.
    pub c2_index: Vec<u32>,
    /// One 16-bit index per cell, two to a word.
    pub damp_index: Vec<u32>,
    /// The c² table followed by the per-sub-step damping table.
    pub tables: Vec<f32>,
    /// Offset of the damping table in `tables`.
    pub damp_offset: u32,
}

impl SceneTables {
    pub fn new(scene: &SceneData, sub: u32) -> Result<SceneTables, String> {
        let n = scene.c2.len();
        let mut c2_tab: Vec<f32> = Vec::new();
        let mut c2_map: HashMap<u32, u32> = HashMap::new();
        let mut c2_bytes = vec![0u8; n.next_multiple_of(4)];
        for (i, &v) in scene.c2.iter().enumerate() {
            let k = *c2_map.entry(v.to_bits()).or_insert_with(|| {
                c2_tab.push(v);
                c2_tab.len() as u32 - 1
            });
            if k > 255 {
                return Err(format!("more than 256 distinct c² values"));
            }
            c2_bytes[i] = k as u8;
        }
        let mut d_tab: Vec<f32> = Vec::new();
        let mut d_map: HashMap<u32, u32> = HashMap::new();
        let mut d_halves = vec![0u16; n.next_multiple_of(2)];
        for (i, &v) in scene.damp.iter().enumerate() {
            let k = *d_map.entry(v.to_bits()).or_insert_with(|| {
                d_tab.push(sub_step_damping(v, sub));
                d_tab.len() as u32 - 1
            });
            if k > 65535 {
                return Err("more than 65536 distinct damping values".into());
            }
            d_halves[i] = k as u16;
        }
        let damp_offset = c2_tab.len() as u32;
        let mut tables = c2_tab;
        tables.extend_from_slice(&d_tab);
        let c2_index = c2_bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let damp_index = d_halves.chunks_exact(2).map(|h| h[0] as u32 | (h[1] as u32) << 16).collect();
        Ok(SceneTables { c2_index, damp_index, tables, damp_offset })
    }
}
