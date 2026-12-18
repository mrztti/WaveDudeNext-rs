use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};
use crate::model::FilterLayer;

/// A plate with a stack of thin layers in front.
pub struct InterferenceFilter;

fn stack(p: &Part) -> f64 {
    p.layers.iter().map(|l| l.thickness).sum()
}

impl PartDef for InterferenceFilter {
    fn element(&self) -> &'static str {
        "InterferenceFilter"
    }
    fn stem(&self) -> &'static str {
        "Interference filter"
    }
    fn params(&self) -> Vec<ParamDef> {
        [vec![f("Length", 50.0, 1.0, DIM), f("Width", 500.0, 1.0, DIM), f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX)], coating()].concat()
    }
    fn init(&self, p: &mut Part) {
        p.layers = vec![FilterLayer { thickness: 2.0, index: 1.5 }; 2];
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        (p.num("Length") + 2.0 * stack(p)).hypot(p.num("Width")) / 2.0 + 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let (l, hw) = (p.num("Length"), p.num("Width") / 2.0);
        if v.abs() > hw {
            return None;
        }
        // plate
        if u >= -l / 2.0 && u <= l / 2.0 {
            let d = (u + l / 2.0).min(l / 2.0 - u).min(hw - v.abs());
            let nx = if l / 2.0 - u < 0.5 { 1.0 } else { 0.0 };
            return Some(s.solid(s.body_index(), d, nx));
        }
        // layers in front, first one outermost
        let x = -l / 2.0 - u;
        if x > 0.0 && x <= stack(p) {
            let mut from_plate = 0.0;
            for layer in p.layers.iter().rev() {
                if x <= from_plate + layer.thickness {
                    let d = (x - from_plate).min(from_plate + layer.thickness - x).min(hw - v.abs());
                    return Some(Body::plain(layer.index, d, 0.0));
                }
                from_plate += layer.thickness;
            }
        }
        None
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (l, hw) = (p.num("Length"), p.num("Width") / 2.0);
        let mut v = vec![centred_rect(l, p.num("Width"))];
        let mut x = -l / 2.0;
        for layer in p.layers.iter().rev() {
            v.push(rect(x - layer.thickness, -hw, x, hw));
            x -= layer.thickness;
        }
        v
    }
}
