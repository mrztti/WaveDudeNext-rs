use super::lens::{body_of, extent_of, outline_of};
use super::*;

pub struct FresnelLens;

impl PartDef for FresnelLens {
    fn element(&self) -> &'static str {
        "FresnelLens"
    }
    fn stem(&self) -> &'static str {
        "Fresnel lens"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![
                f("Diameter", 500.0, 1.0, DIM),
                f("R1", 1500.0, -100000.0, 100000.0),
                f("R2", -1500.0, -100000.0, 100000.0),
                f("Thickness", 20.0, 0.0, DIM),
                i("Zones", 4.0, 1.0, 100.0),
                e("Division", &["EqualWidth", "EqualDepth"], 0),
            ],
            material(),
            coating(),
        ]
        .concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        extent_of(p)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        body_of(s, s.part.num("Zones") as usize, u, v)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        outline_of(p, p.num("Zones") as usize)
    }
}
