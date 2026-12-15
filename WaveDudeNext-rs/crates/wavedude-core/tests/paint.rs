use wavedude_core::model::*;
use wavedude_core::paint::*;

fn ctx() -> WaveContext {
    WaveContext::default()
}

fn red(p: &wavedude_core::engine::ScenePixels, x: usize, y: usize) -> u8 {
    p.get_bgra(x, y)[2]
}
fn blue(p: &wavedude_core::engine::ScenePixels, x: usize, y: usize) -> u8 {
    p.get_bgra(x, y)[0]
}

fn rect(x: i32, y: i32, len: f64, wid: f64) -> Part {
    let mut r = Part::new(PartKind::Rectangle, "Rectangle 1", x, y);
    r.set_num("Length", len);
    r.set_num("Width", wid);
    r
}

#[test]
fn an_empty_scene_is_the_background_index() {
    let p = paint_scene(10, 6, 1.0, &[], &ctx());
    assert_eq!((p.width, p.height), (10, 6));
    for y in 0..6 {
        for x in 0..10 {
            assert_eq!(p.get_bgra(x, y), [0, 0, 100, 255]);
        }
    }
    let q = paint_scene(4, 4, 1.33, &[], &ctx());
    assert_eq!(red(&q, 0, 0), 133);
}

#[test]
fn a_rectangle_paints_its_index_inside_and_nothing_outside() {
    let p = paint_scene(100, 100, 1.0, &[rect(50, 50, 40.0, 20.0)], &ctx());
    assert_eq!(red(&p, 50, 50), 150);
    assert_eq!(red(&p, 60, 55), 150);
    assert_eq!(red(&p, 72, 50), 100);
    assert_eq!(red(&p, 50, 65), 100);
    let edge = red(&p, 70, 50);
    assert!((100..=150).contains(&edge), "edge {}", edge);
}

#[test]
fn a_mirror_part_is_red_zero() {
    let mut r = rect(50, 50, 20.0, 40.0);
    r.set_num("Mirror", 1.0);
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(red(&p, 50, 50), 0);
    assert_eq!(red(&p, 50, 65), 0);
    assert_eq!(red(&p, 80, 50), 100);
}

#[test]
fn disabled_parts_are_not_painted() {
    let mut r = rect(50, 50, 40.0, 20.0);
    r.enabled = false;
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(red(&p, 50, 50), 100);
}

#[test]
fn parts_are_rotated_about_their_position() {
    let mut r = rect(50, 50, 40.0, 10.0);
    r.angle = 90.0;
    r.normalize();
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(red(&p, 50, 65), 150);
    assert_eq!(red(&p, 50, 38), 150);
    assert_eq!(red(&p, 65, 50), 100);
}

#[test]
fn later_parts_paint_over_earlier_ones() {
    let a = rect(50, 50, 60.0, 60.0);
    let mut b = rect(50, 50, 20.0, 20.0);
    b.set_num("RefractiveIndex", 2.0);
    let p = paint_scene(100, 100, 1.0, &[a, b], &ctx());
    assert_eq!(red(&p, 50, 50), 200);
    assert_eq!(red(&p, 30, 50), 150);
}

#[test]
fn a_layer_coating_is_the_geometric_mean_index() {
    let mut r = rect(50, 50, 60.0, 60.0);
    r.set_num("RefractiveIndex", 1.44);
    r.set_num("Coating", 4.0);
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(red(&p, 50, 50), 144);
    assert_eq!(red(&p, 22, 50), 120); // sqrt(1.44) = 1.2, two pixels inside the front face
}

#[test]
fn a_graded_coating_rises_smoothly_to_the_body() {
    let mut r = rect(50, 50, 60.0, 60.0);
    r.set_num("RefractiveIndex", 2.0);
    r.set_num("Coating", 10.0);
    r.set_num("CoatingProfile", 1.0);
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    let outer = red(&p, 21, 50);
    let mid = red(&p, 25, 50);
    let inner = red(&p, 29, 50);
    assert!(outer < mid && mid < inner, "{} {} {}", outer, mid, inner);
    assert!(inner < 200);
    assert_eq!(red(&p, 50, 50), 200);
}

#[test]
fn coatings_honour_the_face_switches() {
    let mut r = rect(50, 50, 60.0, 60.0);
    r.set_num("RefractiveIndex", 1.44);
    r.set_num("Coating", 4.0);
    r.set_num("FrontCoated", 0.0);
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(red(&p, 22, 50), 144, "the front face is bare");
    assert_eq!(red(&p, 77, 50), 120, "the back face is coated");
}

