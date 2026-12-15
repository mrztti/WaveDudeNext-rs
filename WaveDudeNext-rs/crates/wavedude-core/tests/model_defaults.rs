use wavedude_core::model::*;

#[test]
fn scene_defaults_and_clamps() {
    let mut s = Scene::default();
    assert_eq!((s.width, s.height), (1920, 1080));
    assert_eq!(s.damping_edge, -32);
    assert_eq!(s.edges, EdgeMode::Open);
    assert_eq!(s.refractive_index, 1.0);
    assert!(s.object_sources && !s.image_sources);
    assert_eq!(s.rim(), 32);
    assert!(s.has_rim());
    s.width = 1;
    s.height = 99999;
    s.damping_edge = -100000;
    s.refractive_index = 9.0;
    s.normalize();
    assert_eq!((s.width, s.height), (8, 16384));
    assert_eq!(s.damping_edge, -8192);
    assert_eq!(s.refractive_index, 2.55);
    s.damping_edge = 12;
    assert_eq!(s.rim(), 0);
    assert!(!s.has_rim());
}

#[test]
fn simulation_defaults_and_clamps() {
    let mut s = Simulation::default();
    assert_eq!(s.steps, 2500);
    assert_eq!(s.visualize_every, 2);
    assert!(s.fourth_order_laplacian);
    assert_eq!((s.wave_speed, s.time_decay, s.source_frequency_scale, s.intensity_scale), (1.0, 10.0, 2.0, 1.0));
    s.steps = 0;
    s.visualize_every = 5000;
    s.time_decay = 500.0;
    s.intensity_scale = 0.0;
    s.normalize();
    assert_eq!(s.steps, 1);
    assert_eq!(s.visualize_every, 1000);
    assert_eq!(s.time_decay, 100.0);
    assert_eq!(s.intensity_scale, 1e-7);
}

#[test]
fn wavelength_follows_the_frequency_level() {
    let w = Simulation::wavelength(255.0, 1.0, 2.0);
    assert!((w - 2.0 * std::f64::consts::PI).abs() < 1e-9);
    let half = Simulation::wavelength(127.5, 1.0, 2.0);
    assert!((half - 2.0 * w).abs() < 1e-9);
    assert!(Simulation::wavelength(0.0, 1.0, 2.0).is_nan());
    assert!((Simulation::wavelength(255.0, 3.0, 2.0) - 3.0 * w).abs() < 1e-9);
}

#[test]
fn display_defaults() {
    let d = Display::default();
    assert_eq!(d.field.color_scheme, "Default field");
    assert_eq!(d.field.black_level, -0.05);
    assert_eq!(d.intensity.color_scheme, "Default intensity");
    assert_eq!(d.field.brightness, 30.0);
    assert_eq!((d.video.fps, d.video.quality), (60, 85));
    assert!(d.field.overlay_in_export);
    assert!(d.probe_graphs_in_export && d.probe_markers_in_export && !d.source_markers_in_export);
}

#[test]
fn display_clamps_and_export_range() {
    let mut d = Display::default();
    d.field.brightness = 0.0;
    d.field.black_level = -50.0;
    d.field.overlay_gain = 99.0;
    d.video.fps = 1000;
    d.export_from = 10;
    d.export_to = 5;
    d.normalize();
    assert_eq!(d.field.brightness, 1e-4);
    assert_eq!(d.field.black_level, -10.0);
    assert_eq!(d.field.overlay_gain, 5.0);
    assert_eq!(d.video.fps, 240);
    assert_eq!(d.export_to, 0);
}

#[test]
fn source_defaults_and_clamps() {
    let mut s = Source::new("Source 1", 5, 6);
    assert_eq!((s.frequency, s.amplitude, s.phase), (100.0, 100.0, 0.0));
    assert_eq!(s.mode, SourceMode::Continuous);
    assert_eq!(s.pulse_shape, PulseShape::Gaussian);
    assert_eq!(s.detach_after, -1);
    s.frequency = 1000.0;
    s.amplitude = -5.0;
    s.phase = 270.0;
    s.pulse_width = 0.0;
    s.detach_after = -50;
    s.normalize();
    assert_eq!((s.frequency, s.amplitude, s.phase), (255.0, 0.0, 180.0));
    assert_eq!(s.pulse_width, 1.0);
    assert_eq!(s.detach_after, -1);
}

#[test]
fn single_source_gives_one_element_at_its_position() {
    let s = Source::new("Source 1", 100, 50);
    let e = s.elements(1234);
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].x, e[0].y), (100, 50));
    assert_eq!(e[0].frequency, 100.0);
}

#[test]
fn array_elements_form_a_centred_grid() {
    let mut s = Source::new("Array", 100, 100);
    s.array.size_x = 3;
    s.array.size_y = 2;
    s.array.spacing_x = 10.0;
    s.array.spacing_y = 20.0;
    let e = s.elements(1);
    assert_eq!(e.len(), 6);
    let mut xs: Vec<i32> = e.iter().map(|e| e.x).collect();
    xs.sort();
    xs.dedup();
    assert_eq!(xs, vec![90, 100, 110]);
    let mut ys: Vec<i32> = e.iter().map(|e| e.y).collect();
    ys.sort();
    ys.dedup();
    assert_eq!(ys, vec![90, 110]);
}

