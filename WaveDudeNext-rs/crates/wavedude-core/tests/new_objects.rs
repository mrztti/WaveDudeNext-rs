//! The laser source, the absorber part and the Kerr ring (additions of the Rust port).

use wavedude_core::model::*;
use wavedude_core::runs::*;

fn project(w: i32, h: i32, fourth: bool) -> Project {
    let mut p = Project::new();
    p.sources.clear();
    p.parts.clear();
    p.probes.clear();
    p.scene.width = w;
    p.scene.height = h;
    p.scene.damping_edge = -48;
    p.simulation.fourth_order_laplacian = fourth;
    p
}

fn spec(p: &Project) -> RunSpec {
    RunSpec::create(p, &compose_scene(p).unwrap(), PreviewQuality::default())
}

/// The intensity plane after `steps` steps on the CPU engine.
fn intensity(p: &Project, steps: usize) -> (Vec<f32>, usize) {
    let s = spec(p);
    let mut e = s.build_cpu_engine();
    for _ in 0..steps {
        e.step();
    }
    let mut out = vec![0.0; s.width * s.height];
    e.copy_planes(None, Some(&mut out));
    (out, s.width)
}

#[test]
fn a_laser_fires_one_way_along_its_direction() {
    for fourth in [true, false] {
        for angle in [0.0, 30.0] {
            let mut p = project(360, 360, fourth);
            let i = p.add_laser(180, 180);
            p.sources[i].laser.as_mut().unwrap().angle = angle;
            let (plane, w) = intensity(&p, 900);
            let (dx, dy) = p.sources[i].laser.as_ref().unwrap().direction();
            let at = |d: f64| plane[(180.0 + dy * d) as usize * w + (180.0 + dx * d) as usize];
            let (front, back) = (at(90.0), at(-90.0));
            println!("fourth={fourth} angle={angle}: front {front:.3e} back {back:.3e} ratio {:.0}", front / back.max(1e-20));
            assert!(front > 30.0 * back, "beam leaks backwards: {front} vs {back}");
        }
    }
}

#[test]
fn a_focused_laser_is_brighter_at_its_focus() {
    let mut p = project(420, 300, true);
    let i = p.add_laser(60, 150);
    p.sources[i].laser.as_mut().unwrap().width = 120.0;
    let flat = intensity(&p, 900).0[150 * 420 + 210];
    p.sources[i].laser.as_mut().unwrap().focus = 150.0;
    let focused = intensity(&p, 900).0[150 * 420 + 210];
    println!("on axis at 150 cells: flat {flat:.3e}, focused {focused:.3e}");
    assert!(focused > 1.5 * flat);
}

#[test]
fn a_laser_and_the_new_parts_survive_a_save() {
    let mut p = project(400, 300, true);
    let l = p.add_laser(50, 60);
    p.sources[l].laser = Some(Laser { angle: 45.0, width: 30.0, focus: 120.0, one_way: false, power: 3.0 });
    p.add_part(PartKind::Absorber, 100, 100);
    let k = p.add_part(PartKind::KerrRing, 200, 150);
    p.parts[k].set_num("Nonlinearity", 0.3);
    p.parts[k].set_num("ResponseTime", 20.0);
    let q = Project::load_str(&p.save_string()).unwrap();
    assert_eq!(q.sources, p.sources);
    assert_eq!(q.parts.len(), 2);
    assert_eq!((q.parts[1].kind, q.parts[1].num("Nonlinearity"), q.parts[1].num("ResponseTime")), (PartKind::KerrRing, 0.3, 20.0));
}

/// A straight fibre with a source inside its left end. Returns the field along the axis between source and end.
fn fiber_field(length: f64, absorber: bool) -> Vec<f32> {
    let mut p = project(520, 160, true);
    let f = p.add_part(PartKind::Fiber, 0, 80);
    p.parts[f].nodes = vec![
        FiberNode { x: 30.0, y: 0.0, in_x: -20.0, in_y: 0.0, out_x: 20.0, out_y: 0.0 },
        FiberNode { x: 30.0 + length, y: 0.0, in_x: -20.0, in_y: 0.0, out_x: 20.0, out_y: 0.0 },
    ];
    if absorber {
        let a = p.add_part(PartKind::Absorber, 0, 0);
        assert!(p.attach_absorber(a, Some(f)));
    }
    p.add_source(40, 80);
    let s = spec(&p);
    let mut e = s.build_cpu_engine();
    let mut plane = vec![0.0; s.width * s.height];
    for _ in 0..1600 {
        e.step();
    }
    e.copy_planes(Some(&mut plane), None);
    plane[80 * s.width + 60..80 * s.width + 220].to_vec()
}

