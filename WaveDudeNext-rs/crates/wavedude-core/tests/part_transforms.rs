use wavedude_core::engine::ScenePixels;
use wavedude_core::model::*;
use wavedude_core::paint::*;

const N: usize = 201;

fn paint(p: &Part) -> ScenePixels {
    paint_scene(N, N, 1.0, std::slice::from_ref(p), &WaveContext::default())
}

fn red(s: &ScenePixels, x: usize, y: usize) -> u8 {
    s.get_bgra(x, y)[2]
}

/// How many pixels of `b` differ from `a` seen through `map` (a pixel of `b` to the pixel of `a` it must equal).
fn differing(a: &ScenePixels, b: &ScenePixels, map: impl Fn(usize, usize) -> (usize, usize)) -> usize {
    let mut n = 0;
    for y in 0..N {
        for x in 0..N {
            let (sx, sy) = map(x, y);
            if red(b, x, y) != red(a, sx, sy) {
                n += 1;
            }
        }
    }
    n
}

fn samples() -> Vec<Part> {
    let c = 100;
    let mut out = Vec::new();
    let mut lens = Part::new(PartKind::Lens, "Lens", c, c);
    lens.set_num("Diameter", 80.0);
    lens.set_num("R1", 90.0);
    lens.set_num("R2", -300.0);
    lens.angle = 25.0;
    out.push(lens);
    let mut tri = Part::new(PartKind::Triangle, "Tri", c, c);
    tri.set_num("Type", 2.0);
    tri.set_num("Base", 90.0);
    tri.set_num("AngleA", 35.0);
    tri.set_num("AngleB", 80.0);
    tri.angle = 20.0;
    out.push(tri);
    let mut outline = Part::new(PartKind::Outline, "Outline", c, c);
    outline.points = vec![PartPoint { x: -40.0, y: -30.0 }, PartPoint { x: 40.0, y: -10.0 }, PartPoint { x: 10.0, y: 40.0 }, PartPoint { x: -30.0, y: 20.0 }];
    outline.angle = -35.0;
    out.push(outline);
    let mut fibre = Part::new(PartKind::Fiber, "Fibre", c, c);
    fibre.set_num("CoreDiameter", 12.0);
    fibre.nodes = vec![
        FiberNode { x: -70.0, y: -40.0, in_x: -20.0, in_y: 0.0, out_x: 30.0, out_y: 10.0 },
        FiberNode { x: -10.0, y: 30.0, in_x: -30.0, in_y: -10.0, out_x: 25.0, out_y: 20.0 },
        FiberNode { x: 40.0, y: -20.0, in_x: -20.0, in_y: 30.0, out_x: 20.0, out_y: -25.0 },
        FiberNode { x: 75.0, y: 35.0, in_x: -15.0, in_y: -20.0, out_x: 15.0, out_y: 20.0 },
    ];
    fibre.angle = 15.0;
    out.push(fibre);
    out
}

/// A world transform of the picture, about the part's position (100, 100), and the part's own method for it.
type Case = (&'static str, fn(&mut Part), fn(usize, usize) -> (usize, usize));

fn cases() -> Vec<Case> {
    vec![
        ("flip horizontal", Part::flip_horizontal, |x, y| (200 - x, y)),
        ("flip vertical", Part::flip_vertical, |x, y| (x, 200 - y)),
        // a quarter turn clockwise on the screen: the pixel at offset (dx, dy) goes to (-dy, dx)
        ("rotate 90", Part::rotate_90, |x, y| (y, 200 - x)),
    ]
}

#[test]
fn transforms_move_the_painted_shape_as_the_picture_is_transformed() {
    for part in samples() {
        let before = paint(&part);
        let lit = (0..N * N).filter(|i| red(&before, i % N, i / N) != 100).count();
        assert!(lit > 200, "{} paints something", part.name);
        for (name, f, map) in cases() {
            let mut moved = part.clone();
            f(&mut moved);
            let after = paint(&moved);
            let bad = differing(&before, &after, map);
            // the edge pixels may fall the other way; a wrong transform differs in thousands
            assert!(bad * 50 < lit, "{} {}: {} of {} pixels differ", part.name, name, bad, lit);
        }
    }
}

#[test]
fn four_quarter_turns_and_two_flips_come_back() {
    for part in samples() {
        let mut p = part.clone();
        for _ in 0..4 {
            p.rotate_90();
        }
        assert!((p.angle - part.angle).abs() < 1e-9 && p.nodes == part.nodes);
        let mut q = part.clone();
        q.flip_horizontal();
        q.flip_horizontal();
        q.flip_vertical();
        q.flip_vertical();
        assert!((q.angle - part.angle).abs() < 1e-9, "{}", part.name);
        assert_eq!(q.points, part.points);
        assert_eq!(q.nodes, part.nodes);
    }
}
