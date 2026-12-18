use super::*;
use crate::pcg32::{stable_hash, Pcg32};

/// A plate with a randomly rippled front face.
pub struct Diffuser;

/// (wavelength, phase) of the ripples, from the project's seed and the part's name.
fn ripples(p: &Part) -> Vec<(f64, f64)> {
    let cw = p.num("CenterWavelength");
    let sigma = p.num("Sigma");
    let mut rng = Pcg32::new(p.seed as u32 as u64, (stable_hash(&p.name) ^ 0x44494646) as u64);
    (0..32)
        .map(|_| {
            let l = (cw + (rng.next_f64() * 2.0 - 1.0) * sigma).max(2.0);
            (l, rng.next_f64() * 2.0 * std::f64::consts::PI)
        })
        .collect()
}

fn front(p: &Part, ripples: &[(f64, f64)], v: f64) -> f64 {
    let h: f64 = ripples.iter().map(|&(lam, ph)| (2.0 * std::f64::consts::PI * v / lam + ph).cos()).sum();
    -p.num("Length") / 2.0 + h * p.num("Amplitude") * (2.0 / ripples.len() as f64).sqrt()
}

impl PartDef for Diffuser {
    fn element(&self) -> &'static str {
        "Diffuser"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![f("Length", 50.0, 1.0, DIM), f("Width", 500.0, 1.0, DIM), f("CenterWavelength", 16.0, 2.0, 1000.0), f("Amplitude", 1.0, 0.0, 100.0), f("Sigma", 6.0, 0.5, 200.0)],
            material(),
            coating(),
        ]
        .concat()
    }
    fn prepare(&self, p: &Part, _ctx: &WaveContext, g: &mut Geometry) {
        g.ripples = ripples(p);
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        (p.num("Length") + p.num("Amplitude") + 4.0).hypot(p.num("Width")) / 2.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let (l, hw) = (s.part.num("Length"), s.part.num("Width") / 2.0);
        if v.abs() > hw {
            return None;
        }
        let xf = front(&s.part, &s.geom.ripples, v);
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
        let r = ripples(p);
        let n = (w as usize / 2).clamp(32, 1000);
        let mut pts: Vec<(f64, f64)> = (0..=n).map(|k| -w / 2.0 + w * k as f64 / n as f64).map(|v| (front(p, &r, v), v)).collect();
        pts.push((xb, w / 2.0));
        pts.push((xb, -w / 2.0));
        vec![closed(pts)]
    }
}
