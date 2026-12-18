use super::*;

pub struct Triangle;

fn corners(p: &Part) -> Vec<(f64, f64)> {
    let base = p.num("Base");
    let (a, b) = (p.num("AngleA").to_radians(), p.num("AngleB").to_radians());
    let (h, d1) = match p.num("Type") as i32 {
        0 => (base * 3f64.sqrt() / 2.0, base / 2.0),
        1 => (base / 2.0 * a.tan(), base / 2.0),
        _ => {
            let h = base / (1.0 / a.tan() + 1.0 / b.tan());
            (h, h / a.tan())
        }
    };
    let pts = [(0.0, -base / 2.0), (0.0, base / 2.0), (h, -base / 2.0 + d1)];
    let cx = (pts[0].0 + pts[1].0 + pts[2].0) / 3.0;
    let cy = (pts[0].1 + pts[1].1 + pts[2].1) / 3.0;
    pts.iter().map(|&(x, y)| (x - cx, y - cy)).collect()
}

impl PartDef for Triangle {
    fn element(&self) -> &'static str {
        "Triangle"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![f("Base", 60.0, 1.0, DIM), e("Type", &["Equilateral", "Isosceles", "Scalene"], 0), f("AngleA", 60.0, 1.0, 178.0), f("AngleB", 60.0, 1.0, 178.0)],
            material(),
            coating(),
        ]
        .concat()
    }
    /// A scalene triangle's apex leans towards the other end of its base.
    fn mirror(&self, p: &mut Part) {
        let (a, b) = (p.num("AngleA"), p.num("AngleB"));
        p.set_num("AngleA", b);
        p.set_num("AngleB", a);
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
