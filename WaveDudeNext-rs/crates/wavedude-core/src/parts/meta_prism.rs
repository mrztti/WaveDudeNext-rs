use super::meta_lens::{meta_body, meta_extent, meta_outline, meta_params, meta_prepare};
use super::*;

pub struct MetaPrism;

fn phase(p: &Part, lam: f64, vc: f64) -> f64 {
    std::f64::consts::TAU / lam * vc * p.num("Deflection").to_radians().sin()
}

impl PartDef for MetaPrism {
    fn element(&self) -> &'static str {
        "MetaPrism"
    }
    fn stem(&self) -> &'static str {
        "Meta prism"
    }
    fn params(&self) -> Vec<ParamDef> {
        meta_params(vec![f("Deflection", 10.0, -60.0, 60.0)])
    }
    fn mirror(&self, p: &mut Part) {
        let d = p.num("Deflection");
        p.set_num("Deflection", -d);
    }
    fn prepare(&self, p: &Part, ctx: &WaveContext, g: &mut Geometry) {
        meta_prepare(p, ctx, g)
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        meta_extent(p)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        meta_body(s, u, v, |vc| phase(&s.part, s.geom.wavelength, vc))
    }
    fn outline(&self, p: &Part, ctx: &WaveContext) -> Vec<Polyline> {
        let lam = design_wavelength(ctx, p.num("DesignFrequency"));
        meta_outline(p, |vc| phase(p, lam, vc))
    }
}
