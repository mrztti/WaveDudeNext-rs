use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

pub struct BraggReflector;

fn total(p: &Part) -> f64 {
    p.num("Pairs") * (p.num("Thickness1") + p.num("Thickness2"))
}

impl PartDef for BraggReflector {
    fn element(&self) -> &'static str {
        "BraggReflector"
    }
    fn stem(&self) -> &'static str {
        "Bragg reflector"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            i("Pairs", 10.0, 1.0, 1000.0),
            f("Thickness1", 10.0, 1.0, DIM),
            f("Thickness2", 10.0, 1.0, DIM),
            f("Index1", 1.5, MIN_INDEX, MAX_INDEX),
            f("Index2", 2.0, MIN_INDEX, MAX_INDEX),
            f("Width", 200.0, 1.0, DIM),
        ]
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        total(p).hypot(p.num("Width")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let n = |name: &str| s.part.num(name);
        let (t1, t2) = (n("Thickness1"), n("Thickness2"));
        let total = total(&s.part);
        let hw = n("Width") / 2.0;
        let x = u + total / 2.0;
        if x < 0.0 || x >= total || v.abs() > hw {
            return None;
        }
        let m = x % (t1 + t2);
        let (idx, edge) = if m < t1 { (n("Index1"), m.min(t1 - m)) } else { (n("Index2"), (m - t1).min(t1 + t2 - m)) };
        let d = edge.min(hw - v.abs()).min(x).min(total - x);
        let nx = if x < 0.5 { -1.0 } else if total - x < 0.5 { 1.0 } else { 0.0 };
        Some(Body::plain(idx, d, nx))
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (t, hw) = (total(p), p.num("Width") / 2.0);
        let mut v = vec![centred_rect(t, p.num("Width"))];
        let mut x = -t / 2.0;
        for _ in 0..(p.num("Pairs") as usize).min(200) {
            x += p.num("Thickness1");
            v.push(open(vec![(x, -hw), (x, hw)]));
            x += p.num("Thickness2");
            v.push(open(vec![(x, -hw), (x, hw)]));
        }
        v
    }
}
