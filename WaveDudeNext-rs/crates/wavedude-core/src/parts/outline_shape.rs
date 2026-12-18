use super::*;
use crate::model::PartPoint;

/// A free polygon through the part's points.
pub struct Outline;

impl PartDef for Outline {
    fn element(&self) -> &'static str {
        "Outline"
    }
    fn params(&self) -> Vec<ParamDef> {
        [material(), coating()].concat()
    }
    fn init(&self, p: &mut Part) {
        p.points = vec![PartPoint { x: -40.0, y: -30.0 }, PartPoint { x: 40.0, y: -30.0 }, PartPoint { x: 0.0, y: 40.0 }];
    }
    fn mirror(&self, p: &mut Part) {
        for q in &mut p.points {
            q.y = -q.y;
        }
    }
    fn prepare(&self, p: &Part, _ctx: &WaveContext, g: &mut Geometry) {
        g.poly = p.points.iter().map(|q| (q.x, q.y)).collect();
    }
    fn extent(&self, _p: &Part, g: &Geometry) -> f64 {
        polygon_extent(&g.poly)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        polygon_body(s, u, v)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        vec![closed(p.points.iter().map(|q| (q.x, q.y)).collect())]
    }
}
