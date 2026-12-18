use super::*;

pub struct Ellipse;

impl PartDef for Ellipse {
    fn element(&self) -> &'static str {
        "Ellipse"
    }
    fn params(&self) -> Vec<ParamDef> {
        [vec![f("Length", 60.0, 1.0, DIM), f("Width", 60.0, 1.0, DIM), b("Linked", false)], material(), coating()].concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        p.num("Length").hypot(p.num("Width")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let (a, b) = (s.part.num("Length") / 2.0, s.part.num("Width") / 2.0);
        let r2 = (u / a).powi(2) + (v / b).powi(2);
        if r2 > 1.0 {
            return None;
        }
        let r = r2.sqrt();
        let gx = u / (a * a);
        let gy = v / (b * b);
        let g = (gx * gx + gy * gy).sqrt();
        let (depth, nx) = if g < 1e-12 { (a.min(b), 0.0) } else { ((1.0 - r) * r / g, gx / g) };
        Some(s.solid(s.body_index(), depth.max(0.0), nx))
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        vec![ellipse(0.0, 0.0, p.num("Length") / 2.0, p.num("Width") / 2.0, 72)]
    }
}
