//! Resize handles on the vertices of an optical part's shape.
//!
//! A vertex is named by its role and index and sits at a point of the part's own frame (u, v), the frame the painter
//! evaluates the shape in: the origin at the part's position, turned by its angle. Dragging a vertex turns the target
//! point back into that frame and changes the part's parameters (or its outline points, or its fibre nodes) so that
//! the vertex ends up there.

use wavedude_core::model::*;

/// What a vertex handle edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A corner or end of a parametric shape: the shape's size changes.
    Corner,
    /// A point of an outline.
    Point,
    /// A fibre node.
    Node,
    /// The handle of a fibre node's incoming Bézier tangent.
    NodeIn,
    /// The handle of a fibre node's outgoing Bézier tangent.
    NodeOut,
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub role: Role,
    pub index: usize,
    /// Position in the part's frame, in canvas pixels.
    pub at: (f64, f64),
}

/// The part's frame to the canvas.
pub fn to_world(p: &Part, (u, v): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = p.angle.to_radians().sin_cos();
    (
        p.x as f64 + cos * u - sin * v,
        p.y as f64 + sin * u + cos * v,
    )
}

/// The canvas to the part's frame.
pub fn to_frame(p: &Part, (x, y): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = p.angle.to_radians().sin_cos();
    let (dx, dy) = (x - p.x as f64, y - p.y as f64);
    (cos * dx + sin * dy, -sin * dx + cos * dy)
}

/// The triangle's corners before centring on their centroid, and that centroid (as the painter builds them).
fn triangle_raw(p: &Part) -> ([(f64, f64); 3], (f64, f64)) {
    let base = p.num("Base");
    let (a, b) = (p.num("AngleA").to_radians(), p.num("AngleB").to_radians());
    let (h, d1) = match p.num("Type") as i32 {
        0 => (base * 3f64.sqrt() / 2.0, base / 2.0),
        1 => (base / 2.0 * a.tan(), base / 2.0),
        _ => {
            let h = base / (1.0 / a.tan() + 1.0 / b.tan());
            (h, h / a.tan())
        }
    };
    let pts = [(0.0, -base / 2.0), (0.0, base / 2.0), (h, -base / 2.0 + d1)];
    let c = (
        (pts[0].0 + pts[1].0 + pts[2].0) / 3.0,
        (pts[0].1 + pts[1].1 + pts[2].1) / 3.0,
    );
    (pts, c)
}

fn corner(index: usize, at: (f64, f64)) -> Vertex {
    Vertex {
        role: Role::Corner,
        index,
        at,
    }
}

