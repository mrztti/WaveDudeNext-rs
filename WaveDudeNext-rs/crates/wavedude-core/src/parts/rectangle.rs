use super::*;

pub struct Rectangle;

impl PartDef for Rectangle {
    fn element(&self) -> &'static str {
        "Rectangle"
    }
    fn params(&self) -> Vec<ParamDef> {
        [vec![f("Length", 60.0, 1.0, DIM), f("Width", 60.0, 1.0, DIM), b("Linked", false)], material(), coating()].concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        p.num("Length").hypot(p.num("Width")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let (hl, hw) = (s.part.num("Length") / 2.0, s.part.num("Width") / 2.0);
        let (dl, dw) = (hl - u.abs(), hw - v.abs());
        if dl < 0.0 || dw < 0.0 {
            return None;
        }
        let nx = if dl < dw { u.signum() } else { 0.0 };
        Some(s.solid(s.body_index(), dl.min(dw), nx))
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        vec![centred_rect(p.num("Length"), p.num("Width"))]
    }
}
