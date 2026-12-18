use super::*;

/// Damping that grows from nothing at the entrance (-x') to full strength at the far end, fading in at the sides.
pub struct Absorber;

impl PartDef for Absorber {
    fn element(&self) -> &'static str {
        "Absorber"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            f("Length", 120.0, 1.0, DIM),
            f("Width", 60.0, 1.0, DIM),
            cat(i("Strength", 128.0, 0.0, 255.0), "Material"),
            cat(f("Ramp", 2.0, 0.5, 6.0), "Material"),
        ]
    }
    fn keeps_index(&self) -> bool {
        true
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        p.num("Length").hypot(p.num("Width")) / 2.0 + 1.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let (l, w) = (p.num("Length"), p.num("Width"));
        let (dl, dw) = (l / 2.0 - u.abs(), w / 2.0 - v.abs());
        if dl < 0.0 || dw < 0.0 {
            return None;
        }
        let along = ((u + l / 2.0) / l).clamp(0.0, 1.0);
        let side = (dw / 6.0).clamp(0.0, 1.0);
        let mut b = Body::plain(1.0, dl.min(dw), 0.0);
        b.absorb = p.num("Strength") * along.powf(p.num("Ramp")) * side;
        Some(b)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (l, w) = (p.num("Length"), p.num("Width"));
        // the diagonals tell an absorber from a block of glass
        vec![centred_rect(l, w), open(vec![(-l / 2.0, -w / 2.0), (l / 2.0, w / 2.0)]), open(vec![(-l / 2.0, w / 2.0), (l / 2.0, -w / 2.0)])]
    }
}
