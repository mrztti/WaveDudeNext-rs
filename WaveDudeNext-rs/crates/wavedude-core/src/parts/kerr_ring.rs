use super::*;
use crate::model::part::{MAX_INDEX, MIN_INDEX};

/// A ring waveguide between one or two straight bus waveguides running along x'.
pub struct KerrRing;

/// Distance of the bus centre lines from the ring's centre.
fn bus_offset(p: &Part) -> f64 {
    p.num("Radius") + p.num("CoreWidth") + p.num("Gap")
}

impl PartDef for KerrRing {
    fn element(&self) -> &'static str {
        "KerrRing"
    }
    fn stem(&self) -> &'static str {
        "Kerr ring"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            f("Radius", 60.0, 5.0, DIM),
            f("CoreWidth", 8.0, 1.0, 500.0),
            f("CladdingThickness", 6.0, 0.0, 500.0),
            f("Gap", 1.0, 0.0, 500.0),
            f("BusLength", 260.0, 0.0, DIM),
            b("DropBus", true),
            cat(f("CoreIndex", 2.0, MIN_INDEX, MAX_INDEX), "Material"),
            cat(f("CladdingIndex", 1.45, MIN_INDEX, MAX_INDEX), "Material"),
            cat(i("Loss", 0.0, 0.0, 64.0), "Material"),
            cat(f("Nonlinearity", 0.05, 0.0, 100.0), "Kerr"),
            cat(f("ResponseTime", 0.0, 0.0, 10000.0), "Kerr"),
            cat(b("NonlinearBus", false), "Kerr"),
        ]
    }
    fn needs_kerr(&self, p: &Part) -> bool {
        p.num("Nonlinearity") > 0.0
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        let clad = p.num("CoreWidth") / 2.0 + p.num("CladdingThickness");
        let y = bus_offset(p) + clad;
        let x = (p.num("BusLength") / 2.0).max(p.num("Radius") + clad);
        x.hypot(y) + 1.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let (radius, core, clad) = (p.num("Radius"), p.num("CoreWidth"), p.num("CladdingThickness"));
        let (half, outer) = (core / 2.0, core / 2.0 + clad);
        let half_bus = p.num("BusLength") / 2.0;
        let offset = bus_offset(p);
        // distance to the centre line of the ring, and of the nearest bus (buses end flat)
        let ring = (u.hypot(v) - radius).abs();
        let mut bus = f64::INFINITY;
        if u.abs() <= half_bus {
            bus = (v - offset).abs();
            if p.flag("DropBus") {
                bus = bus.min((v + offset).abs());
            }
        }
        let d = ring.min(bus);
        if d > outer {
            return None;
        }
        let in_core = d <= half;
        let mut edge = (d - half).abs().min(outer - d);
        if bus < ring {
            edge = edge.min(half_bus - u.abs());
        }
        let index = p.num(if in_core { "CoreIndex" } else { "CladdingIndex" });
        let mut b = Body::plain(index, edge.max(0.0), 0.0);
        let ring_core = in_core && ring <= half;
        if ring_core {
            b.absorb = p.num("Loss");
        }
        if ring_core || (in_core && p.flag("NonlinearBus")) {
            b.kerr = (p.num("Nonlinearity"), p.num("ResponseTime"));
        }
        Some(b)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (radius, half) = (p.num("Radius"), p.num("CoreWidth") / 2.0);
        let (hb, offset) = (p.num("BusLength") / 2.0, bus_offset(p));
        let mut v = vec![ellipse(0.0, 0.0, radius + half, radius + half, 96), ellipse(0.0, 0.0, radius - half, radius - half, 96)];
        v.push(rect(-hb, offset - half, hb, offset + half));
        if p.flag("DropBus") {
            v.push(rect(-hb, -offset - half, hb, -offset + half));
        }
        v
    }
    /// `in` and `through` are the ends of the lower bus, `drop` and `add` those of the upper one.
    fn ports(&self, p: &Part) -> Vec<Port> {
        let (hb, offset) = (p.num("BusLength") / 2.0, bus_offset(p));
        let mut v = vec![Port::new("in", -hb, offset, 180.0), Port::new("through", hb, offset, 0.0)];
        if p.flag("DropBus") {
            v.push(Port::new("drop", -hb, -offset, 180.0));
            v.push(Port::new("add", hb, -offset, 0.0));
        }
        v
    }
}