/// Every vertex handle of a part, in its frame.
pub fn list(p: &Part) -> Vec<Vertex> {
    let mut out = Vec::new();
    match p.kind {
        PartKind::Polygon => {
            let n = (p.num("Sides") as usize).max(3);
            let r = p.num("Side") / (2.0 * (std::f64::consts::PI / n as f64).sin());
            for k in 0..n {
                let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
                out.push(corner(k, (r * a.cos(), r * a.sin())));
            }
        }
        PartKind::Rectangle | PartKind::GrinLens | PartKind::Absorber | PartKind::Amplifier => {
            let (hl, hw) = (
                p.num("Length") / 2.0,
                if p.kind == PartKind::GrinLens {
                    p.num("Diameter")
                } else {
                    p.num("Width")
                } / 2.0,
            );
            for (k, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
                .into_iter()
                .enumerate()
            {
                out.push(corner(k, (sx * hl, sy * hw)));
            }
        }
        PartKind::Ellipse => {
            let (a, b) = (p.num("Length") / 2.0, p.num("Width") / 2.0);
            for (k, at) in [(a, 0.0), (0.0, b), (-a, 0.0), (0.0, -b)]
                .into_iter()
                .enumerate()
            {
                out.push(corner(k, at));
            }
        }
        PartKind::Triangle => {
            let (pts, c) = triangle_raw(p);
            for (k, q) in pts.iter().enumerate() {
                out.push(corner(k, (q.0 - c.0, q.1 - c.1)));
            }
        }
        PartKind::Lens | PartKind::FresnelLens => {
            let hd = p.num("Diameter") / 2.0;
            out.push(corner(0, (0.0, hd)));
            out.push(corner(1, (0.0, -hd)));
        }
        PartKind::Outline => {
            for (k, q) in p.points.iter().enumerate() {
                out.push(Vertex {
                    role: Role::Point,
                    index: k,
                    at: (q.x, q.y),
                });
            }
        }
        PartKind::KerrRing => {
            let half = p.num("BusLength") / 2.0;
            let offset = p.num("Radius") + p.num("CoreWidth") + p.num("Gap");
            out.push(corner(0, (p.num("Radius"), 0.0)));
            out.push(corner(1, (half, offset)));
            out.push(corner(2, (-half, offset)));
        }
        PartKind::Fiber => {
            for (k, n) in p.nodes.iter().enumerate() {
                out.push(Vertex {
                    role: Role::Node,
                    index: k,
                    at: (n.x, n.y),
                });
                out.push(Vertex {
                    role: Role::NodeIn,
                    index: k,
                    at: (n.x + n.in_x, n.y + n.in_y),
                });
                out.push(Vertex {
                    role: Role::NodeOut,
                    index: k,
                    at: (n.x + n.out_x, n.y + n.out_y),
                });
            }
        }
        _ => {}
    }
    out
}

/// Where a vertex is now, on the canvas.
pub fn world_of(p: &Part, role: Role, index: usize) -> Option<(f64, f64)> {
    list(p)
        .into_iter()
        .find(|v| v.role == role && v.index == index)
        .map(|v| to_world(p, v.at))
}

/// Moves a vertex to `target` (canvas pixels), resizing the shape. The shape's own limits apply.
pub fn drag(p: &mut Part, role: Role, index: usize, target: (f64, f64)) {
    let (u, v) = to_frame(p, target);
    match role {
        Role::Point => {
            if let Some(q) = p.points.get_mut(index) {
                q.x = u;
                q.y = v;
            }
        }
        Role::Node | Role::NodeIn | Role::NodeOut => {
            if let Some(n) = p.nodes.get_mut(index) {
                match role {
                    Role::Node => {
                        // the tangent handles travel with their node
                        n.x = u;
                        n.y = v;
                    }
                    Role::NodeIn => {
                        n.in_x = u - n.x;
                        n.in_y = v - n.y;
                    }
                    _ => {
                        n.out_x = u - n.x;
                        n.out_y = v - n.y;
                    }
                }
            }
        }
        Role::Corner => drag_corner(p, index, (u, v), target),
    }
    p.normalize();
}

fn drag_corner(p: &mut Part, index: usize, (u, v): (f64, f64), target: (f64, f64)) {
    match p.kind {
        PartKind::Polygon => {
            let n = p.num("Sides").max(3.0);
            let r = u.hypot(v);
            p.set_num("Side", 2.0 * r * (std::f64::consts::PI / n).sin());
        }
        PartKind::Rectangle => {
            if p.flag("Linked") {
                let l = 2.0 * u.abs().max(v.abs());
                p.set_num("Length", l);
            } else {
                p.set_num("Length", 2.0 * u.abs());
                p.set_num("Width", 2.0 * v.abs());
            }
        }
        PartKind::Absorber | PartKind::Amplifier => {
            p.set_num("Length", 2.0 * u.abs());
            p.set_num("Width", 2.0 * v.abs());
        }
        PartKind::KerrRing => {
            if index == 0 {
                p.set_num("Radius", u.hypot(v));
            } else {
                p.set_num("BusLength", 2.0 * u.abs());
            }
        }
        PartKind::GrinLens => {
            p.set_num("Length", 2.0 * u.abs());
            p.set_num("Diameter", 2.0 * v.abs());
        }
        PartKind::Ellipse => {
            // the axis ends: 0 and 2 are on the length axis, 1 and 3 on the width axis
            if index % 2 == 0 {
                p.set_num("Length", 2.0 * u.abs());
            } else if p.flag("Linked") {
                p.set_num("Length", 2.0 * v.abs());
            } else {
                p.set_num("Width", 2.0 * v.abs());
            }
        }
        PartKind::Lens | PartKind::FresnelLens => p.set_num("Diameter", 2.0 * v.abs()),
        PartKind::Triangle => drag_triangle(p, index, (u, v), target),
        _ => {}
    }
}

fn drag_triangle(p: &mut Part, index: usize, (u, v): (f64, f64), target: (f64, f64)) {
    let (_, c) = triangle_raw(p);
    let (rx, ry) = (u + c.0, v + c.1);
    let base = p.num("Base");
    let ty = p.num("Type") as i32;
    match index {
        0 | 1 => p.set_num("Base", 2.0 * ry.abs()),
        _ => match ty {
            0 => p.set_num("Base", 2.0 * rx.abs() / 3f64.sqrt()),
            1 => p.set_num("AngleA", rx.max(0.01).atan2(base / 2.0).to_degrees()),
            _ => {
                let d1 = ry + base / 2.0;
                let h = rx.max(0.01);
                p.set_num("AngleA", h.atan2(d1.max(0.01)).to_degrees());
                p.set_num("AngleB", h.atan2((base - d1).max(0.01)).to_degrees());
            }
        },
    }
    // the part's origin is the triangle's centroid, which moves with the shape: carry the part along so that
    // the vertex stays under the pointer
    if let Some(vx) = list(p).into_iter().find(|q| q.index == index) {
        let (sin, cos) = p.angle.to_radians().sin_cos();
        let (ox, oy) = (cos * vx.at.0 - sin * vx.at.1, sin * vx.at.0 + cos * vx.at.1);
        p.x = (target.0 - ox).round() as i32;
        p.y = (target.1 - oy).round() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: PartKind, x: i32, y: i32, angle: f64) -> Part {
        let mut p = Part::new(kind, "t", x, y);
        p.angle = angle;
        p
    }

    #[test]
    fn frame_round_trip() {
        let p = part(PartKind::Rectangle, 100, 80, 33.0);
        let w = to_world(&p, (12.5, -7.0));
        let f = to_frame(&p, w);
        assert!((f.0 - 12.5).abs() < 1e-9 && (f.1 + 7.0).abs() < 1e-9);
    }

    #[test]
    fn dragging_a_rectangle_corner_resizes_it() {
        let mut p = part(PartKind::Rectangle, 100, 100, 0.0);
        drag(&mut p, Role::Corner, 0, (150.0, 130.0));
        assert_eq!((p.num("Length"), p.num("Width")), (100.0, 60.0));
        let w = world_of(&p, Role::Corner, 0).unwrap();
        assert!((w.0 - 150.0).abs() < 1e-9 && (w.1 - 130.0).abs() < 1e-9);
    }

    #[test]
    fn dragging_a_polygon_vertex_changes_the_side() {
        let mut p = part(PartKind::Polygon, 200, 200, 0.0);
        let r = 80.0;
        drag(&mut p, Role::Corner, 0, (200.0 + r, 200.0));
        let n = p.num("Sides");
        let side = 2.0 * r * (std::f64::consts::PI / n).sin();
        assert!((p.num("Side") - side).abs() < 1e-9);
    }

    #[test]
    fn a_dragged_triangle_vertex_follows_the_pointer() {
        // a scalene triangle's apex is free: it ends up under the pointer, to the whole pixel of the part's position
        let mut p = part(PartKind::Triangle, 100, 100, 20.0);
        p.set_num("Type", 2.0);
        let target = (140.0, 120.0);
        drag(&mut p, Role::Corner, 2, target);
        let w = world_of(&p, Role::Corner, 2).unwrap();
        assert!(
            (w.0 - target.0).abs() <= 0.8 && (w.1 - target.1).abs() <= 0.8,
            "{w:?}"
        );
        // an equilateral one only grows
        let mut q = part(PartKind::Triangle, 100, 100, 0.0);
        drag(&mut q, Role::Corner, 2, (180.0, 100.0));
        assert!(q.num("Base") > 60.0);
    }

    #[test]
    fn outline_points_and_fibre_nodes_move() {
        let mut p = part(PartKind::Outline, 50, 50, 0.0);
        drag(&mut p, Role::Point, 1, (60.0, 40.0));
        assert_eq!((p.points[1].x, p.points[1].y), (10.0, -10.0));
        let mut f = part(PartKind::Fiber, 0, 0, 0.0);
        drag(&mut f, Role::NodeOut, 0, (-100.0, 20.0));
        assert_eq!((f.nodes[0].out_x, f.nodes[0].out_y), (50.0, 20.0));
    }
}
