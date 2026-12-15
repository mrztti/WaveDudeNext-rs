use std::sync::atomic::AtomicBool;
use wavedude_core::model::*;
use wavedude_core::runs::*;

fn tiny() -> Project {
    let mut p = Project::new();
    p.seed = 3;
    p.scene.width = 64;
    p.scene.height = 48;
    p.scene.damping_edge = -8;
    p.simulation.steps = 60;
    p.simulation.visualize_every = 2;
    let i = p.add_source(32, 24);
    p.sources[i].frequency = 120.0;
    p.normalize();
    p
}

fn spec(p: &Project, q: PreviewQuality) -> RunSpec {
    RunSpec::create(p, &compose_scene(p).unwrap(), q)
}

#[test]
fn frame_counts_round_up() {
    let mut p = tiny();
    assert_eq!(spec(&p, PreviewQuality::default()).frame_count(), 30);
    p.simulation.steps = 10;
    p.simulation.visualize_every = 3;
    assert_eq!(spec(&p, PreviewQuality::default()).frame_count(), 4);
}

#[test]
fn store_size_follows_resolution_frames_and_layers() {
    let p = tiny();
    let s = spec(&p, PreviewQuality::default());
    assert!(s.track_intensity, "the intensity picture is on by default");
    assert_eq!(s.store_bytes(), 30 * 2 * 64 * 48);
    let half = spec(&p, PreviewQuality { resolution_divisor: 2, frame_divisor: 2 });
    assert_eq!((half.out_width, half.out_height), (32, 24));
    assert_eq!(half.stored_frames(), 15);
    assert_eq!(half.store_bytes(), 15 * 2 * 32 * 24);
    let mut q = tiny();
    q.display.intensity.preview = false;
    assert_eq!(spec(&q, PreviewQuality::default()).layers(), 1);
}

#[test]
fn the_quality_fitting_the_budget_is_the_mildest_one() {
    let q = PreviewQuality::fitting(1000, 1920, 1080, 2, usize::MAX);
    assert_eq!(q, PreviewQuality { resolution_divisor: 1, frame_divisor: 1 });
    let need_full = 1000 * 2 * 1920 * 1080;
    let q = PreviewQuality::fitting(1000, 1920, 1080, 2, need_full / 3);
    assert!(q.resolution_divisor > 1 || q.frame_divisor > 1);
    let bytes = ((1000 + q.frame_divisor - 1) / q.frame_divisor) * 2 * (1920 / q.resolution_divisor) * (1080 / q.resolution_divisor);
    assert!(bytes <= need_full / 3);
}

#[test]
fn a_run_stores_every_frame_and_completes() {
    let p = tiny();
    let mut run = SimulationRun::start(spec(&p, PreviewQuality::default()));
    run.wait();
    assert_eq!(run.state(), RunState::Completed);
    assert_eq!(run.step(), 60);
    assert_eq!(run.stored(), 30);
    let f = run.frame(5).unwrap();
    assert_eq!(f.step, 10);
    assert_eq!(f.field.len(), 64 * 48);
    assert!(f.intensity.is_some());
    // the source's pixel moved away from the palette's zero point
    assert!(run.frame(29).unwrap().field.iter().any(|&v| v != 127));
}

#[test]
fn a_scratch_frame_is_the_run_s_frame() {
    let p = tiny();
    let s = spec(&p, PreviewQuality::default());
    let mut run = SimulationRun::start(s.clone());
    run.wait();
    let cancel = AtomicBool::new(false);
    for k in [0usize, 7, 29] {
        let r = scratch_frame(&s, k, &cancel).unwrap();
        let f = run.frame(k).unwrap();
        assert_eq!(r.frame.field, f.field, "frame {}", k);
        assert_eq!(r.frame.intensity, f.intensity);
    }
}

#[test]
fn reduced_frames_are_stored_every_other_time() {
    let p = tiny();
    let mut run = SimulationRun::start(spec(&p, PreviewQuality { resolution_divisor: 2, frame_divisor: 2 }));
    run.wait();
    assert_eq!(run.stored(), 15);
    let f = run.frame(7).unwrap(); // timeline frame 7 -> stored frame 3 (step 12)
    assert_eq!(f.step, 12);
    assert_eq!(f.field.len(), 32 * 24);
}

#[test]
fn a_run_can_be_stopped() {
    let mut p = tiny();
    p.simulation.steps = 2_000_000;
    p.scene.width = 200;
    p.scene.height = 200;
    p.normalize();
    let mut run = SimulationRun::start(spec(&p, PreviewQuality { resolution_divisor: 4, frame_divisor: 4 }));
    std::thread::sleep(std::time::Duration::from_millis(100));
    run.stop();
    run.wait();
    assert_eq!(run.state(), RunState::Stopped);
    assert!(run.step() < 2_000_000);
}

#[test]
fn a_run_records_probe_traces() {
    let mut p = tiny();
    p.add_probe(40, 24, Detector::Standard);
    let mut run = SimulationRun::start(spec(&p, PreviewQuality::default()));
    run.wait();
    let t = run.traces();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].series.len(), 60);
}

#[test]
fn composing_a_scene_paints_the_parts_into_the_blank_canvas() {
    let mut p = tiny();
    let i = p.add_part(PartKind::Rectangle, 20, 20);
    p.parts[i].set_num("Length", 10.0);
    p.parts[i].set_num("Width", 10.0);
    p.parts[i].set_num("Mirror", 1.0);
    let s = compose_scene(&p).unwrap();
    assert_eq!((s.width, s.height), (64, 48));
    assert_eq!(s.get_bgra(20, 20)[2], 0);
    assert_eq!(s.get_bgra(40, 40)[2], 100);
}

#[test]
fn an_image_scene_takes_its_size_and_pixels_from_the_picture() {
    let mut data = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut data, 5, 3);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let mut px = Vec::new();
        for i in 0..15u8 {
            px.extend_from_slice(&[150, i, 7]); // red 150 (index 1.5), green i, blue 7
        }
        w.write_image_data(&px).unwrap();
    }
    let mut p = tiny();
    p.scene.mode = SceneMode::Image;
    p.scene.image_data = data;
    let s = compose_scene(&p).unwrap();
    assert_eq!((s.width, s.height), (5, 3));
    assert_eq!(s.get_bgra(2, 1), [7, 7, 150, 255]);
}
