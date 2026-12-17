//! The GPU wave engine: the original's OpenCL kernels as WGSL compute shaders on wgpu (Metal, Vulkan, DX12).
//!
//! The device is shared: a head that renders with wgpu hands its device to [`GpuContext::from_parts`], so the
//! engine's buffers can be drawn from directly. [`GpuContext::new`] makes a device of its own for headless use.

mod context;
mod engine;
mod tables;

pub use context::GpuContext;
pub use engine::GpuEngine;
pub use tables::SceneTables;

use std::sync::Arc;
use wavedude_core::engine::{EngineBuilder, WaveEngine};
use wavedude_core::runs::RunSpec;

/// An engine builder that makes GPU engines on `ctx`, and CPU ones where the scene does not fit the card's
/// tables (more distinct materials than the compact maps hold).
pub fn gpu_builder(ctx: Arc<GpuContext>) -> EngineBuilder {
    Arc::new(move |spec: &RunSpec| -> Box<dyn WaveEngine> {
        match GpuEngine::new(ctx.clone(), &spec.scene, spec.options, spec.emitters.clone(), spec.track_intensity) {
            Ok(e) => Box::new(e),
            Err(why) => {
                log::warn!("GPU engine refused ({why}); using the CPU engine");
                spec.build_cpu_engine()
            }
        }
    })
}
