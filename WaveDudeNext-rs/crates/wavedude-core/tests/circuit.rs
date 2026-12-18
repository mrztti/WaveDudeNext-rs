//! Blocks, instances, wires and scheduled lasers.

use wavedude_core::circuit::{builtin_blocks, Component};
use wavedude_core::model::*;

fn builtin(name: &str) -> Component {
    builtin_blocks().into_iter().find(|c| c.name == name).expect("a built-in block")
}

fn latch_project() -> Project {
    let mut p = Project::new();
    (p.scene.width, p.scene.height) = (1100, 360);
    p.add_component(builtin("Ring latch"));
    p.add_component(builtin("Laser input"));
    let latch = p.place("Ring latch", 400, 180).unwrap();
    let laser = p.place("Laser input", 850, 113).unwrap();
    p.instances[laser].angle = 180.0;
    p.instances[latch].set("Pump", "Schedule", "0-100,200-");
    let (from, to) = (format!("{}.out", p.instances[laser].name), format!("{}.set", p.instances[latch].name));
    p.connect(&from, &to).unwrap();
    p.normalize();
    p
}

#[test]
fn flattening_keeps_overrides_and_absorbs_open_ports() {
    let p = latch_project();
    let flat = p.flattened();
    assert!(flat.instances.is_empty() && flat.wires.is_empty());
    let pump = flat.sources.iter().find(|s| s.name.ends_with("/Pump")).unwrap();
    assert_eq!(pump.schedule, "0-100,200-");
    // q and thru are open and get an absorber, set is wired and does not
    let ends: Vec<&str> = flat.parts.iter().filter(|p| p.name.contains("/end ")).map(|p| p.name.as_str()).collect();
    assert!(ends.iter().any(|n| n.ends_with("end q")) && ends.iter().any(|n| n.ends_with("end thru")), "{ends:?}");
    assert!(!ends.iter().any(|n| n.ends_with("end set")), "{ends:?}");
}

#[test]
fn unpacking_keeps_what_the_instance_stood_for() {
    let mut p = latch_project();
    let before = p.flattened().into_owned();
    assert!(p.unpack(0));
    let after = p.flattened();
    assert_eq!(after.parts.len(), before.parts.len());
    assert_eq!(after.sources.len(), before.sources.len());
    let pump = after.sources.iter().find(|s| s.name.ends_with("/Pump")).unwrap();
    assert_eq!(pump.schedule, "0-100,200-");
}

#[test]
fn a_block_survives_saving_and_loading() {
    let p = latch_project();
    let q = Project::load_str(&p.save_string()).unwrap();
    assert_eq!(q.components.len(), 2);
    assert_eq!(q.instances.len(), 2);
    assert_eq!(q.wires.len(), 1);
    assert_eq!(q.save_string(), p.save_string());
}

#[test]
fn a_block_can_be_exported_and_imported() {
    let p = latch_project();
    let text = p.export_block("Ring latch").unwrap();
    let mut q = Project::new();
    let name = q.import_blocks(&text).unwrap();
    assert_eq!(name, "Ring latch");
    assert!(q.place(&name, 300, 300).is_some());
}

#[test]
fn packing_items_keeps_positions() {
    let mut p = Project::new();
    p.parts.push(Part::new(PartKind::KerrRing, "Ring", 300, 200));
    p.normalize();
    let before = (p.parts[0].x, p.parts[0].y);
    let i = p.make_block("Stage", &[ItemRef::Part(0)], &[]).unwrap();
    assert!(p.parts.is_empty());
    assert_eq!(p.instances.len(), 1);
    let flat = p.flattened();
    assert_eq!((flat.parts[0].x, flat.parts[0].y), before);
    let name = p.instances[i].name.clone();
    assert_eq!(p.level().port_names(&name).len(), 4);
}

#[test]
fn every_built_in_block_builds_a_scene() {
    for block in builtin_blocks() {
        let mut p = Project::new();
        let name = p.add_component(block);
        p.place(&name, 500, 300).unwrap();
        p.normalize();
        assert!(!p.flattened().parts.is_empty(), "{name}");
        wavedude_core::runs::compose_scene(&p).unwrap();
    }
}

#[test]
fn schedules_are_read_and_unreadable_ranges_left_out() {
    assert_eq!(parse_schedule("0-100, 200-"), vec![(0.0, 100.0), (200.0, f64::INFINITY)]);
    assert_eq!(parse_schedule("-50;x-9,9-3"), vec![(0.0, 50.0)]);
    assert!(parse_schedule("").is_empty());
}

#[test]
fn built_in_blocks_carry_no_probes() {
    for block in builtin_blocks() {
        assert!(block.probes.is_empty(), "{}", block.name);
    }
}
