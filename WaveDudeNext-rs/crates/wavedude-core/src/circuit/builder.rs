//! Making blocks in code.
//!
//! ```
//! use wavedude_core::circuit::Component;
//! use wavedude_core::model::{PartKind, Project};
//!
//! let mut stage = Component::named("Stage", "a ring with its input guide brought out");
//! stage.part(PartKind::KerrRing, "Ring", 200, 100).set_num("Radius", 50.0);
//! stage.expose("in", "Ring.in", false);
//! stage.expose("out", "Ring.through", false);
//!
//! let mut p = Project::new();
//! let block = p.add_component(stage);
//! p.place(&block, 200, 200);
//! p.place(&block, 700, 200);
//! p.connect("Stage 1.out", "Stage 2.in").unwrap();
//! assert_eq!(p.flattened().parts.len(), 3);
//! ```
//!
//! Positions are the block's own and must not be negative.

use super::{BlockPort, Component, Instance, Wire};
use crate::model::{Laser, Part, PartKind, Probe, Source};

fn last<T>(v: &mut [T]) -> &mut T {
    v.last_mut().expect("just pushed")
}

impl Component {
    pub fn named(name: &str, description: &str) -> Component {
        Component { name: name.into(), description: description.into(), ..Default::default() }
    }

    pub fn part(&mut self, kind: PartKind, name: &str, x: i32, y: i32) -> &mut Part {
        self.parts.push(Part::new(kind, name, x, y));
        last(&mut self.parts)
    }

    /// A single-mode fibre through `nodes`, each (x, y, length of the horizontal handles).
    pub fn guide(&mut self, name: &str, nodes: &[(f64, f64, f64)]) -> &mut Part {
        let mut f = Part::new(PartKind::Fiber, name, 0, 0);
        f.set_num("CoreDiameter", 5.0);
        f.set_num("CoreIndex", 2.0);
        f.set_num("CladdingThickness", 0.0);
        f.nodes = nodes.iter().map(|&(x, y, h)| crate::model::FiberNode { x, y, in_x: -h, in_y: 0.0, out_x: h, out_y: 0.0 }).collect();
        self.parts.push(f);
        last(&mut self.parts)
    }

    /// A laser as wide as suits a single-mode guide.
    pub fn laser(&mut self, name: &str, x: i32, y: i32, angle: f64, frequency: f64) -> &mut Source {
        let mut s = Source::new(name, x, y);
        s.frequency = frequency;
        s.laser = Some(Laser { angle, width: 10.0, ..Laser::default() });
        self.sources.push(s);
        last(&mut self.sources)
    }

    pub fn probe(&mut self, probe: Probe) -> &mut Probe {
        self.probes.push(probe);
        last(&mut self.probes)
    }

    pub fn instance(&mut self, name: &str, component: &str, x: i32, y: i32) -> &mut Instance {
        self.instances.push(Instance::new(name, component, x, y));
        last(&mut self.instances)
    }

    pub fn wire(&mut self, from: &str, to: &str) -> &mut Wire {
        let name = format!("Wire {}", self.wires.len() + 1);
        self.wires.push(Wire::new(&name, from, to));
        last(&mut self.wires)
    }

    /// Shows the inner port `of` (`Item.port`) as the block's port `name`.
    pub fn expose(&mut self, name: &str, of: &str, terminate: bool) -> &mut Component {
        self.ports.push(BlockPort { name: name.into(), of: of.into(), x: 0.0, y: 0.0, angle: 0.0, terminate });
        self
    }
}
