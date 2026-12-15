use wavedude_core::engine::*;
use wavedude_core::model::*;
use wavedude_core::probes::*;

fn sim(w: usize, h: usize) -> WaveSimulator {
    let scene = SceneData::new(&ScenePixels::blank(w, h, 100), &SceneSettings { rim: 16, damping_edge: -16, edges: EdgeMode::Open });
    WaveSimulator::new(
        scene,
        EngineOptions { fourth_order: false, time_decay: 10.0, intensity_scale: 1.0, source_frequency_scale: 2.0 },
        vec![Emitter::continuous(w / 2, h / 2, 200.0, 1.0)],
    )
}

#[test]
fn bresenham_lines_run_from_a_to_b() {
    let l = line_pixels(0, 0, 5, 0, 10, 10);
    assert_eq!(l, vec![(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0)]);
    let d = line_pixels(0, 0, 3, 3, 10, 10);
    assert_eq!(d, vec![(0, 0), (1, 1), (2, 2), (3, 3)]);
    let r = line_pixels(4, 0, 0, 0, 10, 10);
    assert_eq!(r.first(), Some(&(4, 0)));
    assert_eq!(r.last(), Some(&(0, 0)));
    let clipped = line_pixels(-3, 0, 3, 0, 10, 10);
    assert_eq!(clipped, vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
}

#[test]
fn a_poisson_process_has_the_right_mean_and_dispersion() {
    let n = 2000;
    let counts: Vec<f64> = (0..n).map(|i| PoissonProcess::new(7, i as u64).count_at(12.0) as f64).collect();
    let mean = counts.iter().sum::<f64>() / n as f64;
    let var = counts.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / n as f64;
    assert!((mean - 12.0).abs() < 0.4, "mean {}", mean);
    assert!((var - 12.0).abs() < 1.5, "variance {}", var);
}

#[test]
fn counts_never_fall_and_asking_once_equals_asking_often() {
    let mut a = PoissonProcess::new(3, 9);
    let mut last = 0;
    for k in 1..=50 {
        let c = a.count_at(k as f64 * 0.7);
        assert!(c >= last);
        last = c;
    }
    let mut b = PoissonProcess::new(3, 9);
    assert_eq!(b.count_at(50.0 * 0.7), last);
    let mut c = PoissonProcess::new(3, 9);
    assert_eq!(c.count_at(0.0), 0);
}

#[test]
fn a_huge_expectation_is_handled_by_the_normal_approximation() {
    let mut p = PoissonProcess::new(1, 1);
    let c = p.count_at(1e7) as f64;
    assert!((c - 1e7).abs() < 5.0 * 1e7f64.sqrt() + 5.0, "{}", c);
}

#[test]
fn a_point_probe_records_one_value_per_step() {
    let mut s = sim(60, 60);
    let mut probe = Probe::new("P", 40, 30);
    probe.normalize();
    let mut c = ProbeCollector::new(&[probe], 60, 60, 40, 2, 1);
    for i in 0..40 {
        s.step();
        c.sample(&s, i);
        if i == 0 {
            // the first value is the engine's field after the first step
            assert_eq!(c.traces()[0].series[0], s.field_at(40, 30));
        }
    }
    let t = c.into_traces().remove(0);
    assert_eq!(t.series.len(), 40);
    assert!(t.series.iter().any(|v| v.abs() > 0.0));
    assert!(!t.shows_profile);
}

#[test]
fn a_line_probe_records_one_profile_per_frame() {
    let mut s = sim(60, 60);
    let mut probe = Probe::new("L", 10, 30);
    probe.kind = ProbeKind::Line;
    probe.bx = 50;
    probe.by = 30;
    probe.normalize();
    let mut c = ProbeCollector::new(&[probe], 60, 60, 41, 4, 1);
    for i in 0..41 {
        s.step();
        c.sample(&s, i);
    }
    let t = c.into_traces().remove(0);
    assert_eq!(t.profiles.len(), 11); // ceil(41 / 4)
    assert!(t.profiles.iter().all(|p| p.len() == 41));
    assert!(t.shows_profile);
}

#[test]
fn integrated_intensity_only_grows_and_waits_for_start_after() {
    let mut s = sim(60, 60);
    let mut probe = Probe::new("I", 35, 30);
    probe.layer = ProbeLayer::Intensity;
    probe.measurement = Measurement::IntegratedValue;
    probe.start_after = 20;
    probe.normalize();
    let mut c = ProbeCollector::new(&[probe], 60, 60, 60, 2, 1);
    for i in 0..60 {
        s.step();
        c.sample(&s, i);
    }
    let t = c.into_traces().remove(0);
    assert!(t.series[..20].iter().all(|&v| v == 0.0));
    assert!(t.series.windows(2).all(|w| w[1] >= w[0]));
    assert!(t.series[59] > 0.0);
}

#[test]
fn inactive_probes_are_skipped() {
    let mut p = Probe::new("Off", 1, 1);
    p.active = false;
    let c = ProbeCollector::new(&[p, Probe::new("On", 1, 1)], 10, 10, 5, 1, 1);
    assert_eq!(c.traces().len(), 1);
    assert_eq!(c.traces()[0].name, "On");
}

#[test]
fn a_counting_detector_gives_whole_counts_that_are_reproducible() {
    let run = || {
        let mut s = sim(60, 60);
        let mut d = Probe::new_detector("Detector 1", 20, 30, Detector::Counting);
        d.bx = 50;
        d.by = 30;
        d.sensitivity = 50.0;
        d.normalize();
        let mut c = ProbeCollector::new(&[d], 60, 60, 120, 2, 5);
        for i in 0..120 {
            s.step();
            c.sample(&s, i);
        }
        c.into_traces().remove(0)
    };
    let (a, b) = (run(), run());
    assert_eq!(a.series, b.series);
    assert!(a.series.iter().all(|&v| v >= 0.0 && v == v.trunc()));
    assert!(a.series.iter().sum::<f32>() > 0.0);
    assert!(!a.shows_profile);
}

#[test]
fn an_imaging_detector_accumulates_binned_counts_and_never_loses_any() {
    let mut s = sim(60, 60);
    let mut d = Probe::new_detector("Detector 2", 10, 30, Detector::Imaging);
    d.bx = 50;
    d.by = 30;
    d.bin_size = 4;
    d.sensitivity = 100.0;
    d.normalize();
    let mut c = ProbeCollector::new(&[d], 60, 60, 100, 4, 5);
    for i in 0..100 {
        s.step();
        c.sample(&s, i);
    }
    let t = c.into_traces().remove(0);
    assert!(t.shows_profile);
    assert_eq!(t.profiles.len(), 25);
    for k in 1..t.profiles.len() {
        for px in 0..t.profiles[k].len() {
            assert!(t.profiles[k][px] >= t.profiles[k - 1][px]);
        }
    }
    // within a bin all pixels show the same count
    let last = t.profiles.last().unwrap();
    assert_eq!(last[0], last[3]);
}