#[test]
fn rotated_array_turns_about_the_source() {
    let mut s = Source::new("Row", 100, 100);
    s.array.size_x = 2;
    s.array.spacing_x = 40.0;
    s.array.angle = 90.0;
    s.normalize();
    let e = s.elements(1);
    let mut ys: Vec<i32> = e.iter().map(|e| e.y).collect();
    ys.sort();
    assert_eq!(ys, vec![80, 120]);
    assert!(e.iter().all(|e| e.x == 100));
}

#[test]
fn random_elements_are_reproducible_and_depend_on_the_seed() {
    let mut s = Source::new("Cloud", 200, 200);
    s.array.size_x = 5;
    s.array.size_y = 5;
    s.array.random_position = 4.0;
    s.array.random_frequency = 10.0;
    let a = s.elements(7);
    let b = s.elements(7);
    let c = s.elements(8);
    assert_eq!(a, b);
    assert_ne!(a, c);
    for e in &a {
        assert!(e.frequency >= 90.0 - 1e-9 && e.frequency <= 110.0 + 1e-9);
    }
}

#[test]
fn probe_defaults() {
    let p = Probe::new("Probe 1", 10, 20);
    assert!(p.active);
    assert_eq!(p.layer, ProbeLayer::Field);
    assert_eq!(p.kind, ProbeKind::Point);
    assert_eq!(p.sensitivity, 20.0);
    assert_eq!(p.bin_size, 4);
    assert_eq!(p.window, 500);
    assert_eq!((p.box_width, p.box_height), (400, 200));
    assert_eq!(p.decades, 6);
    assert!(p.box_attached());
}

#[test]
fn detectors_force_a_line_probe_of_integrated_intensity() {
    let mut p = Probe::new("Detector 1", 0, 0);
    p.detector = Detector::Counting;
    p.normalize();
    assert_eq!(p.kind, ProbeKind::Line);
    assert_eq!(p.layer, ProbeLayer::Intensity);
    assert_eq!(p.measurement, Measurement::IntegratedValue);
    assert!(!p.shows_profile());
    p.detector = Detector::Imaging;
    p.normalize();
    assert!(p.shows_profile());
    // going back to standard keeps what the detector set
    p.detector = Detector::Standard;
    p.normalize();
    assert_eq!(p.kind, ProbeKind::Line);
    assert_eq!(p.layer, ProbeLayer::Intensity);
    assert!(p.shows_profile());
}

#[test]
fn field_probes_measure_amplitude_on_a_linear_scale() {
    let mut p = Probe::new("P", 0, 0);
    p.layer = ProbeLayer::Field;
    p.measurement = Measurement::Value;
    p.y_scale = ValueScale::Logarithmic;
    p.normalize();
    assert_eq!(p.measurement, Measurement::Amplitude);
    assert_eq!(p.y_scale, ValueScale::Linear);
}

#[test]
fn probe_clamps() {
    let mut p = Probe::new("P", 0, 0);
    p.sensitivity = -1.0;
    p.bin_size = 99;
    p.window = 1;
    p.decades = 40;
    p.box_size = BoxSize::Custom;
    p.box_width = 1;
    p.box_height = 1;
    p.y_min = 2.0;
    p.y_max = 1.0;
    p.normalize();
    assert_eq!(p.sensitivity, 0.0);
    assert_eq!(p.bin_size, 20);
    assert_eq!(p.window, 10);
    assert_eq!(p.decades, 12);
    assert_eq!((p.box_width, p.box_height), (60, 30));
    assert_eq!((p.y_min, p.y_max), (-1.0, 1.0));
}

