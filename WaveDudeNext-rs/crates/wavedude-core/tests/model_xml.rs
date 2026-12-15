use std::path::PathBuf;
use wavedude_core::model::*;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../Examples")
}

fn example_files() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(examples_dir())
        .expect("Examples folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "wdproj").unwrap_or(false))
        .collect();
    v.sort();
    v
}

#[test]
fn all_33_examples_load() {
    let files = example_files();
    assert_eq!(files.len(), 33);
    for f in files {
        let p = Project::load(&f).unwrap_or_else(|e| panic!("{}: {}", f.display(), e));
        assert_eq!(p.version, 4, "{}", f.display());
        assert!(!p.sources.is_empty(), "{} has no source", f.display());
    }
}

#[test]
fn example_01_matches_its_file() {
    let p = Project::load(&examples_dir().join("Example01_Source_Mirror_Probe.wdproj")).unwrap();
    let r = p.parts.iter().find(|p| p.name == "Rectangle 1").unwrap();
    assert_eq!(r.kind, PartKind::Rectangle);
    assert_eq!((r.x, r.y), (553, 138));
    assert_eq!(r.angle, 18.0);
    assert!(r.flag("Mirror"));
    assert_eq!((r.num("Length"), r.num("Width")), (52.0, 238.0));
    assert_eq!(p.display.field.color_scheme, "Ice and fire");
    assert_eq!(p.display.field.brightness, 70.0);
    assert_eq!(p.display.video.quality, 70);
    assert!(p.probes.iter().any(|p| p.kind == ProbeKind::Line));
}

#[test]
fn every_example_round_trips_through_save_and_load() {
    for f in example_files() {
        let a = Project::load(&f).unwrap();
        let text = a.save_string();
        let b = Project::load_str(&text).unwrap_or_else(|e| panic!("{}: {}", f.display(), e));
        assert_eq!(b.save_string(), text, "{}", f.display());
        assert_eq!(a.sources, b.sources);
        assert_eq!(a.probes, b.probes);
        assert_eq!(a.scene, b.scene);
        assert_eq!(a.simulation, b.simulation);
        assert_eq!(a.display, b.display);
        assert_eq!(a.parts.len(), b.parts.len());
    }
}

#[test]
fn the_file_is_sparse() {
    let p = Project::new();
    let text = p.save_string();
    assert!(text.contains("<Project"));
    assert!(text.contains("Version=\"4\""));
    assert!(!text.contains("Width="), "defaults are omitted: {}", text);
    assert!(!text.contains("Steps="));
    let mut q = p.clone();
    q.scene.width = 640;
    q.simulation.steps = 100;
    let t = q.save_string();
    assert!(t.contains("Width=\"640\"") && t.contains("Steps=\"100\""));
    assert!(!t.contains("Height="));
}

#[test]
fn a_populated_project_round_trips() {
    let mut p = Project::new();
    p.seed = 4711;
    p.description = "A <test> & \"more\"".into();
    p.scene.width = 800;
    p.scene.height = 600;
    p.scene.edges = EdgeMode::Reflective;
    p.scene.damping_edge = 20;
    p.simulation.fourth_order_laplacian = false;
    p.simulation.wave_speed = 0.75;
    p.display.field.brightness = 12.5;
    p.display.export_from = 3;
    p.display.export_to = 9;
    let s = p.add_source(100, 100);
    p.sources[s].mode = SourceMode::Pulsed;
    p.sources[s].pulse_shape = PulseShape::SmoothedSquare;
    p.sources[s].array.size_x = 4;
    p.sources[s].array.random_position = 3.0;
    for k in ALL_KINDS {
        p.add_part(k, 50, 60);
    }
    let i = p.add_part(PartKind::Lens, 300, 300);
    p.parts[i].angle = 33.0;
    p.parts[i].set_num("R1", 450.5);
    p.add_probe(10, 10, Detector::Standard);
    p.add_probe(20, 20, Detector::Counting);
    p.probes[0].layer = ProbeLayer::Intensity;
    p.probes[0].measurement = Measurement::Value;
    p.probes[0].y_scale = ValueScale::Logarithmic;
    p.normalize();
    let text = p.save_string();
    let q = Project::load_str(&text).unwrap();
    assert_eq!(q.seed, 4711);
    assert_eq!(q.description, p.description);
    assert_eq!(q.scene, p.scene);
    assert_eq!(q.simulation, p.simulation);
    assert_eq!(q.display, p.display);
    assert_eq!(q.sources, p.sources);
    assert_eq!(q.probes, p.probes);
    assert_eq!(q.parts.len(), p.parts.len());
    for (a, b) in p.parts.iter().zip(&q.parts) {
        assert_eq!(a.to_xml().attrs, b.to_xml().attrs, "{}", a.name);
        assert_eq!(a.kind, b.kind);
    }
    assert_eq!(q.save_string(), text);
}

#[test]
fn scene_image_bytes_survive_as_base64() {
    let mut p = Project::new();
    p.scene.mode = SceneMode::Image;
    p.scene.image_data = (0..=255u8).collect();
    let q = Project::load_str(&p.save_string()).unwrap();
    assert_eq!(q.scene.image_data, p.scene.image_data);
    assert_eq!(q.scene.mode, SceneMode::Image);
}

