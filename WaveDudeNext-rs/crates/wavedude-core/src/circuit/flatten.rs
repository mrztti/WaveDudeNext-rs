//! Turning instances and wires into plain parts, sources and probes.

use super::{Component, Instance, Level, Placement, Wire, MAX_DEPTH};
use crate::model::{FiberNode, Part, PartKind, Probe, Project, Source, CURRENT_VERSION};
use crate::parts::Port;
use crate::xml::Node;
use std::borrow::Cow;

/// Share of a terminator that lies beyond the port; see `model::attach`.
const PAST_END: f64 = 0.15;

#[derive(Default)]
struct Out {
    sources: Vec<Source>,
    parts: Vec<Part>,
    probes: Vec<Probe>,
}

impl Project {
    /// The project with every instance and wire replaced by what it stands for. The project's own items come first and
    /// keep their indices.
    pub fn flattened(&self) -> Cow<'_, Project> {
        if self.instances.is_empty() && self.wires.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut out = Out::default();
        let level = self.level();
        instances(&level, Placement::IDENTITY, "", 0, &mut out);
        wires(&level, Placement::IDENTITY, "", &mut out);
        let mut p = self.clone();
        p.instances.clear();
        p.wires.clear();
        p.components.clear();
        p.sources.append(&mut out.sources);
        for mut part in out.parts {
            part.seed = p.seed;
            p.parts.push(part);
        }
        p.probes.append(&mut out.probes);
        Cow::Owned(p)
    }

    /// What one instance stands for, without the rest of the project (for drawing it).
    pub fn expand_instance(&self, i: usize) -> (Vec<Source>, Vec<Part>, Vec<Probe>) {
        let mut out = Out::default();
        if let Some(inst) = self.instances.get(i) {
            instance(&self.level(), inst, Placement::IDENTITY, "", 0, &mut out);
        }
        (out.sources, out.parts, out.probes)
    }

    /// The fibre a wire stands for, if both its ports exist.
    pub fn wire_part(&self, i: usize) -> Option<Part> {
        let w = self.wires.get(i)?;
        let level = self.level();
        Some(fiber(w, &level.port(&w.from)?, &level.port(&w.to)?, &w.name))
    }
}

fn instances(level: &Level, at: Placement, prefix: &str, depth: usize, out: &mut Out) {
    for inst in level.instances {
        instance(level, inst, at, prefix, depth, out);
    }
}

fn instance(level: &Level, inst: &Instance, at: Placement, prefix: &str, depth: usize, out: &mut Out) {
    if !inst.enabled || depth >= MAX_DEPTH {
        return;
    }
    let Some(block) = level.block(&inst.component) else {
        return;
    };
    let block = overridden(block, inst);
    let here = at.then(Placement::of(inst).from_block(&block));
    let name = format!("{prefix}{}/", inst.name);
    for s in &block.sources {
        let mut s = here.source(s);
        s.name = format!("{name}{}", s.name);
        out.sources.push(s);
    }
    for p in &block.parts {
        let mut p = here.part(p);
        p.name = format!("{name}{}", p.name);
        out.parts.push(p);
    }
    for p in &block.probes {
        let mut p = here.probe(p);
        p.name = format!("{name}{}", p.name);
        out.probes.push(p);
    }
    let inner = Level { parts: &block.parts, instances: &block.instances, wires: &block.wires, library: level.library, exposed: &block.ports };
    instances(&inner, here, &name, depth + 1, out);
    wires(&inner, here, &name, out);
    // absorbers on the ports nothing is wired to, at this level
    let own = Placement::of(inst).from_block(&block);
    for port in block.ports.iter().filter(|p| p.terminate) {
        let reference = format!("{}.{}", inst.name, port.name);
        if level.exposed.iter().any(|e| e.of == reference) || level.wires.iter().any(|w| w.enabled && (w.from == reference || w.to == reference)) {
            continue;
        }
        let inner_port = if port.of.is_empty() { Some(Port::new(port.name.clone(), port.x, port.y, port.angle)) } else { inner.port(&port.of) };
        if let Some(p) = inner_port {
            let world = at.port(&own.port(&p, &reference), &reference);
            out.parts.push(terminator(&format!("{name}end {}", port.name), &world));
        }
    }
}

