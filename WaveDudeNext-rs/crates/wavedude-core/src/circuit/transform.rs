//! Moving the items of a block to where an instance puts them.

use super::{Component, Instance};
use crate::model::{normalize_angle, Part, Probe, Source};
use crate::parts::Port;

/// A rigid motion: mirror top to bottom if `flip`, turn by `angle` (degrees, clockwise on screen), move to `pos`.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub pos: (f64, f64),
    pub angle: f64,
    pub flip: bool,
}

impl Placement {
    pub const IDENTITY: Placement = Placement { pos: (0.0, 0.0), angle: 0.0, flip: false };

    pub fn of(i: &Instance) -> Placement {
        Placement { pos: (i.x as f64, i.y as f64), angle: i.angle, flip: i.flip }
    }

    /// The motion taking the block's own coordinates to the instance's surroundings (the anchor goes to `pos`).
    pub fn from_block(self, c: &Component) -> Placement {
        let (dx, dy) = self.vector((-c.anchor.0 as f64, -c.anchor.1 as f64));
        Placement { pos: (self.pos.0 + dx, self.pos.1 + dy), ..self }
    }

    /// First `inner`, then `self`.
    pub fn then(self, inner: Placement) -> Placement {
        Placement { pos: self.point(inner.pos), angle: self.direction(inner.angle), flip: self.flip != inner.flip }
    }

    pub fn vector(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let y = if self.flip { -y } else { y };
        let (s, c) = self.angle.to_radians().sin_cos();
        (c * x - s * y, s * x + c * y)
    }

    pub fn point(&self, p: (f64, f64)) -> (f64, f64) {
        let v = self.vector(p);
        (self.pos.0 + v.0, self.pos.1 + v.1)
    }

    fn pixel(&self, x: i32, y: i32) -> (i32, i32) {
        let p = self.point((x as f64, y as f64));
        (p.0.round() as i32, p.1.round() as i32)
    }

    pub fn direction(&self, deg: f64) -> f64 {
        normalize_angle(if self.flip { -deg } else { deg } + self.angle)
    }

    pub fn port(&self, p: &Port, name: &str) -> Port {
        let at = self.point((p.x, p.y));
        Port::new(name, at.0, at.1, self.direction(p.angle))
    }

    pub fn part(&self, part: &Part) -> Part {
        let mut p = part.clone();
        if self.flip {
            p.flip_vertical();
        }
        p.angle = normalize_angle(p.angle + self.angle);
        (p.x, p.y) = self.pixel(part.x, part.y);
        p
    }

    pub fn source(&self, source: &Source) -> Source {
        let mut s = source.clone();
        (s.x, s.y) = self.pixel(source.x, source.y);
        if let Some(l) = &mut s.laser {
            l.angle = self.direction(l.angle);
        }
        // the array's angle turns the other way round
        s.array.angle = -self.direction(-s.array.angle);
        s.array.angle = normalize_angle(s.array.angle);
        s
    }

    pub fn probe(&self, probe: &Probe) -> Probe {
        let mut p = probe.clone();
        (p.ax, p.ay) = self.pixel(probe.ax, probe.ay);
        (p.bx, p.by) = self.pixel(probe.bx, probe.by);
        // the graph box keeps its offset from the probe
        (p.box_x, p.box_y) = (p.ax + probe.box_x - probe.ax, p.ay + probe.box_y - probe.ay);
        p
    }
}