#[test]
fn an_absorber_on_a_fibre_end_reflects_almost_nothing() {
    let endless = fiber_field(900.0, false);
    let reference: f32 = endless.iter().map(|v| v * v).sum();
    let error = |v: &[f32]| (v.iter().zip(&endless).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / reference).sqrt();
    let bare = error(&fiber_field(320.0, false));
    let dumped = error(&fiber_field(320.0, true));
    println!("reflected amplitude relative to the guided wave: bare end {bare:.4}, with absorber {dumped:.4}");
    assert!(dumped < 0.02, "{dumped}");
    assert!(dumped < bare / 3.0);
}

fn ring_project(chi: f64, tau: f64) -> Project {
    let mut p = project(400, 260, true);
    let k = p.add_part(PartKind::KerrRing, 200, 130);
    p.parts[k].set_num("Nonlinearity", chi);
    p.parts[k].set_num("ResponseTime", tau);
    // drive the lower bus from its left end
    let y = 130 + 60 + 8 + 1;
    let i = p.add_laser(90, y);
    p.sources[i].laser.as_mut().unwrap().width = 8.0;
    p.sources[i].laser.as_mut().unwrap().power = 30.0;
    p
}

#[test]
fn the_kerr_effect_changes_the_ring_and_stays_bounded() {
    assert!(spec(&ring_project(0.0, 0.0)).scene.kerr.is_empty(), "a linear ring needs no nonlinear plane");
    let linear = intensity(&ring_project(0.0, 0.0), 4000).0;
    for tau in [0.0, 40.0] {
        let kerr = intensity(&ring_project(0.5, tau), 4000).0;
        let peak = kerr.iter().fold(0.0f32, |a, &b| a.max(b));
        let change: f32 = linear.iter().zip(&kerr).map(|(a, b)| (a - b).abs()).sum::<f32>() / linear.iter().sum::<f32>();
        println!("tau {tau}: peak intensity {peak:.3}, relative change {change:.3}");
        assert!(peak.is_finite() && peak < 100.0);
        assert!(change > 0.01);
    }
}

#[test]
fn a_beam_has_the_same_strength_at_any_width_angle_and_colour() {
    for fourth in [true, false] {
        for (angle, width, level) in [(0.0, 48.0, 100.0), (30.0, 48.0, 100.0), (0.0, 96.0, 100.0), (45.0, 48.0, 160.0)] {
            let mut p = Project::new();
            p.sources.clear();
            p.simulation.fourth_order_laplacian = fourth;
            p.scene.width = 320;
            p.scene.height = 320;
            p.scene.damping_edge = -48;
            let i = p.add_laser(80, 80);
            p.sources[i].frequency = level;
            let l = p.sources[i].laser.as_mut().unwrap();
            l.angle = angle;
            l.width = width;
            let spec = RunSpec::create(&p, &compose_scene(&p).unwrap(), PreviewQuality::default());
            let mut e = spec.build_cpu_engine();
            let (s, c) = f64::to_radians(angle).sin_cos();
            let (x, y) = ((80.0 + 60.0 * c).round() as usize, (80.0 + 60.0 * s).round() as usize);
            let mut field = vec![0.0f32; 320 * 320];
            let mut peak = 0.0f32;
            for step in 0..900 {
                e.step();
                if step >= 700 {
                    e.copy_planes(Some(&mut field), None);
                    peak = peak.max(field[y * 320 + x].abs());
                }
            }
            println!("fourth {fourth}, angle {angle}, width {width}, level {level}: peak {peak:.4}");
            assert!((0.035..0.075).contains(&peak), "peak {peak}");
        }
    }
}
