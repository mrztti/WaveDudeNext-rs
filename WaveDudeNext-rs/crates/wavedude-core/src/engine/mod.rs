//! The wave engine: scene tables, emitters and the leapfrog simulator (CPU, rayon rows).

pub mod emitter;
pub mod scene;
pub mod sim;

pub use emitter::*;
pub use scene::*;
pub use sim::*;