/// An absorber on the end of a single-mode guide.
pub(super) fn terminator(name: &str, port: &Port) -> Part {
    let mut a = Part::new(PartKind::Absorber, name, 0, 0);
    a.set_num("Width", 34.0);
    let back = (0.5 - PAST_END) * a.num("Length");
    let (dx, dy) = port.direction();
    a.x = (port.x - dx * back).round() as i32;
    a.y = (port.y - dy * back).round() as i32;
    a.angle = port.angle;
    a
}

fn wires(level: &Level, at: Placement, prefix: &str, out: &mut Out) {
    for w in level.wires.iter().filter(|w| w.enabled) {
        let (Some(a), Some(b)) = (level.port(&w.from), level.port(&w.to)) else {
            continue;
        };
        out.parts.push(fiber(w, &at.port(&a, &w.from), &at.port(&b, &w.to), &format!("{prefix}{}", w.name)));
    }
}

fn fiber(w: &Wire, a: &Port, b: &Port, name: &str) -> Part {
    let mut f = Part::new(PartKind::Fiber, name, 0, 0);
    f.set_num("CoreDiameter", w.core_diameter);
    f.set_num("CoreIndex", w.core_index);
    f.set_num("CladdingIndex", w.cladding_index);
    f.set_num("CladdingThickness", w.cladding_thickness);
    let (da, db) = (a.direction(), b.direction());
    // start and end a cell inside the ports, so that no gap is left by rounding
    let p0 = (a.x - da.0, a.y - da.1);
    let p1 = (b.x - db.0, b.y - db.1);
    let h = if w.bend > 0.0 { w.bend } else { ((p1.0 - p0.0).hypot(p1.1 - p0.1) * 0.4).max(20.0) };
    (f.x, f.y) = (p0.0.round() as i32, p0.1.round() as i32);
    let node = |p: (f64, f64), d: (f64, f64), leaving: bool| {
        let (x, y) = (p.0 - f.x as f64, p.1 - f.y as f64);
        let (out_x, out_y) = if leaving { (d.0 * h, d.1 * h) } else { (0.0, 0.0) };
        let (in_x, in_y) = if leaving { (0.0, 0.0) } else { (d.0 * h, d.1 * h) };
        FiberNode { x, y, in_x, in_y, out_x, out_y }
    };
    f.nodes = vec![node(p0, da, true), node(p1, db, false)];
    f
}

fn set_attr(n: &mut Node, key: &str, value: &str) {
    if let Some((child, rest)) = key.split_once('.') {
        let i = match n.children.iter().position(|c| c.name == child) {
            Some(i) => i,
            None => {
                n.children.push(Node::new(child));
                n.children.len() - 1
            }
        };
        set_attr(&mut n.children[i], rest, value);
    } else if let Some(a) = n.attrs.iter_mut().find(|a| a.0 == key) {
        a.1 = value.to_string();
    } else {
        n.set(key, value);
    }
}

/// The block with the instance's overrides applied.
pub(super) fn overridden<'a>(block: &'a Component, inst: &Instance) -> Cow<'a, Component> {
    if inst.overrides.is_empty() {
        return Cow::Borrowed(block);
    }
    let mut c = block.clone();
    for o in &inst.overrides {
        if let Some((sub, rest)) = o.target.split_once('/') {
            if let Some(i) = c.instances.iter_mut().find(|i| i.name == sub) {
                i.set(rest, &o.key, &o.value);
            }
            continue;
        }
        for s in c.sources.iter_mut().filter(|s| s.name == o.target) {
            let mut n = s.to_xml();
            set_attr(&mut n, &o.key, &o.value);
            *s = Source::from_xml(&n);
        }
        for p in c.parts.iter_mut().filter(|p| p.name == o.target) {
            let mut n = p.to_xml();
            set_attr(&mut n, &o.key, &o.value);
            if let Some(q) = Part::from_xml(&n, CURRENT_VERSION) {
                *p = q;
            }
        }
        for p in c.probes.iter_mut().filter(|p| p.name == o.target) {
            let mut n = p.to_xml();
            set_attr(&mut n, &o.key, &o.value);
            *p = Probe::from_xml(&n);
        }
    }
    Cow::Owned(c)
}
