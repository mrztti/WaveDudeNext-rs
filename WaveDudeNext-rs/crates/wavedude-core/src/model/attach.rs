//! Placing an absorber on the open end of a waveguide.

use super::part::{normalize_angle, Part, PartKind};
use super::Project;

/// Share of the absorber that lies past the end it sits on; the rest overlaps the guide, so that the light is
/// gone before it meets the index step at the end.
const PAST_END: f64 = 0.15;

/// An open end of a waveguide: where it is on the canvas and the unit direction pointing out of the guide.
#[derive(Clone, Copy, Debug)]
pub struct GuideEnd {
    pub at: (f64, f64),
    pub out: (f64, f64),
}

/// The places light can leave a part by its waveguides: its ports, on the canvas.
pub fn guide_ends(p: &Part) -> Vec<GuideEnd> {
    let (sin, cos) = p.angle.to_radians().sin_cos();
    let turn = |(u, v): (f64, f64)| (cos * u - sin * v, sin * u + cos * v);
    p.kind
        .def()
        .ports(p)
        .into_iter()
        .map(|port| {
            let w = turn((port.x, port.y));
            GuideEnd { at: (p.x as f64 + w.0, p.y as f64 + w.1), out: turn(port.direction()) }
        })
        .collect()
}

impl Project {
    /// Moves, turns and sizes the absorber `i` onto a waveguide end: the far end of `host` when given, else the
    /// end nearest to where the absorber is. False when there is no such end.
    pub fn attach_absorber(&mut self, i: usize, host: Option<usize>) -> bool {
        let Some(a) = self.parts.get(i).filter(|p| p.kind == PartKind::Absorber) else {
            return false;
        };
        let here = (a.x as f64, a.y as f64);
        let distance = |e: &GuideEnd| (e.at.0 - here.0).hypot(e.at.1 - here.1);
        let found = match host {
            Some(h) => self.parts.get(h).and_then(|p| guide_ends(p).pop().map(|e| (h, e))),
            None => self
                .parts
                .iter()
                .enumerate()
                .filter(|(_, p)| p.enabled)
                .flat_map(|(k, p)| guide_ends(p).into_iter().map(move |e| (k, e)))
                .min_by(|a, b| distance(&a.1).total_cmp(&distance(&b.1))),
        };
        let Some((h, end)) = found else {
            return false;
        };
        let guide = &self.parts[h];
        let width = guide.num("CoreDiameter") + guide.num("CoreWidth") + 2.0 * guide.num("CladdingThickness") + 16.0;
        let a = &mut self.parts[i];
        let back = (0.5 - PAST_END) * a.num("Length");
        a.x = (end.at.0 - end.out.0 * back).round() as i32;
        a.y = (end.at.1 - end.out.1 * back).round() as i32;
        a.angle = normalize_angle(end.out.1.atan2(end.out.0).to_degrees());
        a.set_num("Width", width);
        a.normalize();
        true
    }
}
