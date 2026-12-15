use wavedude_core::engine::*;
use wavedude_core::model::*;

fn blank(w: usize, h: usize) -> ScenePixels {
    ScenePixels::blank(w, h, 100)
}

fn scene(w: usize, h: usize, rim: i32, edges: EdgeMode) -> SceneData {
    SceneData::new(&blank(w, h), &SceneSettings { rim, damping_edge: -rim, edges })
}

fn opts(fourth: bool) -> EngineOptions {
    EngineOptions { fourth_order: fourth, time_decay: 10.0, intensity_scale: 1.0, source_frequency_scale: 2.0 }
}

#[test]
fn sub_steps_follow_the_stability_limit() {
    assert_eq!(sub_steps(1.0, false), 1);
    assert_eq!(sub_steps(1.0, true), 3);
    assert_eq!(sub_steps(4.0, true), 5);
    assert_eq!(sub_steps(1e-6, true), 1);
}

#[test]
fn background_index_gives_c2_and_mirrors_are_slow() {
    let mut p = ScenePixels::blank(8, 8, 100);
    p.set_bgra(3, 3, [0, 0, 0, 255]); // red 0: mirror
    p.set_bgra(4, 4, [0, 0, 200, 255]); // red 200: n = 2
    let s = SceneData::new(&p, &SceneSettings { rim: 0, damping_edge: 0, edges: EdgeMode::Reflective });
    assert!((s.c2_at(0, 0) - 1.0).abs() < 1e-6);
    assert!((s.c2_at(3, 3) - 1e-6).abs() < 1e-9);
    assert!((s.c2_at(4, 4) - 0.25).abs() < 1e-6);
    assert_eq!(s.max_c2(), 1.0);
}

#[test]
fn blue_channel_is_damping_and_green_marks_image_sources() {
    let mut p = ScenePixels::blank(8, 8, 100);
    p.set_bgra(2, 2, [255, 0, 100, 255]); // blue 255: fully absorbing
    p.set_bgra(5, 5, [0, 128, 100, 255]);
    let s = SceneData::new(&p, &SceneSettings { rim: 0, damping_edge: 0, edges: EdgeMode::Reflective });
    assert!((s.damping_at(2, 2) - 0.0).abs() < 1e-6);
    assert!((s.damping_at(0, 0) - 1.0).abs() < 1e-6);
    assert_eq!(s.image_sources().len(), 1);
    assert_eq!((s.image_sources()[0].x, s.image_sources()[0].y, s.image_sources()[0].level), (5, 5, 128));
}

#[test]
fn the_rim_rises_quadratically_to_half_a_step_at_the_outer_ring() {
    let s = scene(20, 20, 10, EdgeMode::Open);
    assert_eq!(s.rim(), 10);
    // canvas cells keep full amplitude
    assert!((s.damping_at(0, 0) - 1.0).abs() < 1e-6);
    // outermost rim cell: 1 - 0.5 * 1^2
    assert!((s.damping_at(-10, 5) - 0.5).abs() < 1e-6);
    // innermost rim cell: into = 1/10
    assert!((s.damping_at(-1, 5) - (1.0 - 0.5 * 0.01)).abs() < 1e-6);
    // rim cells copy the edge cell's index
    assert!((s.c2_at(-10, 5) - 1.0).abs() < 1e-6);
    // corners are damped from both sides: the stronger side decides
    assert!(s.damping_at(-10, -10) <= 0.5 + 1e-6);
}

#[test]
fn a_positive_damping_edge_is_a_band_inside_the_canvas() {
    let s = SceneData::new(&blank(40, 40), &SceneSettings { rim: 0, damping_edge: 10, edges: EdgeMode::Reflective });
    assert!(s.damping_at(0, 20) < s.damping_at(5, 20));
    assert!((s.damping_at(20, 20) - 1.0).abs() < 1e-6);
}

