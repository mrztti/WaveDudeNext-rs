//! The XML of blocks, instances and wires, and block library files.

use super::{BlockPort, Component, Instance, Override, Wire};
use crate::model::{get_b, get_f, get_i, get_s, put_b, put_f, put_i, Part, Probe, Project, Source, CURRENT_VERSION};
use crate::xml::{self, Node};

impl Instance {
    pub fn to_xml(&self) -> Node {
        let mut n = Node::new("Instance");
        n.set("Name", self.name.clone());
        n.set("Block", self.component.clone());
        n.set("X", self.x.to_string());
        n.set("Y", self.y.to_string());
        put_f(&mut n, "Angle", self.angle, 0.0);
        put_b(&mut n, "Flip", self.flip, false);
        put_b(&mut n, "Enabled", self.enabled, true);
        for o in &self.overrides {
            let mut c = Node::new("Set");
            c.set("Target", o.target.clone());
            c.set("Key", o.key.clone());
            c.set("Value", o.value.clone());
            n.children.push(c);
        }
        n
    }

    pub fn from_xml(n: &Node) -> Instance {
        let mut i = Instance::new(&get_s(n, "Name", "Block 1"), &get_s(n, "Block", ""), get_i(n, "X", 0), get_i(n, "Y", 0));
        i.angle = get_f(n, "Angle", 0.0);
        i.flip = get_b(n, "Flip", false);
        i.enabled = get_b(n, "Enabled", true);
        i.overrides = n.children_named("Set").map(|c| Override { target: get_s(c, "Target", ""), key: get_s(c, "Key", ""), value: get_s(c, "Value", "") }).collect();
        i
    }
}

impl Wire {
    pub fn to_xml(&self) -> Node {
        let d = Wire::new("", "", "");
        let mut n = Node::new("Wire");
        n.set("Name", self.name.clone());
        n.set("From", self.from.clone());
        n.set("To", self.to.clone());
        put_b(&mut n, "Enabled", self.enabled, true);
        put_f(&mut n, "CoreDiameter", self.core_diameter, d.core_diameter);
        put_f(&mut n, "CoreIndex", self.core_index, d.core_index);
        put_f(&mut n, "CladdingIndex", self.cladding_index, d.cladding_index);
        put_f(&mut n, "CladdingThickness", self.cladding_thickness, d.cladding_thickness);
        put_f(&mut n, "Bend", self.bend, d.bend);
        n
    }

    pub fn from_xml(n: &Node) -> Wire {
        let mut w = Wire::new(&get_s(n, "Name", "Wire"), &get_s(n, "From", ""), &get_s(n, "To", ""));
        w.enabled = get_b(n, "Enabled", true);
        w.core_diameter = get_f(n, "CoreDiameter", w.core_diameter).clamp(1.0, 500.0);
        w.core_index = get_f(n, "CoreIndex", w.core_index).clamp(1.0, 2.55);
        w.cladding_index = get_f(n, "CladdingIndex", w.cladding_index).clamp(1.0, 2.55);
        w.cladding_thickness = get_f(n, "CladdingThickness", w.cladding_thickness).clamp(0.0, 500.0);
        w.bend = get_f(n, "Bend", w.bend).max(0.0);
        w
    }
}

impl Component {
    pub fn to_xml(&self) -> Node {
        let mut n = Node::new("Block");
        n.set("Name", self.name.clone());
        if !self.description.is_empty() {
            n.set("Description", self.description.clone());
        }
        put_i(&mut n, "AnchorX", self.anchor.0, 0);
        put_i(&mut n, "AnchorY", self.anchor.1, 0);
        n.children.extend(self.sources.iter().map(Source::to_xml));
        n.children.extend(self.parts.iter().map(Part::to_xml));
        n.children.extend(self.probes.iter().map(Probe::to_xml));
        n.children.extend(self.instances.iter().map(Instance::to_xml));
        n.children.extend(self.wires.iter().map(Wire::to_xml));
        for p in &self.ports {
            let mut c = Node::new("Port");
            c.set("Name", p.name.clone());
            if p.of.is_empty() {
                put_f(&mut c, "X", p.x, 0.0);
                put_f(&mut c, "Y", p.y, 0.0);
                put_f(&mut c, "Angle", p.angle, 0.0);
            } else {
                c.set("Of", p.of.clone());
            }
            put_b(&mut c, "Terminate", p.terminate, false);
            n.children.push(c);
        }
        n
    }

    pub fn from_xml(n: &Node) -> Component {
        let mut b = Component::named(&get_s(n, "Name", "Block"), &get_s(n, "Description", ""));
        b.anchor = (get_i(n, "AnchorX", 0), get_i(n, "AnchorY", 0));
        for c in &n.children {
            match c.name.as_str() {
                "Source" => b.sources.push(Source::from_xml(c)),
                "Probe" => b.probes.push(Probe::from_xml(c)),
                "Instance" => b.instances.push(Instance::from_xml(c)),
                "Wire" => b.wires.push(Wire::from_xml(c)),
                "Port" => b.ports.push(BlockPort {
                    name: get_s(c, "Name", "port"),
                    of: get_s(c, "Of", ""),
                    x: get_f(c, "X", 0.0),
                    y: get_f(c, "Y", 0.0),
                    angle: get_f(c, "Angle", 0.0),
                    terminate: get_b(c, "Terminate", false),
                }),
                _ => b.parts.extend(Part::from_xml(c, CURRENT_VERSION)),
            }
        }
        b
    }
}

impl Project {
    /// A block file: the named block and every block it is built from.
    pub fn export_block(&self, name: &str) -> Option<String> {
        let mut wanted = vec![name.to_string()];
        let mut i = 0;
        while i < wanted.len() {
            let c = self.components.iter().find(|c| c.name == wanted[i])?;
            for inst in &c.instances {
                if !wanted.contains(&inst.component) {
                    wanted.push(inst.component.clone());
                }
            }
            i += 1;
        }
        let mut n = Node::new("Blocks");
        n.children = wanted.iter().rev().filter_map(|w| self.components.iter().find(|c| &c.name == w)).map(Component::to_xml).collect();
        Some(xml::write(&n))
    }

    /// Adds the blocks of a block file. A block whose name the project already has is kept as the project has it.
    /// Returns the name of the file's main block.
    pub fn import_blocks(&mut self, text: &str) -> Result<String, String> {
        let root = xml::parse(text)?;
        if root.name != "Blocks" {
            return Err("The document is not a WaveDude Next block file.".into());
        }
        let mut main = None;
        for c in root.children_named("Block") {
            let block = Component::from_xml(c);
            main = Some(block.name.clone());
            if !self.components.iter().any(|x| x.name == block.name) {
                self.components.push(block);
            }
        }
        main.ok_or_else(|| "The file holds no blocks.".into())
    }
}
