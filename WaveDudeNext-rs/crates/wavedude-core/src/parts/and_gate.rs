use super::xor_gate::{gate_body, gate_outline, gate_params};
use super::*;

pub struct AndGate;

impl PartDef for AndGate {
    fn element(&self) -> &'static str {
        "AndGate"
    }
    fn stem(&self) -> &'static str {
        "AND gate"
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