#[test]
fn loading_clamps_out_of_range_values() {
    let q = Project::load_str(r#"<Project Version="4" Seed="1"><Scene Width="2" Height="99999"/><Simulation Steps="0" TimeDecay="1000"/><Source Name="S" X="-5" Y="3" Frequency="900" Amplitude="500"/></Project>"#).unwrap();
    assert_eq!((q.scene.width, q.scene.height), (8, 16384));
    assert_eq!(q.simulation.steps, 1);
    assert_eq!(q.simulation.time_decay, 100.0);
    assert_eq!(q.sources[0].x, 0);
    assert_eq!(q.sources[0].frequency, 255.0);
    assert_eq!(q.sources[0].amplitude, 100.0);
}

#[test]
fn version_1_files_keep_reflective_walls_and_no_rim() {
    let q = Project::load_str(r#"<Project Version="1" Seed="1"><Scene Width="100" Height="100"/></Project>"#).unwrap();
    assert_eq!(q.scene.edges, EdgeMode::Reflective);
    assert_eq!(q.scene.damping_edge, 0);
    assert_eq!(q.version, 4);
}

#[test]
fn version_2_files_without_a_damping_edge_get_none_but_version_3_gets_the_rim() {
    let v2 = Project::load_str(r#"<Project Version="2" Seed="1"><Scene Width="100" Height="100"/></Project>"#).unwrap();
    assert_eq!(v2.scene.damping_edge, 0);
    assert_eq!(v2.scene.edges, EdgeMode::Open);
    let v3 = Project::load_str(r#"<Project Version="3" Seed="1"><Scene Width="100" Height="100"/></Project>"#).unwrap();
    assert_eq!(v3.scene.damping_edge, -32);
    let v2e = Project::load_str(r#"<Project Version="2" Seed="1"><Scene DampingEdge="-10"/></Project>"#).unwrap();
    assert_eq!(v2e.scene.damping_edge, -10);
}

#[test]
fn outline_in_export_defaults_by_file_version() {
    let old = Project::load_str(r#"<Project Version="3" Seed="1"><Display><Field Brightness="5"/><Intensity OverlayInExport="true"/></Display></Project>"#).unwrap();
    assert!(!old.display.field.overlay_in_export);
    assert!(old.display.intensity.overlay_in_export);
    let new = Project::load_str(r#"<Project Version="4" Seed="1"><Display><Field Brightness="5"/></Display></Project>"#).unwrap();
    assert!(new.display.field.overlay_in_export);
}

#[test]
fn zone_plate_defaults_by_file_version() {
    let v3 = Project::load_str(r#"<Project Version="3" Seed="1"><ZonePlate Name="Z" X="1" Y="1"/></Project>"#).unwrap();
    assert_eq!(v3.parts[0].num("Thickness"), 64.0);
    assert_eq!(v3.parts[0].num("Coating"), 32.0);
    let v3e = Project::load_str(r#"<Project Version="3" Seed="1"><ZonePlate Name="Z" X="1" Y="1" Thickness="10" Coating="0"/></Project>"#).unwrap();
    assert_eq!(v3e.parts[0].num("Thickness"), 10.0);
    assert_eq!(v3e.parts[0].num("Coating"), 0.0);
    let v4 = Project::load_str(r#"<Project Version="4" Seed="1"><ZonePlate Name="Z" X="1" Y="1"/></Project>"#).unwrap();
    assert_eq!(v4.parts[0].num("Thickness"), 32.0);
    assert_eq!(v4.parts[0].num("Coating"), 0.0);
}

#[test]
fn doctype_and_comments_are_skipped() {
    let q = Project::load_str("<?xml version=\"1.0\"?>\n<!DOCTYPE Project [ <!ELEMENT Project ANY> <!ATTLIST Project Seed CDATA #IMPLIED> ]>\n<!-- hi -->\n<Project Version=\"4\" Seed=\"9\"/>").unwrap();
    assert_eq!(q.seed, 9);
}

#[test]
fn a_foreign_document_is_refused() {
    assert!(Project::load_str("<Thing/>").is_err());
    assert!(Project::load_str("not xml at all").is_err());
}

#[test]
fn project_colour_schemes_are_read_and_found_before_shipped_ones() {
    let q = Project::load_str(r##"<Project Version="4" Seed="1"><Display><Field ColorScheme="Mine"/></Display><ColorScheme Name="Mine"><Stop At="0" Color="#000000"/><Stop At="1" Color="#FF0000"/></ColorScheme></Project>"##).unwrap();
    assert_eq!(q.color_schemes.len(), 1);
    let s = q.find_scheme("Mine").unwrap();
    assert_eq!(s.evaluate(1.0), [255, 0, 0]);
    assert!(q.find_scheme("Default field").is_some());
    assert!(q.find_scheme("Nonexistent").is_none());
}

#[test]
fn fiber_nodes_outline_points_and_filter_layers_round_trip() {
    let mut p = Project::new();
    let f = p.add_part(PartKind::Fiber, 100, 100);
    p.parts[f].nodes[1].out_y = 12.5;
    p.parts[f].nodes.push(FiberNode { x: 5.0, y: 6.0, in_x: 1.0, in_y: 2.0, out_x: 3.0, out_y: 4.0 });
    let o = p.add_part(PartKind::Outline, 10, 10);
    p.parts[o].points.push(PartPoint { x: 7.0, y: 8.0 });
    let l = p.add_part(PartKind::InterferenceFilter, 10, 10);
    p.parts[l].layers[0].index = 2.2;
    p.parts[l].layers.push(FilterLayer { thickness: 9.0, index: 1.2 });
    let q = Project::load_str(&p.save_string()).unwrap();
    assert_eq!(q.parts[f].nodes, p.parts[f].nodes);
    assert_eq!(q.parts[o].points, p.parts[o].points);
    assert_eq!(q.parts[l].layers, p.parts[l].layers);
}
