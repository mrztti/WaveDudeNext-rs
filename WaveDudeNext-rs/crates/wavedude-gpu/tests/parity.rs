//! The GPU engine against the CPU reference (the original's own check allows 1e-3 of the field's maximum between
//! its OpenCL kernels and the CPU engine; these hold to a few ulp-scale errors).

use std::sync::Arc;
use wavedude_core::engine::*;
use wavedude_core::model::*;
use wavedude_gpu::{GpuContext, GpuEngine};

fn ctx() -> Option<Arc<GpuContext>> {
    match GpuContext::new() {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("no GPU here, skipping: {e}");
            None
        }
    }
}

fn opts(fourth: bool) -> EngineOptions {
    EngineOptions { fourth_order: fourth, time_decay: 10.0, intensity_scale: 2.5, source_frequency_scale: 2.0 }
}

/// A scene with glass (two indices), an absorber, a mirror and two image-source levels.
fn rich_pixels(w: usize, h: usize) -> ScenePixels {
    let mut p = ScenePixels::blank(w, h, 100);
    for y in h / 2..h * 3 / 4 {
        for x in w / 4..w / 2 {
            p.set_bgra(x, y, [0, 0, 180, 255]);
        }
    }
    for y in 5..15 {
        p.set_bgra(w - 10, y, [0, 0, 0, 255]);
        p.set_bgra(w - 14, y, [200, 0, 100, 255]);
    }
    p.set_bgra(10, 10, [0, 90, 100, 255]);
    p.set_bgra(10, 11, [0, 200, 100, 255]);
    p.set_bgra(11, 10, [0, 90, 100, 255]);
    p
}

fn emitters() -> Vec<Emitter> {
    let mut gauss = Emitter::continuous(30, 30, 140.0, 0.8);
    gauss.mode = SourceMode::Pulsed;
    gauss.pulse_shape = PulseShape::Gaussian;
    gauss.pulse_width = 6.0;
    gauss.off_width = 4.0;
    gauss.off_base = 4.0;
    gauss.randomize = 3.0;
    gauss.seed = 99;
    let mut square = Emitter::continuous(45, 20, 200.0, 0.6);
    square.mode = SourceMode::Pulsed;
    square.pulse_shape = PulseShape::SmoothedSquare;
    square.pulse_width = 5.0;
    square.off_width = 3.0;
    square.off_base = 3.0;
    square.phase_deg = 40.0;
    let mut detached = Emitter::continuous(20, 45, 90.0, 1.0);
    detached.detach_after = 60;
    // two emitters on one cell, in order, and one outside the canvas
    vec![
        Emitter::continuous(30, 30, 120.0, 0.5),
        gauss,
        square,
        detached,
        Emitter::continuous(30, 30, 60.0, 0.7),
        Emitter::continuous(999, 5, 100.0, 1.0),
    ]
}