#[test]
fn absorption_is_painted_into_blue_and_ramps_inward() {
    let mut r = rect(50, 50, 60.0, 60.0);
    r.set_num("Absorption", 200.0);
    r.set_num("AbsorptionRamp", 10.0);
    let p = paint_scene(100, 100, 1.0, &[r], &ctx());
    assert_eq!(blue(&p, 50, 50), 200);
    assert!(blue(&p, 22, 50) < 50, "{}", blue(&p, 22, 50));
    assert_eq!(blue(&p, 5, 5), 0);
}

#[test]
fn a_biconvex_lens_is_thick_in_the_middle() {
    let lens = Part::new(PartKind::Lens, "Lens 1", 150, 150);
    let p = paint_scene(300, 300, 1.0, &[lens], &ctx());
    let count = |y: usize| (0..300).filter(|&x| red(&p, x, y) > 100).count();
    assert!(count(150) >= 38 && count(150) <= 42, "{}", count(150));
    assert!(count(150 + 90) >= 8, "{}", count(150 + 90));
    assert!(count(150) > 2 * count(150 + 90));
    assert_eq!(count(150 + 105), 0);
    assert_eq!(red(&p, 150, 150), 150);
}

#[test]
fn a_straight_fiber_has_core_and_cladding() {
    let f = Part::new(PartKind::Fiber, "Fiber 1", 200, 100);
    let p = paint_scene(400, 200, 1.0, &[f], &ctx());
    assert_eq!(red(&p, 200, 100), 150);
    assert_eq!(red(&p, 200, 112), 145);
    assert_eq!(red(&p, 200, 125), 100);
    assert_eq!(red(&p, 200 + 140, 100), 150);
    assert_eq!(red(&p, 200 + 160, 100), 100);
}

#[test]
fn a_bragg_reflector_alternates_its_layers() {
    let b = Part::new(PartKind::BraggReflector, "B", 200, 100);
    let p = paint_scene(400, 200, 1.0, &[b], &ctx());
    assert_eq!(red(&p, 105, 100), 150);
    assert_eq!(red(&p, 115, 100), 200);
    assert_eq!(red(&p, 95, 100), 100);
    assert_eq!(red(&p, 305, 100), 100);
}

#[test]
fn a_polygon_and_triangle_and_outline_fill_their_interior() {
    for (kind, probe) in [(PartKind::Polygon, (100, 100)), (PartKind::Triangle, (100, 100)), (PartKind::Outline, (100, 100))] {
        let part = Part::new(kind, "x", 100, 100);
        let p = paint_scene(200, 200, 1.0, &[part], &ctx());
        assert_eq!(red(&p, probe.0, probe.1), 150, "{:?}", kind);
        assert_eq!(red(&p, 5, 5), 100);
    }
}

#[test]
fn every_part_kind_paints_something_deterministically() {
    for k in ALL_KINDS {
        let mut part = Part::new(k, "x", 700, 500);
        part.seed = 5;
        let a = paint_scene(1400, 1000, 1.0, &[part.clone()], &ctx());
        let b = paint_scene(1400, 1000, 1.0, &[part], &ctx());
        assert_eq!(a.bgra, b.bgra, "{:?} is not deterministic", k);
        let changed = a.bgra.chunks(4).filter(|px| px[2] != 100 || px[0] != 0).count();
        assert!(changed > 20, "{:?} painted {} pixels", k, changed);
    }
}

#[test]
fn the_diffuser_profile_depends_on_the_project_seed() {
    let mut a = Part::new(PartKind::Diffuser, "Diffuser 1", 150, 150);
    a.seed = 1;
    let mut b = a.clone();
    b.seed = 2;
    let pa = paint_scene(300, 300, 1.0, &[a], &ctx());
    let pb = paint_scene(300, 300, 1.0, &[b], &ctx());
    assert_ne!(pa.bgra, pb.bgra);
}

#[test]
fn a_zone_plate_has_opaque_rings_and_a_larger_design_frequency_means_narrower_zones() {
    let mut z = Part::new(PartKind::ZonePlate, "Z", 100, 400);
    z.set_num("Diameter", 700.0);
    let p = paint_scene(200, 800, 1.0, &[z.clone()], &ctx());
    let col: Vec<bool> = (0..800).map(|y| red(&p, 100, y) == 0).collect();
    let opaque = col.iter().filter(|&&b| b).count();
    assert!(opaque > 50 && opaque < 650, "{}", opaque);
    let transitions = col.windows(2).filter(|w| w[0] != w[1]).count();
    z.set_num("DesignFrequency", 100.0);
    let q = paint_scene(200, 800, 1.0, &[z], &ctx());
    let t2 = (0..799).filter(|&y| (red(&q, 100, y) == 0) != (red(&q, 100, y + 1) == 0)).count();
    assert!(t2 > transitions, "{} vs {}", t2, transitions);
}
