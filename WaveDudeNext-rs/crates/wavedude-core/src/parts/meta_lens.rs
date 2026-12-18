use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

pub struct MetaLens;

const TAU: f64 = std::f64::consts::TAU;

pub(super) fn meta_params(extra: Vec<ParamDef>) -> Vec<ParamDef> {
    [
        vec![
            f("Length", 50.0, 1.0, DIM),
            f("Width", 500.0, 1.0, DIM),
            f("DesignFrequency", 50.0, 0.01, 255.0),
            f("Pitch", 4.0, 1.0, 1000.0),
            f("Height", 32.0, 1.0, DIM),
            f("PatternIndex", 2.0, MIN_INDEX, MAX_INDEX),
            f("RefractiveIndex", 1.5, MIN_INDEX, MAX_INDEX),
        ],
        extra,
        coating(),
    ]
    .concat()
}

pub(super) fn meta_prepare(p: &Part, ctx: &WaveContext, g: &mut Geometry) {
    g.wavelength = design_wavelength(ctx, p.num("DesignFrequency"));
    g.focal = p.num("FocalLength");
}

pub(super) fn meta_extent(p: &Part) -> f64 {
    (p.num("Length") + 2.0 * p.num("Height")).hypot(p.num("Width")) / 2.0 + 2.0
}

/// Width of the ridge of a cell, from the wanted phase there.
fn ridge(p: &Part, phase: f64) -> f64 {
    (0.1 + 0.8 * (phase / TAU).rem_euclid(1.0)) * p.num("Pitch")
}

pub(super) fn meta_body(s: &Prepared, u: f64, v: f64, phase: impl Fn(f64) -> f64) -> Option<Body> {
    let p = &s.part;
    let (l, hw, h) = (p.num("Length"), p.num("Width") / 2.0, p.num("Height"));
    if v.abs() > hw {
        return None;
    }
    // plate
    if u >= -l / 2.0 && u <= l / 2.0 {
        let d = (u + l / 2.0).min(l / 2.0 - u).min(hw - v.abs());
        return Some(s.solid(s.body_index(), d, if l / 2.0 - u < 0.5 { 1.0 } else { 0.0 }));
    }
    // ridges in front of the plate
    let x = -l / 2.0 - u;
    if x <= 0.0 || x > h {
        return None;
    }
    let pitch = p.num("Pitch");
    let vc = ((v / pitch).floor() + 0.5) * pitch;
    let width = ridge(p, phase(vc));
    let dv = (v - vc).abs();
    if dv > width / 2.0 {
        return None;
    }
    Some(Body::plain(p.num("PatternIndex"), (width / 2.0 - dv).min(h - x), 0.0))
}

pub(super) fn meta_outline(p: &Part, phase: impl Fn(f64) -> f64) -> Vec<Polyline> {
    let (l, w, h, pitch) = (p.num("Length"), p.num("Width"), p.num("Height"), p.num("Pitch"));
    let mut v = vec![centred_rect(l, w)];
    let first = (-w / 2.0 / pitch).floor() as i64;
    let last = (w / 2.0 / pitch).ceil() as i64;
    for c in first..last.min(first + 1000) {
        let vc = (c as f64 + 0.5) * pitch;
        let half = ridge(p, phase(vc)) / 2.0;
        let (a, b) = ((vc - half).max(-w / 2.0), (vc + half).min(w / 2.0));
        if b > a {
            v.push(rect(-l / 2.0 - h, a, -l / 2.0, b));
        }
    }
    v
}

fn phase(p: &Part, wavelength: f64, vc: f64) -> f64 {
    let f = p.num("FocalLength").max(1.0);
    let s = if p.flag("Diverging") { 1.0 } else { -1.0 };
    s * TAU / wavelength * ((vc * vc + f * f).sqrt() - f)
}

impl PartDef for MetaLens {
    fn element(&self) -> &'static str {
        "MetaLens"
    }
    fn stem(&self) -> &'static str {
        "Meta lens"
    }
    fn params(&self) -> Vec<ParamDef> {
        meta_params(vec![f("FocalLength", 600.0, 1.0, 100000.0), b("Diverging", false)])
    }
    fn prepare(&self, p: &Part, ctx: &WaveContext, g: &mut Geometry) {
        meta_prepare(p, ctx, g)
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        meta_extent(p)
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        meta_body(s, u, v, |vc| phase(&s.part, s.geom.wavelength, vc))
    }
    fn outline(&self, p: &Part, ctx: &WaveContext) -> Vec<Polyline> {
        let lam = design_wavelength(ctx, p.num("DesignFrequency"));
        meta_outline(p, |vc| phase(p, lam, vc))
    }
}
