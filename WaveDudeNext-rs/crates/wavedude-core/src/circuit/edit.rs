//! Editing circuits: placing blocks, joining ports, packing items into a block and unpacking it again.

use super::{BlockPort, Component, Instance, Level, Placement, Wire};
use crate::model::{copy_name, next_name, ItemRef, Project};

/// Makes `name` fit for a port reference (no dot).
fn port_name(item: &str, port: &str) -> String {
    format!("{}:{}", item.replace('.', "_"), port)
}

/// The item part of `Item.port`.
pub(super) fn item_of(reference: &str) -> &str {
    reference.rsplit_once('.').map_or(reference, |r| r.0)
}

/// Ports of the items of a level that none of its wires uses.
fn free_ports(level: &Level, items: &[String]) -> Vec<String> {
    items
        .iter()
        .flat_map(|item| level.port_names(item).into_iter().map(move |p| format!("{item}.{p}")))
        .filter(|r| !level.wires.iter().any(|w| &w.from == r || &w.to == r))
        .collect()
}

impl Component {
    fn item_names(&self) -> Vec<String> {
        self.parts.iter().map(|p| p.name.clone()).chain(self.instances.iter().map(|i| i.name.clone())).collect()
    }

    /// Shifts the contents so that no item position is negative (the file format keeps positions non-negative).
    /// The anchor moves along, so instances stay where they are.
    pub fn settle(&mut self) {
        let points = self
            .parts
            .iter()
            .map(|p| (p.x, p.y))
            .chain(self.sources.iter().map(|s| (s.x, s.y)))
            .chain(self.probes.iter().flat_map(|p| [(p.ax, p.ay), (p.bx, p.by), (p.box_x, p.box_y)]))
            .chain(self.instances.iter().map(|i| (i.x, i.y)))
            .chain([self.anchor]);
        let (mut x0, mut y0) = (0, 0);
        for (x, y) in points {
            x0 = x0.min(x);
            y0 = y0.min(y);
        }
        self.translate(-x0, -y0);
    }

    /// Moves everything, the anchor included.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.anchor = (self.anchor.0 + dx, self.anchor.1 + dy);
        for p in &mut self.parts {
            (p.x, p.y) = (p.x + dx, p.y + dy);
        }
        for s in &mut self.sources {
            (s.x, s.y) = (s.x + dx, s.y + dy);
        }
        for p in &mut self.probes {
            (p.ax, p.ay, p.bx, p.by) = (p.ax + dx, p.ay + dy, p.bx + dx, p.by + dy);
            (p.box_x, p.box_y) = (p.box_x + dx, p.box_y + dy);
        }
        for i in &mut self.instances {
            (i.x, i.y) = (i.x + dx, i.y + dy);
        }
        for p in &mut self.ports {
            (p.x, p.y) = (p.x + dx as f64, p.y + dy as f64);
        }
    }
}