fn max_abs(a: &[f32]) -> f32 {
    a.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn compare(name: &str, cpu: &[f32], gpu: &[f32], tol: f32) {
    let scale = max_abs(cpu).max(1e-12);
    let worst = cpu.iter().zip(gpu).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(worst / scale <= tol, "{name}: worst difference {worst:e} of {scale:e} (relative {:e}) exceeds {tol:e}", worst / scale);
}

fn run_case(c: &Arc<GpuContext>, fourth: bool, edges: EdgeMode, rim: i32, steps: usize) {
    let (w, h) = (64, 56);
    let mut scene = SceneData::new(&rich_pixels(w, h), &SceneSettings { rim, damping_edge: -rim, edges });
    scene.image_scale = 0.8;
    let mut cpu = WaveSimulator::new(scene.clone(), opts(fourth), emitters());
    let mut gpu = GpuEngine::new(c.clone(), &scene, opts(fourth), emitters(), true).expect("gpu engine");
    assert_eq!(cpu.sub_steps(), gpu.sub_steps());
    let probes = [(30, 30), (10, 10), (50, 40), (3, 3)];
    cpu.set_probe_pixels(&probes);
    gpu.set_probe_pixels(&probes);
    for _ in 0..steps {
        cpu.step();
        gpu.step();
    }
    let tag = format!("fourth={fourth} edges={edges:?} rim={rim}");
    let (mut fc, mut fg) = (vec![0.0; w * h], vec![0.0; w * h]);
    let (mut ic, mut ig) = (vec![0.0; w * h], vec![0.0; w * h]);
    WaveEngine::copy_planes(&mut cpu, Some(&mut fc), Some(&mut ic));
    gpu.copy_planes(Some(&mut fg), Some(&mut ig));
    assert!(max_abs(&fc) > 1e-3, "{tag}: the wave must have developed");
    compare(&format!("field {tag}"), &fc, &fg, 1e-4);
    compare(&format!("intensity {tag}"), &ic, &ig, 1e-4);

    let (pc, pg) = (cpu.drain_probes(), gpu.drain_probes());
    assert_eq!((pc.steps, pc.pixels), (pg.steps, pg.pixels));
    compare(&format!("probe field {tag}"), &pc.field, &pg.field, 1e-4);
    compare(&format!("probe intensity {tag}"), &pc.intensity, &pg.intensity, 1e-4);

    for divisor in [1, 2, 4] {
        let p = CaptureParams { divisor, field_brightness: 3.0, intensity_brightness: 5.0, with_intensity: true };
        let (a, b) = (cpu.capture(&p), gpu.capture(&p));
        assert_eq!(a.step, b.step);
        for (label, x, y) in [("field", &a.field, &b.field), ("intensity", a.intensity.as_ref().unwrap(), b.intensity.as_ref().unwrap())] {
            assert_eq!(x.len(), y.len());
            let off = x.iter().zip(y.iter()).filter(|(p, q)| p != q).count();
            let big = x.iter().zip(y.iter()).filter(|(p, q)| (**p as i32 - **q as i32).abs() > 1).count();
            assert_eq!(big, 0, "{label} index off by more than one, {tag} /{divisor}");
            assert!(off * 200 <= x.len(), "{label} indices differ in {off} of {} ({tag} /{divisor})", x.len());
        }
    }
}

#[test]
fn nine_point_open_edges_with_a_rim() {
    if let Some(c) = ctx() {
        run_case(&c, false, EdgeMode::Open, 12, 150);
    }
}

#[test]
fn nine_point_reflective_without_a_rim() {
    if let Some(c) = ctx() {
        run_case(&c, false, EdgeMode::Reflective, 0, 150);
    }
}

#[test]
fn fourth_order_with_sub_steps_open_edges() {
    if let Some(c) = ctx() {
        run_case(&c, true, EdgeMode::Open, 8, 120);
    }
}

#[test]
fn fourth_order_reflective() {
    if let Some(c) = ctx() {
        run_case(&c, true, EdgeMode::Reflective, 0, 120);
    }
}

#[test]
fn reset_returns_to_the_start() {
    let Some(c) = ctx() else { return };
    let scene = SceneData::new(&rich_pixels(40, 40), &SceneSettings { rim: 4, damping_edge: -4, edges: EdgeMode::Open });
    let mut g = GpuEngine::new(c, &scene, opts(false), emitters(), true).unwrap();
    let mut a = vec![0.0; 1600];
    for _ in 0..70 {
        g.step();
    }
    g.copy_planes(Some(&mut a), None);
    g.reset();
    for _ in 0..70 {
        g.step();
    }
    let mut b = vec![0.0; 1600];
    g.copy_planes(Some(&mut b), None);
    assert_eq!(a, b, "a reset engine repeats itself exactly");
}

#[test]
fn a_run_on_the_gpu_matches_the_cpu_run() {
    use wavedude_core::runs::*;
    let Some(c) = ctx() else { return };
    let mut p = Project::default();
    p.scene.width = 120;
    p.scene.height = 80;
    p.simulation.steps = 120;
    p.simulation.visualize_every = 4;
    p.display.intensity.preview = true;
    let mut probe = Probe::new("P", 60, 40);
    probe.layer = ProbeLayer::Field;
    p.probes.push(probe);
    let pixels = compose_scene(&p).unwrap();
    let spec = RunSpec::create(&p, &pixels, PreviewQuality { resolution_divisor: 2, frame_divisor: 1 });
    let mut cpu = SimulationRun::start(spec.clone());
    let mut gpu = SimulationRun::start_with(spec, wavedude_gpu::gpu_builder(c));
    cpu.wait();
    gpu.wait();
    assert_eq!(cpu.stored(), gpu.stored());
    let (a, b) = (cpu.frame(29).unwrap(), gpu.frame(29).unwrap());
    let off = a.field.iter().zip(&b.field).filter(|(x, y)| x != y).count();
    assert!(off * 100 <= a.field.len(), "{off} of {} indices differ", a.field.len());
    let (ta, tb) = (cpu.traces(), gpu.traces());
    assert_eq!(ta[0].series.len(), tb[0].series.len());
    compare("run probe", &ta[0].series, &tb[0].series, 1e-4);
}
