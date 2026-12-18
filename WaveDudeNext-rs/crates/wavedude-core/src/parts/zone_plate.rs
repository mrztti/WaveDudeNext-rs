use super::*;
use crate::model::part::MAX_COATING;

pub struct ZonePlate;

/// Radius where zone `k` begins: r_k = sqrt(k λ f + (k λ / 2)²).
fn zone_radius(k: f64, lam: f64, f: f64) -> f64 {
    (k * lam * f + (k * lam / 2.0).powi(2)).sqrt()
}

impl PartDef for ZonePlate {
    fn element(&self) -> &'static str {
        "ZonePlate"
    }
    fn stem(&self) -> &'static str {
        "Zone plate"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            f("Diameter", 800.0, 1.0, DIM),
            f("Thickness", 32.0, 1.0, DIM),
            f("DesignFrequency", 50.0, 0.01, 255.0),
            f("FocalLength", 600.0, 1.0, 100000.0),
            b("Inverse", false),
            b("Mount", false),
            f("MountWidth", 200.0, 1.0, DIM),
            cat(i("Coating", 0.0, 0.0, MAX_COATING), "Coating"),
        ]
    }
    fn prepare(&self, p: &Part, ctx: &WaveContext, g: &mut Geometry) {
        g.wavelength = design_wavelength(ctx, p.num("DesignFrequency"));
        g.focal = p.num("FocalLength");
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        let w = p.num("Diameter") / 2.0 + if p.flag("Mount") { p.num("MountWidth") / 2.0 } else { 0.0 };
        (p.num("Thickness") / 2.0).hypot(w)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let t = p.num("Thickness");
        if u.abs() > t / 2.0 {
            return None;
        }
        let hd = p.num("Diameter") / 2.0;
        let av = v.abs();
        let lam = s.geom.wavelength;
        let f = s.geom.focal.max(1.0);
        let mirror = |depth: f64| {
            let mut b = Body::plain(0.0, depth, 0.0);
            b.mirror = true;
            b
        };
        if av <= hd {
            let k = ((-f * lam + (f * f * lam * lam + lam * lam * av * av).max(0.0).sqrt()) / (lam * lam / 2.0)).floor().max(0.0);
            let (a, b) = (zone_radius(k, lam, f), zone_radius(k + 1.0, lam, f));
            let odd = (k as i64) % 2 == 1;
            if odd != p.flag("Inverse") {
                return Some(mirror((av - a).min(b - av).min(t / 2.0 - u.abs())));
            }
            return None;
        }
        let mw = p.num("MountWidth") / 2.0;
        if p.flag("Mount") && av <= hd + mw {
            return Some(mirror((av - hd).min(hd + mw - av)));
        }
        None
    }
    fn outline(&self, p: &Part, ctx: &WaveContext) -> Vec<Polyline> {
        let (t, hd) = (p.num("Thickness") / 2.0, p.num("Diameter") / 2.0);
        let lam = design_wavelength(ctx, p.num("DesignFrequency"));
        let f = p.num("FocalLength").max(1.0);
        let mut v = Vec::new();
        for k in 0..400 {
            let (a, b) = (zone_radius(k as f64, lam, f), zone_radius(k as f64 + 1.0, lam, f).min(hd));
            if a >= hd {
                break;
            }
            if (k % 2 == 1) != p.flag("Inverse") {
                v.push(rect(-t, a, t, b));
                v.push(rect(-t, -b, t, -a));
            }
        }
        if p.flag("Mount") {
            let mw = p.num("MountWidth") / 2.0;
            v.push(rect(-t, hd, t, hd + mw));
            v.push(rect(-t, -hd - mw, t, -hd));
        }
        v
    }
}
