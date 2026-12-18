use super::*;
use crate::model::part::{MAX_COATING, MAX_INDEX, MIN_INDEX};

pub struct XorGate;

pub(super) fn gate_params() -> Vec<ParamDef> {
    vec![
        f("DesignFrequency", 50.0, 0.01, 255.0),
        i("Coating", 6.0, 0.0, MAX_COATING),
        f("CoreIndex", 2.55, MIN_INDEX, MAX_INDEX),
        f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX),
        f("PortSpacing", 2.0, 0.5, 20.0),
        b("InputCoated", true),
        b("OutputCoated", true),
    ]
}

/// Simplified body: a core slab in cladding (the C# program draws the designed waveguide network; see the port notes).
pub(super) fn gate_body(s: &Prepared, u: f64, v: f64) -> Option<Body> {
    let (hl, hw) = (80.0, 20.0);
    let c = s.part.num("Coating");
    let (dl, dw) = (hl - u.abs(), hw - v.abs());
    if dl < 0.0 || dw < 0.0 {
        return None;
    }
    let d = dl.min(dw);
    let idx = if d < c { s.part.num("CladdingIndex") } else { s.part.num("CoreIndex") };
    Some(Body::plain(idx, (d - c).abs().min(d), if dl < dw { u.signum() } else { 0.0 }))
}

pub(super) fn gate_outline(p: &Part) -> Vec<Polyline> {
    let c = p.num("Coating").min(19.0);
    vec![centred_rect(160.0, 40.0), centred_rect(160.0 - 2.0 * c, 40.0 - 2.0 * c)]
}

impl PartDef for XorGate {
    fn element(&self) -> &'static str {
        "XorGate"
    }
    fn stem(&self) -> &'static str {
        "XOR gate"
    }
    fn params(&self) -> Vec<ParamDef> {
        gate_params()
    }
    fn extent(&self, _p: &Part, _g: &Geometry) -> f64 {
        90.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        gate_body(s, u, v)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        gate_outline(p)
    }
}