#[test]
fn part_defaults_per_kind() {
    let r = Part::new(PartKind::Rectangle, "Rectangle 1", 10, 10);
    assert_eq!((r.num("Length"), r.num("Width")), (60.0, 60.0));
    assert_eq!(r.num("RefractiveIndex"), 1.5);
    assert!(!r.flag("Mirror"));
    assert!(r.flag("FrontCoated") && r.flag("BackCoated") && r.flag("SidesCoated"));
    let l = Part::new(PartKind::Lens, "Lens 1", 0, 0);
    assert_eq!((l.num("Diameter"), l.num("R1"), l.num("R2"), l.num("Thickness")), (200.0, 300.0, -300.0, 40.0));
    let f = Part::new(PartKind::Fiber, "Fiber 1", 0, 0);
    assert_eq!((f.num("CoreIndex"), f.num("CoreDiameter"), f.num("CladdingIndex"), f.num("CladdingThickness")), (1.5, 20.0, 1.45, 10.0));
    assert_eq!(f.nodes.len(), 2);
    let z = Part::new(PartKind::ZonePlate, "Zone plate 1", 0, 0);
    assert_eq!((z.num("Diameter"), z.num("Thickness"), z.num("FocalLength"), z.num("DesignFrequency")), (800.0, 32.0, 600.0, 50.0));
    let b = Part::new(PartKind::BraggReflector, "B", 0, 0);
    assert_eq!((b.num("Pairs"), b.num("Index1"), b.num("Index2")), (10.0, 1.5, 2.0));
    let g = Part::new(PartKind::SimpleGrating, "G", 0, 0);
    assert!(g.flag("Mirror"));
    assert_eq!((g.num("Columns"), g.num("Rows")), (1.0, 31.0));
    let fr = Part::new(PartKind::FresnelLens, "F", 0, 0);
    assert_eq!((fr.num("Diameter"), fr.num("R1"), fr.num("R2"), fr.num("Thickness"), fr.num("Zones")), (500.0, 1500.0, -1500.0, 20.0, 4.0));
    let x = Part::new(PartKind::XorGate, "X", 0, 0);
    assert_eq!((x.num("CoreIndex"), x.num("CladdingIndex"), x.num("Coating")), (2.55, 1.45, 6.0));
}

#[test]
fn every_kind_has_a_unique_element_name_and_round_trips() {
    for k in ALL_KINDS {
        assert_eq!(PartKind::from_element(k.element()), Some(k));
    }
    let mut names: Vec<_> = ALL_KINDS.iter().map(|k| k.element()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 21);
}

#[test]
fn part_clamps_and_rounds_the_index() {
    let mut p = Part::new(PartKind::Ellipse, "E", 5, 5);
    p.set_num("RefractiveIndex", 1.234567);
    assert_eq!(p.num("RefractiveIndex"), 1.23);
    p.set_num("RefractiveIndex", 7.0);
    assert_eq!(p.num("RefractiveIndex"), 2.55);
    p.set_num("Absorption", 1000.0);
    assert_eq!(p.num("Absorption"), 255.0);
    p.set_num("Coating", 100.0);
    assert_eq!(p.num("Coating"), 50.0);
    p.set_num("AbsorptionRamp", 0.0);
    assert_eq!(p.num("AbsorptionRamp"), 1.0);
    p.x = -5;
    p.normalize();
    assert_eq!(p.x, 0);
}

#[test]
fn angles_are_normalised_to_minus_180_exclusive_180_inclusive() {
    let mut p = Part::new(PartKind::Lens, "L", 0, 0);
    for (input, expect) in [(190.0, -170.0), (180.0, 180.0), (-180.0, 180.0), (360.0, 0.0), (-190.0, 170.0), (725.0, 5.0)] {
        p.angle = input;
        p.normalize();
        assert!((p.angle - expect).abs() < 1e-9, "{} -> {}", input, p.angle);
    }
}

#[test]
fn linked_rectangle_keeps_width_equal_to_length() {
    let mut p = Part::new(PartKind::Rectangle, "R", 0, 0);
    p.set_num("Linked", 1.0);
    p.set_num("Length", 90.0);
    assert_eq!(p.num("Width"), 90.0);
}

#[test]
fn polygon_sides_are_limited() {
    let mut p = Part::new(PartKind::Polygon, "P", 0, 0);
    p.set_num("Sides", 2.0);
    assert_eq!(p.num("Sides"), 3.0);
    p.set_num("Sides", 100.0);
    assert_eq!(p.num("Sides"), 64.0);
}

#[test]
fn names_are_numbered_with_the_first_free_number() {
    assert_eq!(next_name("Source", ["Source 1", "source 2"]), "Source 3");
    assert_eq!(next_name("Source", ["Source 2"]), "Source 1");
    assert_eq!(next_name("Rectangle", Vec::<&str>::new()), "Rectangle 1");
    assert_eq!(copy_name("Source 1", ["Source 1"]), "Source 1 copy");
    assert_eq!(copy_name("Source 1", ["Source 1", "Source 1 copy"]), "Source 1 copy 2");
}

#[test]
fn adding_items_names_them_and_duplicating_inserts_after() {
    let mut p = Project::new();
    p.add_source(10, 10);
    p.add_source(20, 20);
    assert_eq!(p.sources[1].name, "Source 2");
    p.add_part(PartKind::BraggReflector, 5, 5);
    assert_eq!(p.parts[0].name, "Bragg reflector 1");
    p.add_probe(1, 1, Detector::Standard);
    p.add_probe(1, 1, Detector::Imaging);
    assert_eq!(p.probes[0].name, "Probe 1");
    assert_eq!(p.probes[1].name, "Detector 1");
    assert_eq!(p.probes[1].detector, Detector::Imaging);
    let i = p.duplicate_source(0).unwrap();
    assert_eq!(i, 1);
    assert_eq!(p.sources[1].name, "Source 1 copy");
    assert_eq!(p.sources.len(), 3);
}
