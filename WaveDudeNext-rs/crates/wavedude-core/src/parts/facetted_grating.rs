use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

pub struct FacettedGrating;

fn front(p: &Part, v: f64) -> f64 {
    let a = p.num("Amplitude");
    let frac = (v / p.num("Pitch")).rem_euclid(1.0);
    let h = match p.num("Pattern") as i32 {
        0 => a * frac,
        1 => {
            if frac < 0.5 {
                a
            } else {
                0.0
            }
        }
        _ => a / 2.0 * (1.0 + (2.0 * std::f64::consts::PI * frac).sin()),
    };
    -p.num("Length") / 2.0 + h
}

impl PartDef for FacettedGrating {
    fn element(&self) -> &'static str {
        "FacettedGrating"
    }
    fn stem(&self) -> &'static str {
        "Facetted grating"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![
                f("Length", 50.0, 1.0, DIM),
                f("Width", 500.0, 1.0, DIM),
                f("Pitch", 32.0, 2.0, DIM),
                f("Amplitude", 4.0, 0.0, 1000.0),
                e("Pattern", &["Sawtooth", "SquareWave", "Sinusoidal"], 0),
                b("Mirror", true),
                f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX),
            ],
            coating(),
        ]
        .concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        (p.num("Length") + p.num("Amplitude") + 4.0).hypot(p.num("Width")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let (l, hw) = (s.part.num("Length"), s.part.num("Width") / 2.0);
        if v.abs() > hw {
            return None;
        }
        let xf = front(&s.part, v);
        let xb = l / 2.0;
        if u < xf || u > xb {
            return None;
        }
        let d = (u - xf).min(xb - u).min(hw - v.abs());
        let nx = if u - xf < xb - u { -1.0 } else { 1.0 };
        Some(s.solid(s.body_index(), d, nx))
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (xb, w) = (p.num("Length") / 2.0, p.num("Width"));
        let n = (w as usize).clamp(32, 2000);
        let mut pts: Vec<(f64, f64)> = (0..=n).map(|k| -w / 2.0 + w * k as f64 / n as f64).map(|v| (front(p, v), v)).collect();
        pts.push((xb, w / 2.0));
        pts.push((xb, -w / 2.0));
        vec![closed(pts)]
    }
}
