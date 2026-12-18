//! The optical parts. One file per kind, each implementing [`PartDef`]: everything the program needs to know about a
//! kind (parameters, material geometry, outline, ports) lives in that file. To add a kind: add the file, a variant of
//! [`PartKind`](crate::model::PartKind) and one line in [`def`].

mod common;

mod absorber;
mod amplifier;
mod and_gate;
mod bragg_reflector;
mod diffuser;
mod ellipse;
mod facetted_grating;
mod fiber;
mod fresnel_lens;
mod grin_lens;
mod interference_filter;
mod kerr_ring;
mod lens;
mod meta_axicon;
mod meta_lens;
mod meta_prism;
mod or_gate;
mod outline_shape;
mod polygon;
mod rectangle;
mod simple_grating;
mod triangle;
mod xor_gate;
mod zone_plate;

pub use common::*;
pub use fiber::fiber_path;

use crate::model::{Part, PartKind};
use crate::paint::WaveContext;

/// A line of an outline, in the part's frame.
#[derive(Clone, Debug)]
pub struct Polyline {
    pub points: Vec<(f64, f64)>,
    pub closed: bool,
}

/// A place where a waveguide can be joined on: position and the direction pointing out of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// Degrees, clockwise on the screen from pointing right.
    pub angle: f64,
}

impl Port {
    pub fn new(name: impl Into<String>, x: f64, y: f64, angle: f64) -> Port {
        Port { name: name.into(), x, y, angle }
    }
    pub fn direction(&self) -> (f64, f64) {
        let (s, c) = self.angle.to_radians().sin_cos();
        (c, s)
    }
}

/// What a part kind is. Coordinates are in the part's frame: x' forward, y' sideways, origin at the part's position.
pub trait PartDef: Sync {
    /// XML element name.
    fn element(&self) -> &'static str;
    /// Stem of a new part's name.
    fn stem(&self) -> &'static str {
        self.element()
    }
    fn params(&self) -> Vec<ParamDef>;
    /// Gives a new part its default points, nodes or layers.
    fn init(&self, _p: &mut Part) {}
    /// Mirrors what is not symmetric about the part's own x' axis.
    fn mirror(&self, _p: &mut Part) {}
    /// Fills the caches `body` reads.
    fn prepare(&self, _p: &Part, _ctx: &WaveContext, _g: &mut Geometry) {}
    /// Radius around the position outside which the part is not.
    fn extent(&self, p: &Part, g: &Geometry) -> f64;
    /// The material at (u, v), if the part is there.
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body>;
    /// How far outside the footprint a point certainly is (0 when it may be at an edge).
    fn outside_distance(&self, _s: &Prepared, _u: f64, _v: f64) -> f64 {
        0.0
    }
    /// The edges to draw in the design view.
    fn outline(&self, p: &Part, ctx: &WaveContext) -> Vec<Polyline>;
    /// Where waveguides can be joined on.
    fn ports(&self, _p: &Part) -> Vec<Port> {
        Vec::new()
    }
    /// The part only adds damping and leaves the index underneath as it is.
    fn keeps_index(&self) -> bool {
        false
    }
    /// The part applies its `Absorption` itself rather than by the common ramp from its edges.
    fn own_absorption(&self) -> bool {
        false
    }
    /// The part needs the nonlinear plane.
    fn needs_kerr(&self, _p: &Part) -> bool {
        false
    }
    /// The part amplifies: it paints into the gain plane.
    fn amplifies(&self, _p: &Part) -> bool {
        false
    }
}

/// The definition of a kind.
pub fn def(kind: PartKind) -> &'static dyn PartDef {
    use PartKind::*;
    match kind {
        Lens => &lens::Lens,
        Polygon => &polygon::Polygon,
        Rectangle => &rectangle::Rectangle,
        Ellipse => &ellipse::Ellipse,
        Triangle => &triangle::Triangle,
        Outline => &outline_shape::Outline,
        Fiber => &fiber::Fiber,
        BraggReflector => &bragg_reflector::BraggReflector,
        GrinLens => &grin_lens::GrinLens,
        XorGate => &xor_gate::XorGate,
        AndGate => &and_gate::AndGate,
        OrGate => &or_gate::OrGate,
        ZonePlate => &zone_plate::ZonePlate,
        Diffuser => &diffuser::Diffuser,
        InterferenceFilter => &interference_filter::InterferenceFilter,
        SimpleGrating => &simple_grating::SimpleGrating,
        FacettedGrating => &facetted_grating::FacettedGrating,
        MetaLens => &meta_lens::MetaLens,
        MetaPrism => &meta_prism::MetaPrism,
        MetaAxicon => &meta_axicon::MetaAxicon,
        FresnelLens => &fresnel_lens::FresnelLens,
        Absorber => &absorber::Absorber,
        Amplifier => &amplifier::Amplifier,
        KerrRing => &kerr_ring::KerrRing,
    }
}