#[test]
fn a_wave_cannot_outrun_the_stencil() {
    let mut e = WaveSimulator::new(scene(101, 101, 16, EdgeMode::Open), opts(false), vec![Emitter::continuous(50, 50, 255.0, 1.0)]);
    for _ in 0..20 {
        e.step();
    }
    assert_eq!(e.steps_done(), 20);
    assert!(e.field_at(50, 50).abs() > 0.0);
    assert_eq!(e.field_at(50 + 25, 50), 0.0);
    assert_eq!(e.field_at(50, 50 - 25), 0.0);
    for _ in 0..80 {
        e.step();
    }
    assert!(e.field_at(50 + 25, 50).abs() > 1e-6);
}

#[test]
fn the_field_is_symmetric_about_a_centred_source() {
    for fourth in [false, true] {
        let mut e = WaveSimulator::new(scene(81, 81, 16, EdgeMode::Open), opts(fourth), vec![Emitter::continuous(40, 40, 120.0, 1.0)]);
        for _ in 0..90 {
            e.step();
        }
        let a = e.field_at(40 + 12, 40);
        assert!(a.abs() > 1e-5);
        for (dx, dy) in [(-12, 0), (0, 12), (0, -12)] {
            let b = e.field_at(40 + dx, 40 + dy);
            assert!((a - b).abs() <= 1e-4 * a.abs().max(1e-3), "{} {} fourth={}", a, b, fourth);
        }
    }
}

#[test]
fn stepping_is_deterministic() {
    let mk = || WaveSimulator::new(scene(60, 40, 8, EdgeMode::Open), opts(true), vec![Emitter::continuous(20, 20, 150.0, 0.7)]);
    let (mut a, mut b) = (mk(), mk());
    for _ in 0..60 {
        a.step();
        b.step();
    }
    for y in 0..40 {
        for x in 0..60 {
            assert_eq!(a.field_at(x, y), b.field_at(x, y));
            assert_eq!(a.intensity_at(x, y), b.intensity_at(x, y));
        }
    }
}

#[test]
fn open_edges_with_a_rim_absorb_what_a_wall_would_keep() {
    let pulse = |w: usize, rim: i32, edges: EdgeMode| {
        let mut em = Emitter::continuous(w / 2, w / 2, 160.0, 1.0);
        em.mode = SourceMode::Pulsed;
        em.pulse_shape = PulseShape::Gaussian;
        em.pulse_width = 3.0;
        em.off_width = 10_000.0;
        let mut e = WaveSimulator::new(scene(w, w, rim, edges), opts(false), vec![em]);
        for _ in 0..500 {
            e.step();
        }
        let mut sum = 0.0f64;
        for y in 0..w as i32 {
            for x in 0..w as i32 {
                let v = e.field_at(x, y) as f64;
                sum += v * v;
            }
        }
        sum
    };
    let walled = pulse(80, 0, EdgeMode::Reflective);
    let open = pulse(80, 32, EdgeMode::Open);
    assert!(walled > 1e-6, "the walls keep the energy ({})", walled);
    assert!(open < 0.1 * walled, "open {} walled {}", open, walled);
}

#[test]
fn a_reflective_wall_keeps_the_field_in_and_zero_outside() {
    let mut e = WaveSimulator::new(scene(40, 40, 0, EdgeMode::Reflective), opts(false), vec![Emitter::continuous(20, 20, 200.0, 1.0)]);
    for _ in 0..200 {
        e.step();
    }
    let mut max = 0.0f32;
    for y in 0..40 {
        for x in 0..40 {
            assert!(e.field_at(x, y).is_finite());
            max = max.max(e.field_at(x, y).abs());
        }
    }
    assert!(max > 0.01 && max < 1000.0, "{}", max);
}

#[test]
fn intensity_is_zero_before_the_wave_arrives_and_positive_near_the_source() {
    let mut e = WaveSimulator::new(scene(101, 101, 16, EdgeMode::Open), opts(false), vec![Emitter::continuous(50, 50, 255.0, 1.0)]);
    for _ in 0..40 {
        e.step();
    }
    assert!(e.intensity_at(55, 50) > 0.0);
    assert_eq!(e.intensity_at(50 + 60, 50), 0.0);
    assert!(e.intensity_at(55, 50) >= 0.0);
}

