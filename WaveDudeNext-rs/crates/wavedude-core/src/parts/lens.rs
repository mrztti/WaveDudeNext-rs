use super::*;

pub struct Lens;

/// The two surfaces of a (possibly zoned) lens at distance `v` from the axis: (front x', back x').
fn surfaces(p: &Part, zones: usize, v: f64) -> (f64, f64) {
    let (d, r1, r2, t) = (p.num("Diameter"), p.num("R1"), p.num("R2"), p.num("Thickness"));
    let hd = d / 2.0;
    let zoned = |r: f64| -> f64 {
        if zones <= 1 {
            return sag(v, r);
        }
        let av = v.abs();
        let lo = if p.num("Division") < 0.5 {
            let w = hd / zones as f64;
            (av / w).floor().min(zones as f64 - 1.0) * w
        } else {
            // equal depth: zone boundaries where the sag passes multiples of max/zones
            let max = sag(hd, r).abs().max(1e-9);
            let step = max / zones as f64;
            let k = (sag(av, r).abs() / step).floor().min(zones as f64 - 1.0);
            // radius where |sag| = k*step
            let target = k * step;
            let rr = r.abs();
            if rr < 1e-9 {
                0.0
            } else {
                (rr * rr - (rr - target).powi(2)).max(0.0).sqrt()
            }
        };
        sag(v, r) - sag(lo, r)
    };
    (-t / 2.0 + zoned(r1), t / 2.0 + zoned(r2))
}

pub(super) fn body_of(s: &Prepared, zones: usize, u: f64, v: f64) -> Option<Body> {
    let hd = s.part.num("Diameter") / 2.0;
    if v.abs() > hd {
        return None;
    }
    let (xf, xb) = surfaces(&s.part, zones, v);
    if u < xf || u > xb {
        return None;
    }
    let (df, db, ds) = (u - xf, xb - u, hd - v.abs());
    let depth = df.min(db).min(ds);
    let nx = if ds < df && ds < db {
        0.0
    } else if df < db {
        -1.0
    } else {
        1.0
    };
    Some(s.solid(s.body_index(), depth, nx))
}

pub(super) fn extent_of(p: &Part) -> f64 {
    let hd = p.num("Diameter") / 2.0;
    let bulge = sag(hd, p.num("R1")).abs().max(sag(hd, p.num("R2")).abs());
    p.num("Diameter").hypot(p.num("Thickness") + 2.0 * bulge) / 2.0 + 2.0
}

pub(super) fn outline_of(p: &Part, zones: usize) -> Vec<Polyline> {
    let hd = p.num("Diameter") / 2.0;
    let n = 200;
    let at = |k: usize| -hd + 2.0 * hd * k as f64 / n as f64;
    let mut pts: Vec<(f64, f64)> = (0..=n).map(|k| (surfaces(p, zones, at(k)).0, at(k))).collect();
    pts.extend((0..=n).rev().map(|k| (surfaces(p, zones, at(k)).1, at(k))));
    vec![closed(pts)]
}

impl PartDef for Lens {
    fn element(&self) -> &'static str {
        "Lens"
    }
    fn params(&self) -> Vec<ParamDef> {
        [
            vec![f("Diameter", 200.0, 1.0, DIM), f("R1", 300.0, -100000.0, 100000.0), f("R2", -300.0, -100000.0, 100000.0), f("Thickness", 40.0, 0.0, DIM)],
            material(),
            coating(),
        ]
        .concat()
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        extent_of(p)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        body_of(s, 1, u, v)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        outline_of(p, 1)
    }
}
