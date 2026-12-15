use std::sync::atomic::AtomicBool;
use wavedude_core::engine::ScenePixels;
use wavedude_core::export::*;
use wavedude_core::model::*;
use wavedude_core::probes::ProbeTrace;
use wavedude_core::rendering::scheme::shipped_by_name;

#[test]
fn the_outline_lights_up_only_where_the_index_changes() {
    let mut p = ScenePixels::blank(20, 10, 100);
    for y in 0..10 {
        for x in 10..20 {
            p.set_bgra(x, y, [0, 0, 150, 255]);
        }
    }
    let o = scene_outline(&p);
    assert_eq!(o[5 * 20 + 2], 0);
    assert_eq!(o[5 * 20 + 17], 0);
    assert!(o[5 * 20 + 9] > 20 && o[5 * 20 + 10] > 20);
}

#[test]
fn applying_the_outline_blends_towards_white() {
    let mut px = vec![0u8, 0, 0, 255, 100, 100, 100, 255];
    apply_outline(&mut px, &[255, 0], 1.0);
    assert_eq!(&px[0..4], &[255, 255, 255, 255]);
    assert_eq!(&px[4..8], &[100, 100, 100, 255]);
    let mut q = vec![0u8, 0, 0, 255];
    apply_outline(&mut q, &[100], 1.0);
    assert!(q[0] > 90 && q[0] < 110);
}

#[test]
fn float_colouring_of_zero_is_the_middle_of_the_gradient() {
    let s = shipped_by_name("Default field").unwrap();
    let look = FloatLook::new(&s, -0.05, 30.0);
    let mut out = [0u8; 4];
    look.field_rgba(&[0.0], &mut out);
    assert_eq!(out, [0, 0, 0, 255]);
    look.field_rgba(&[10.0], &mut out);
    assert_eq!(out, [255, 255, 255, 255]);
}

#[test]
fn csv_has_a_header_semicolons_and_a_decimal_point() {
    let mut t = ProbeTrace {
        name: "P".into(),
        kind: ProbeKind::Point,
        detector: Detector::Standard,
        layer: ProbeLayer::Field,
        measurement: Measurement::Amplitude,
        shows_profile: false,
        series: vec![0.5, -1.25],
        profiles: vec![],
        pixels: vec![(0, 0)],
    };
    assert_eq!(probe_csv(&t), "step;value\n0;0.5\n1;-1.25\n");
    t.shows_profile = true;
    t.pixels = vec![(0, 0), (1, 0)];
    t.profiles = vec![vec![1.0, 2.5]];
    assert_eq!(probe_csv(&t), "frame;p0;p1\n0;1;2.5\n");
}

#[test]
fn a_png_sequence_has_one_file_per_frame_and_layer() {
    let mut p = Project::new();
    p.scene.width = 40;
    p.scene.height = 30;
    p.scene.damping_edge = -6;
    p.simulation.steps = 20;
    p.simulation.visualize_every = 5;
    p.add_source(20, 15);
    p.normalize();
    let dir = std::env::temp_dir().join(format!("wavedude_export_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let opts = ExportOptions { field: true, intensity: true, from_frame: 1, to_frame: 0, outline: true, folder: dir.clone(), base_name: "t".into() };
    let n = export_png_sequence(&p, &opts, &|_, _| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(n, 6); // frames 1,2,3 of 4, two layers
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names.len(), 6);
    assert!(names[0].starts_with("t_field_") || names[0].starts_with("t_intensity_"));
    let bytes = std::fs::read(dir.join(&names[0])).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cancelled_export_stops() {
    let mut p = Project::new();
    p.scene.width = 40;
    p.scene.height = 30;
    p.simulation.steps = 50;
    p.add_source(20, 15);
    p.normalize();
    let dir = std::env::temp_dir().join(format!("wavedude_export_cancel_{}", std::process::id()));
    let opts = ExportOptions { field: true, intensity: false, from_frame: 0, to_frame: 0, outline: false, folder: dir.clone(), base_name: "c".into() };
    let r = export_png_sequence(&p, &opts, &|_, _| {}, &AtomicBool::new(true));
    assert!(r.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