#[test]
fn a_mirror_pixel_blocks_the_wave() {
    let mut p = blank(100, 60);
    for y in 0..60 {
        p.set_bgra(60, y, [0, 0, 0, 255]); // a mirror wall across the canvas
    }
    let s = SceneData::new(&p, &SceneSettings { rim: 16, damping_edge: -16, edges: EdgeMode::Open });
    let mut e = WaveSimulator::new(s, opts(false), vec![Emitter::continuous(30, 30, 200.0, 1.0)]);
    for _ in 0..150 {
        e.step();
    }
    let before = e.field_at(55, 30).abs();
    let behind = e.field_at(80, 30).abs();
    assert!(before > 0.01, "{}", before);
    assert!(behind < 0.05 * before, "behind {} before {}", behind, before);
}

#[test]
fn a_detached_source_stops_driving_after_its_fade() {
    let mut em = Emitter::continuous(30, 30, 200.0, 1.0);
    em.detach_after = 10;
    let mut e = WaveSimulator::new(scene(61, 61, 16, EdgeMode::Open), opts(false), vec![em]);
    for _ in 0..400 {
        e.step();
    }
    // the field has radiated away: nothing is driven any more
    let mut max = 0.0f32;
    for y in 0..61 {
        for x in 0..61 {
            max = max.max(e.field_at(x, y).abs());
        }
    }
    assert!(max < 0.01, "{}", max);
}

#[test]
fn reset_returns_to_the_first_step() {
    let mut e = WaveSimulator::new(scene(40, 40, 8, EdgeMode::Open), opts(true), vec![Emitter::continuous(20, 20, 150.0, 1.0)]);
    for _ in 0..30 {
        e.step();
    }
    let at30 = e.field_at(25, 20);
    e.reset();
    assert_eq!(e.steps_done(), 0);
    assert_eq!(e.field_at(25, 20), 0.0);
    for _ in 0..30 {
        e.step();
    }
    assert_eq!(e.field_at(25, 20), at30);
}

#[test]
fn the_pulse_envelope_is_continuous_and_ordered() {
    let mut em = Emitter::continuous(0, 0, 100.0, 1.0);
    em.mode = SourceMode::Pulsed;
    em.pulse_shape = PulseShape::SmoothedSquare;
    em.pulse_width = 20.0;
    em.off_width = 2.0;
    // inside the burst the envelope is near 1, in the middle of the gap it is low, never above 1
    assert!(em.envelope(10.0) > 0.95);
    assert!(em.envelope(21.0) < 0.5);
    for i in 0..400 {
        let v = em.envelope(i as f64 * 0.1);
        assert!((0.0..=1.0 + 1e-9).contains(&v));
    }
    let mut g = Emitter::continuous(0, 0, 100.0, 1.0);
    g.mode = SourceMode::Pulsed;
    g.pulse_shape = PulseShape::Gaussian;
    g.pulse_width = 12.0;
    g.off_width = 4.0;
    assert!((g.envelope(6.0) - 1.0).abs() < 1e-9);
    assert!(g.envelope(0.0) < 0.02);
    assert!(g.envelope(6.0) > g.envelope(3.0));
}

#[test]
fn emitters_from_a_project_use_seeded_streams() {
    let mut p = Project::new();
    p.seed = 5;
    let i = p.add_source(100, 100);
    p.sources[i].array.size_x = 3;
    let a = emitters_from_project(&p);
    let b = emitters_from_project(&p);
    assert_eq!(a.len(), 3);
    assert_eq!(a.iter().map(|e| e.seed).collect::<Vec<_>>(), b.iter().map(|e| e.seed).collect::<Vec<_>>());
    assert!(a.iter().all(|e| e.seed != 0));
    p.sources[i].enabled = false;
    assert!(emitters_from_project(&p).is_empty());
}
