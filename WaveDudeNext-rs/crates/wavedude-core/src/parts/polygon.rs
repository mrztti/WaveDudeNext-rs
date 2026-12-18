use super::*;

pub struct Polygon;

fn corners(p: &Part) -> Vec<(f64, f64)> {
    let sides = p.num("Sides") as usize;
    let r = p.num("Side") / (2.0 * (std::f64::consts::PI / sides as f64).sin());
    (0..sides)
        .map(|k| {
            let a = 2.0 * std::f64::consts::PI * k as f64 / sides as f64;
            (r * a.cos(), r * a.sin())
        })
        .collect()
}

impl PartDef for Polygon {
    fn element(&self) -> &'static str {
        "Polygon"
    }
    fn params(&self) -> Vec<ParamDef> {
        [vec![i("Sides", 6.0, 3.0, 64.0), f("Side", 60.0, 1.0, DIM)], material(), coating()].concat()
    }
    fn prepare(&self, p: &Part, _ctx: &WaveContext, g: &mut Geometry) {
        g.poly = corners(p);
    }
    fn extent(&self, _p: &Part, g: &Geometry) -> f64 {
        polygon_extent(&g.poly)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        polygon_body(s, u, v)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        vec![closed(corners(p))]
    }
}
