use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

pub struct GrinLens;

impl PartDef for GrinLens {
    fn element(&self) -> &'static str {
        "GrinLens"
    }
    fn stem(&self) -> &'static str {
        "GRIN lens"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![f("Length", 100.0, 1.0, DIM), f("Diameter", 100.0, 1.0, DIM), f("CentreIndex", 1.8, MIN_INDEX, MAX_INDEX), f("EdgeIndex", 1.5, MIN_INDEX, MAX_INDEX)],
            coating(),
        ]
        .concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        p.num("Length").hypot(p.num("Diameter")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let n = |name: &str| s.part.num(name);
        let (hl, hd) = (n("Length") / 2.0, n("Diameter") / 2.0);
        let (dl, dw) = (hl - u.abs(), hd - v.abs());
        if dl < 0.0 || dw < 0.0 {
            return None;
        }
        let f = (v / hd).powi(2);
        let idx = n("CentreIndex") + (n("EdgeIndex") - n("CentreIndex")) * f;
        let nx = if dl < dw { u.signum() } else { 0.0 };
        let mut b = Body::plain(idx, dl.min(dw).max(0.0), nx);
        b.coat = true;
        Some(b)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let l = p.num("Length");
        vec![centred_rect(l, p.num("Diameter")), open(vec![(-l / 2.0, 0.0), (l / 2.0, 0.0)])]
    }
}