impl Project {
    /// Adds a block to the project's library, under a free name, and returns that name.
    pub fn add_component(&mut self, mut c: Component) -> String {
        if self.components.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name)) {
            c.name = copy_name(&c.name, self.components.iter().map(|c| c.name.as_str()));
        }
        let name = c.name.clone();
        self.components.push(c);
        name
    }

    /// Places an instance of a block with its anchor at (x, y).
    pub fn place(&mut self, component: &str, x: i32, y: i32) -> Option<usize> {
        self.components.iter().find(|c| c.name == component)?;
        let stem = component.replace(['.', '/'], "_");
        let taken: Vec<&str> = self.instances.iter().map(|i| i.name.as_str()).chain(self.parts.iter().map(|p| p.name.as_str())).collect();
        let name = next_name(&stem, taken);
        self.instances.push(Instance::new(&name, component, x, y));
        Some(self.instances.len() - 1)
    }

    pub fn duplicate_instance(&mut self, i: usize) -> Option<usize> {
        let mut c = self.instances.get(i)?.clone();
        let taken: Vec<&str> = self.instances.iter().map(|i| i.name.as_str()).chain(self.parts.iter().map(|p| p.name.as_str())).collect();
        c.name = copy_name(&c.name, taken);
        (c.x, c.y) = (c.x + 20, c.y + 20);
        self.instances.push(c);
        Some(self.instances.len() - 1)
    }

    /// Joins two ports with a waveguide; the ports are `Item.port`.
    pub fn connect(&mut self, from: &str, to: &str) -> Result<usize, String> {
        for r in [from, to] {
            if self.level().port(r).is_none() {
                return Err(format!("There is no port '{r}'."));
            }
        }
        if from == to {
            return Err("A wire needs two different ports.".into());
        }
        let name = next_name("Wire", self.wires.iter().map(|w| w.name.as_str()));
        self.wires.push(Wire::new(&name, from, to));
        Ok(self.wires.len() - 1)
    }

    /// Follows a renamed part or instance in the wires.
    pub fn rename_in_wires(&mut self, old: &str, new: &str) {
        for w in &mut self.wires {
            for end in [&mut w.from, &mut w.to] {
                if item_of(end) == old {
                    *end = format!("{new}{}", &end[old.len()..]);
                }
            }
        }
    }

    /// Removes wires whose part or instance is gone.
    pub fn prune_wires(&mut self) {
        let items: Vec<String> = self.parts.iter().map(|p| p.name.clone()).chain(self.instances.iter().map(|i| i.name.clone())).collect();
        self.wires.retain(|w| [&w.from, &w.to].iter().all(|e| items.iter().any(|i| i == item_of(e))));
    }

    /// Packs parts, sources, probes and instances into a new block and puts one instance of it where they were.
    /// Every port left open inside becomes a port of the block. Returns the instance's index.
    pub fn make_block(&mut self, name: &str, items: &[ItemRef], instances: &[usize]) -> Option<usize> {
        let mut c = Component { name: name.replace(['.', '/'], "_"), ..Default::default() };
        let mut drop = items.to_vec();
        drop.sort();
        drop.dedup();
        for &r in &drop {
            match r {
                ItemRef::Source(i) => c.sources.extend(self.sources.get(i).cloned()),
                ItemRef::Part(i) => c.parts.extend(self.parts.get(i).cloned()),
                ItemRef::Probe(i) => c.probes.extend(self.probes.get(i).cloned()),
            }
        }
        let mut inst: Vec<usize> = instances.iter().copied().filter(|&i| i < self.instances.len()).collect();
        inst.sort();
        inst.dedup();
        c.instances = inst.iter().map(|&i| self.instances[i].clone()).collect();
        let positions: Vec<(i32, i32)> = c
            .parts
            .iter()
            .map(|p| (p.x, p.y))
            .chain(c.sources.iter().map(|s| (s.x, s.y)))
            .chain(c.probes.iter().map(|p| (p.ax, p.ay)))
            .chain(c.instances.iter().map(|i| (i.x, i.y)))
            .collect();
        if positions.is_empty() {
            return None;
        }
        let mid = |v: Vec<i32>| (v.iter().min().unwrap() + v.iter().max().unwrap()) / 2;
        let centre = (mid(positions.iter().map(|p| p.0).collect()), mid(positions.iter().map(|p| p.1).collect()));
        c.anchor = centre;
        for p in &mut c.parts {
            p.group = 0;
        }
        let members = c.item_names();
        let inside = |end: &str| members.iter().any(|m| m == item_of(end));
        c.wires = self.wires.iter().filter(|w| inside(&w.from) && inside(&w.to)).cloned().collect();
        let outer: Vec<Wire> = self.wires.iter().filter(|w| inside(&w.from) != inside(&w.to)).cloned().collect();
        let mut open = free_ports(&c.level(&self.components), &members);
        // ports wired to the outside are ports of the block as well
        open.extend(outer.iter().flat_map(|w| [w.from.clone(), w.to.clone()]).filter(|e| inside(e)));
        open.sort();
        open.dedup();
        c.ports = open
            .iter()
            .filter_map(|r| {
                let (item, port) = r.rsplit_once('.')?;
                Some(BlockPort { name: port_name(item, port), of: r.clone(), x: 0.0, y: 0.0, angle: 0.0, terminate: false })
            })
            .collect();

        for &i in inst.iter().rev() {
            self.instances.remove(i);
        }
        for &r in drop.iter().rev() {
            match r {
                ItemRef::Source(i) if i < self.sources.len() => drop_at(&mut self.sources, i),
                ItemRef::Part(i) if i < self.parts.len() => drop_at(&mut self.parts, i),
                ItemRef::Probe(i) if i < self.probes.len() => drop_at(&mut self.probes, i),
                _ => {}
            }
        }
        let moved: Vec<String> = c.wires.iter().map(|w| w.name.clone()).collect();
        self.wires.retain(|w| !moved.contains(&w.name));
        c.settle();
        let block = self.add_component(c);
        let placed = self.place(&block, centre.0, centre.1)?;
        let instance = self.instances[placed].name.clone();
        for w in &mut self.wires {
            for end in [&mut w.from, &mut w.to] {
                if members.iter().any(|m| m == item_of(end)) {
                    if let Some((item, port)) = end.rsplit_once('.') {
                        *end = format!("{instance}.{}", port_name(item, port));
                    }
                }
            }
        }
        Some(placed)
    }

    /// Replaces an instance by its contents (one level), named `Instance/Item`.
    pub fn unpack(&mut self, i: usize) -> bool {
        let Some(inst) = self.instances.get(i).cloned() else {
            return false;
        };
        let Some(block) = self.components.iter().find(|c| c.name == inst.component).map(|c| super::flatten::overridden(c, &inst).into_owned()) else {
            return false;
        };
        let at = Placement::of(&inst).from_block(&block);
        let prefix = format!("{}/", inst.name);
        for s in &block.sources {
            let mut s = at.source(s);
            s.name = format!("{prefix}{}", s.name);
            self.sources.push(s);
        }
        for p in &block.parts {
            let mut p = at.part(p);
            p.name = format!("{prefix}{}", p.name);
            p.seed = self.seed;
            self.parts.push(p);
        }
        for p in &block.probes {
            let mut p = at.probe(p);
            p.name = format!("{prefix}{}", p.name);
            self.probes.push(p);
        }
        for sub in &block.instances {
            let mut n = sub.clone();
            let p = at.then(Placement::of(sub));
            n.name = format!("{prefix}{}", sub.name);
            (n.x, n.y, n.angle, n.flip) = (p.pos.0.round() as i32, p.pos.1.round() as i32, p.angle, p.flip);
            self.instances.push(n);
        }
        for w in &block.wires {
            let mut n = w.clone();
            n.name = format!("{prefix}{}", w.name);
            n.from = format!("{prefix}{}", w.from);
            n.to = format!("{prefix}{}", w.to);
            self.wires.push(n);
        }
        // terminators become real absorbers, then outside wires move to the inner ports
        for port in block.ports.iter().filter(|p| p.terminate) {
            let outer = format!("{}.{}", inst.name, port.name);
            if !self.wires.iter().any(|w| w.from == outer || w.to == outer) {
                if let Some(p) = self.level().port(&outer) {
                    let a = super::flatten::terminator(&format!("{prefix}end {}", port.name), &p);
                    self.parts.push(a);
                }
            }
        }
        for w in &mut self.wires {
            for end in [&mut w.from, &mut w.to] {
                if let Some(port) = block.ports.iter().find(|p| !p.of.is_empty() && *end == format!("{}.{}", inst.name, p.name)) {
                    *end = format!("{prefix}{}", port.of);
                }
            }
        }
        self.instances.remove(i);
        self.prune_wires();
        true
    }

    /// A project showing the inside of a block on the canvas, its anchor at `centre`.
    pub fn open_block(&self, name: &str, centre: (i32, i32)) -> Option<Project> {
        let mut c = self.components.iter().find(|c| c.name == name)?.clone();
        c.translate(centre.0 - c.anchor.0, centre.1 - c.anchor.1);
        let mut p = self.clone();
        p.description = c.description.clone();
        p.sources = c.sources;
        p.parts = c.parts;
        p.probes = c.probes;
        p.instances = c.instances;
        p.wires = c.wires;
        Some(p)
    }

    /// Writes the canvas of a project made by [`open_block`](Self::open_block) back into the block. New items bring
    /// their open ports with them.
    pub fn close_block(&mut self, name: &str, centre: (i32, i32), canvas: &Project) -> bool {
        let Some(k) = self.components.iter().position(|c| c.name == name) else {
            return false;
        };
        let old_items = self.components[k].item_names();
        self.components = canvas.components.clone();
        let Some(k) = self.components.iter().position(|c| c.name == name) else {
            return false;
        };
        let mut c = self.components[k].clone();
        c.anchor = centre;
        c.description = canvas.description.clone();
        c.sources = canvas.sources.clone();
        c.parts = canvas.parts.clone();
        c.probes = canvas.probes.clone();
        c.instances = canvas.instances.clone();
        c.wires = canvas.wires.clone();
        let new_items: Vec<String> = c.item_names().into_iter().filter(|n| !old_items.contains(n)).collect();
        let level = c.level(&self.components);
        let mut ports: Vec<BlockPort> = c.ports.iter().filter(|p| p.of.is_empty() || level.port(&p.of).is_some()).cloned().collect();
        for r in free_ports(&level, &new_items) {
            if let Some((item, port)) = r.rsplit_once('.') {
                ports.push(BlockPort { name: port_name(item, port), of: r.clone(), x: 0.0, y: 0.0, angle: 0.0, terminate: false });
            }
        }
        c.ports = ports;
        c.settle();
        self.components[k] = c;
        true
    }

    /// Removes a block that no instance uses.
    pub fn remove_component(&mut self, i: usize) -> bool {
        let Some(name) = self.components.get(i).map(|c| c.name.clone()) else {
            return false;
        };
        let used = self.instances.iter().chain(self.components.iter().flat_map(|c| &c.instances)).any(|x| x.component == name);
        if used {
            return false;
        }
        self.components.remove(i);
        true
    }
}

fn drop_at<T>(v: &mut Vec<T>, i: usize) {
    v.remove(i);
}
