//! Circuits: reusable blocks ([`Component`]), their placements ([`Instance`]) and the waveguides joining their ports
//! ([`Wire`]). The engine and the painter never see any of this: [`Project::flattened`] turns it into plain parts,
//! sources and probes first.

mod builder;
mod edit;
mod flatten;
mod library;
mod transform;
mod xml;

pub use library::{builtin_blocks, builtin_names};
pub use transform::Placement;

use crate::model::{Part, Probe, Source};
use crate::parts::Port;

/// How deep blocks may contain blocks; it also stops a block that contains itself.
pub const MAX_DEPTH: usize = 8;

/// A port a block shows to the outside.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockPort {
    pub name: String,
    /// The inner port it stands for, `Item.port`; its position then follows that item.
    pub of: String,
    /// Position and direction when `of` is empty.
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    /// Put an absorber here when nothing is wired to the port.
    pub terminate: bool,
}

/// A reusable block. Coordinates are its own; `anchor` is the point an instance's position refers to.
#[derive(Clone, Debug, Default)]
pub struct Component {
    pub name: String,
    pub description: String,
    pub anchor: (i32, i32),
    pub sources: Vec<Source>,
    pub parts: Vec<Part>,
    pub probes: Vec<Probe>,
    pub instances: Vec<Instance>,
    pub wires: Vec<Wire>,
    pub ports: Vec<BlockPort>,
}

/// One value of one item of a block, changed for one instance only.
#[derive(Clone, Debug, PartialEq)]
pub struct Override {
    /// Item name inside the block; `Sub/Item` reaches into a nested block.
    pub target: String,
    /// XML attribute name; `Laser.Power` or `Array.SizeX` reach into the child element.
    pub key: String,
    pub value: String,
}

/// A placement of a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub name: String,
    pub component: String,
    pub x: i32,
    pub y: i32,
    pub angle: f64,
    /// Mirrored top to bottom before turning.
    pub flip: bool,
    pub enabled: bool,
    pub overrides: Vec<Override>,
}

impl Instance {
    pub fn new(name: &str, component: &str, x: i32, y: i32) -> Instance {
        Instance { name: name.into(), component: component.into(), x, y, angle: 0.0, flip: false, enabled: true, overrides: Vec::new() }
    }

    /// Sets (or replaces) an override.
    pub fn set(&mut self, target: &str, key: &str, value: impl ToString) -> &mut Instance {
        self.overrides.retain(|o| !(o.target == target && o.key == key));
        self.overrides.push(Override { target: target.into(), key: key.into(), value: value.to_string() });
        self
    }
}

/// A waveguide from one port to another. A port is `Item.port`, the item being a part or an instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub name: String,
    pub from: String,
    pub to: String,
    pub enabled: bool,
    pub core_diameter: f64,
    pub core_index: f64,
    pub cladding_index: f64,
    pub cladding_thickness: f64,
    /// Length of the Bézier handles; 0 picks one from the distance.
    pub bend: f64,
}

impl Wire {
    /// A single-mode wire (core 5 cells, index 2 in the usual 1.45 background).
    pub fn new(name: &str, from: &str, to: &str) -> Wire {
        Wire {
            name: name.into(),
            from: from.into(),
            to: to.into(),
            enabled: true,
            core_diameter: 5.0,
            core_index: 2.0,
            cladding_index: 1.45,
            cladding_thickness: 0.0,
            bend: 0.0,
        }
    }
}

/// The items of one level: the project itself or the inside of a block.
#[derive(Clone, Copy)]
pub struct Level<'a> {
    pub parts: &'a [Part],
    pub instances: &'a [Instance],
    pub wires: &'a [Wire],
    pub library: &'a [Component],
    /// The ports the enclosing block shows to the outside: a port exposed there is the parent's to wire or end.
    pub exposed: &'a [BlockPort],
}

impl<'a> Level<'a> {
    pub fn block(&self, name: &str) -> Option<&'a Component> {
        self.library.iter().find(|c| c.name == name)
    }

    fn inside(&self, c: &'a Component) -> Level<'a> {
        Level { parts: &c.parts, instances: &c.instances, wires: &c.wires, library: self.library, exposed: &c.ports }
    }

    /// The names of the ports of an item of this level.
    pub fn port_names(&self, item: &str) -> Vec<String> {
        if let Some(p) = self.parts.iter().find(|p| p.name == item) {
            return p.kind.def().ports(p).into_iter().map(|p| p.name).collect();
        }
        self.instances
            .iter()
            .find(|i| i.name == item)
            .and_then(|i| self.block(&i.component))
            .map(|c| c.ports.iter().map(|p| p.name.clone()).collect())
            .unwrap_or_default()
    }

    /// Where the port `Item.port` is, in this level's coordinates.
    pub fn port(&self, reference: &str) -> Option<Port> {
        self.port_at(reference, 0)
    }

    fn port_at(&self, reference: &str, depth: usize) -> Option<Port> {
        if depth > MAX_DEPTH {
            return None;
        }
        let (item, name) = reference.rsplit_once('.')?;
        if let Some(p) = self.parts.iter().find(|p| p.name == item && p.enabled) {
            let port = p.kind.def().ports(p).into_iter().find(|q| q.name == name)?;
            let here = Placement { pos: (p.x as f64, p.y as f64), angle: p.angle, flip: false };
            return Some(here.port(&port, reference));
        }
        let inst = self.instances.iter().find(|i| i.name == item && i.enabled)?;
        let block = self.block(&inst.component)?;
        let port = block.ports.iter().find(|q| q.name == name)?;
        let inner = self.block_port(block, port, depth)?;
        Some(Placement::of(inst).from_block(block).port(&inner, reference))
    }

    /// A block's port in the block's own coordinates.
    fn block_port(&self, block: &'a Component, port: &BlockPort, depth: usize) -> Option<Port> {
        if port.of.is_empty() {
            return Some(Port::new(port.name.clone(), port.x, port.y, port.angle));
        }
        self.inside(block).port_at(&port.of, depth + 1)
    }
}

impl Component {
    pub fn level<'a>(&'a self, library: &'a [Component]) -> Level<'a> {
        Level { parts: &self.parts, instances: &self.instances, wires: &self.wires, library, exposed: &[] }
    }
}

impl crate::model::Project {
    /// The project's own level, for looking up ports.
    pub fn level(&self) -> Level<'_> {
        Level { parts: &self.parts, instances: &self.instances, wires: &self.wires, library: &self.components, exposed: &[] }
    }

    /// Every port of the parts and instances on the canvas.
    pub fn ports(&self) -> Vec<Port> {
        let level = self.level();
        let items = self.parts.iter().filter(|p| p.enabled).map(|p| p.name.as_str()).chain(self.instances.iter().filter(|i| i.enabled).map(|i| i.name.as_str()));
        items
            .flat_map(|item| level.port_names(item).into_iter().map(move |n| format!("{item}.{n}")))
            .filter_map(|r| level.port(&r))
            .collect()
    }
}
