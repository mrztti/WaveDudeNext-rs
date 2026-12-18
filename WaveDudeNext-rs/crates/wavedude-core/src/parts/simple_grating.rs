use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

/// A lattice of round dots.
pub struct SimpleGrating;

impl PartDef for SimpleGrating {
    fn element(&self) -> &'static str {
        "SimpleGrating"
    }
    fn stem(&self) -> &'static str {
        "Simple grating"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            i("Columns", 1.0, 1.0, 1000.0),
            i("Rows", 31.0, 1.0, 5000.0),
            f("ColumnSpacing", 16.0, 1.0, DIM),
            f("RowSpacing", 16.0, 1.0, DIM),
            f("Diameter", 2.0, 1.0, DIM),
            b("Mirror", true),
            f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX),
        ]
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        let w = (p.num("Columns") - 1.0) * p.num("ColumnSpacing");
        let h = (p.num("Rows") - 1.0) * p.num("RowSpacing");
        (w.hypot(h) + p.num("Diameter")) / 2.0 + 1.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let n = |name: &str| s.part.num(name);
        let (cols, rows) = (n("Columns") as i32, n("Rows") as i32);
        let (sx, sy) = (n("ColumnSpacing"), n("RowSpacing"));
        let r = n("Diameter") / 2.0;
        let ox = u + (cols - 1) as f64 * sx / 2.0;
        let oy = v + (rows - 1) as f64 * sy / 2.0;
        let ci = (ox / sx).round().clamp(0.0, (cols - 1) as f64);
        let ri = (oy / sy).round().clamp(0.0, (rows - 1) as f64);
        let (dx, dy) = (ox - ci * sx, oy - ri * sy);
        let d = (dx * dx + dy * dy).sqrt();
        if d > r {
            return None;
        }
        let nx = if d > 1e-9 { dx / d } else { 0.0 };
        Some(Body::plain(s.body_index(), r - d, nx))
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (cols, rows) = (p.num("Columns") as usize, p.num("Rows") as usize);
        let (sx, sy, r) = (p.num("ColumnSpacing"), p.num("RowSpacing"), p.num("Diameter") / 2.0);
        let (ox, oy) = ((cols - 1) as f64 * sx / 2.0, (rows - 1) as f64 * sy / 2.0);
        (0..rows)
            .flat_map(|j| (0..cols).map(move |i| (i, j)))
            .take(1500)
            .map(|(i, j)| ellipse(i as f64 * sx - ox, j as f64 * sy - oy, r, r, 8))
            .collect()
    }
}
