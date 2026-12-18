use super::meta_lens::{meta_body, meta_extent, meta_outline, meta_params, meta_prepare};
use super::*;

pub struct MetaAxicon;

fn phase(p: &Part, lam: f64, vc: f64) -> f64 {
    std::f64::consts::TAU / lam * vc.abs() * p.num("ConeAngle").to_radians().sin()
}

impl PartDef for MetaAxicon {
    fn element(&self) -> &'static str {
        "MetaAxicon"
    }
    fn stem(&self) -> &'static str {
        "Meta axicon"
    }
    fn params(&self) -> Vec<ParamDef> {
        meta_params(vec![f("ConeAngle", 10.0, 0.1, 60.0)])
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
