//! Every built-in block takes its inputs on the left and gives its outputs on the right.

use wavedude_core::circuit::builtin_blocks;
use wavedude_core::model::Project;

const INPUTS: &[(&str, &[&str])] = &[
    ("Output", &["in"]),
    ("OR coupler", &["a", "b"]),
    ("Kerr NAND", &["a", "b", "clk"]),
    ("Kerr NOR", &["a", "b", "clk"]),
    ("Ring latch", &["set"]),
    ("Half adder", &["a", "b"]),
    ("Full adder", &["a", "b", "cin"]),
];
const OUTPUTS: &[(&str, &[&str])] = &[
    ("Laser input", &["out"]),
    ("OR coupler", &["q"]),
    ("Kerr NAND", &["q"]),
    ("Kerr NOR", &["q"]),
    ("Ring latch", &["q"]),
    ("Half adder", &["sum", "carry"]),
    ("Full adder", &["sum", "cout"]),
];

fn facing(block: &str, port: &str) -> f64 {
    let mut p = Project::new();
    for c in builtin_blocks() {
        p.add_component(c);
    }
    p.place(block, 1000, 400).unwrap();
    let name = format!("{block} 1.{port}");
    let q = p.ports().into_iter().find(|q| q.name == name).unwrap_or_else(|| panic!("{block} has no port {port}"));
    q.direction().0
}

#[test]
fn inputs_face_left_and_outputs_face_right() {
    for (block, ports) in INPUTS {
        for port in *ports {
            assert!(facing(block, port) < -0.7, "{block}.{port} should be an input on the left (faces {})", facing(block, port));
        }
    }
    for (block, ports) in OUTPUTS {
        for port in *ports {
            assert!(facing(block, port) > 0.7, "{block}.{port} should be an output on the right (faces {})", facing(block, port));
        }
    }
    // every built-in block is covered by the tables
    for c in builtin_blocks() {
        assert!(INPUTS.iter().chain(OUTPUTS).any(|(b, _)| *b == c.name), "{} is not in the layout tables", c.name);
    }
}

/// A node put into a fibre leaves its curve where it was.
#[test]
fn inserted_node_keeps_the_curve() {
    use wavedude_core::model::{FiberNode, Part, PartKind};
    let mut f = Part::new(PartKind::Fiber, "F", 0, 0);
    f.nodes = vec![
        FiberNode { x: 0.0, y: 0.0, in_x: -40.0, in_y: 0.0, out_x: 80.0, out_y: 10.0 },
        FiberNode { x: 200.0, y: 120.0, in_x: -60.0, in_y: -30.0, out_x: 40.0, out_y: 0.0 },
    ];
    let curve = |nodes: &[FiberNode], t: f64| {
        // the point at parameter t of the segment between the first two nodes of the list
        let (a, b) = (&nodes[0], &nodes[1]);
        let w = [(1.0 - t).powi(3), 3.0 * (1.0 - t).powi(2) * t, 3.0 * (1.0 - t) * t * t, t.powi(3)];
        let p = [(a.x, a.y), (a.x + a.out_x, a.y + a.out_y), (b.x + b.in_x, b.y + b.in_y), (b.x, b.y)];
        (0..4).fold((0.0, 0.0), |s, i| (s.0 + w[i] * p[i].0, s.1 + w[i] * p[i].1))
    };
    let before = f.nodes.clone();
    assert!(f.insert_node_after(0));
    assert_eq!(f.nodes.len(), 3);
    for i in 0..=10 {
        let t = i as f64 / 10.0;
        // the first half of the old curve is the new first segment, the second half the new second
        let old_first = curve(&before, t / 2.0);
        let new_first = curve(&f.nodes[0..2], t);
        let old_second = curve(&before, 0.5 + t / 2.0);
        let new_second = curve(&f.nodes[1..3], t);
        assert!((old_first.0 - new_first.0).hypot(old_first.1 - new_first.1) < 1e-9);
        assert!((old_second.0 - new_second.0).hypot(old_second.1 - new_second.1) < 1e-9);
    }
    assert!(f.remove_node(1));
    assert!(!f.remove_node(0), "a fibre keeps two nodes");
}
