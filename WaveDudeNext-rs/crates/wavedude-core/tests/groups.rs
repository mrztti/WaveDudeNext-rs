use wavedude_core::model::*;

fn sample() -> Project {
    let mut p = Project::new();
    p.add_source(100, 100);
    p.add_part(PartKind::Rectangle, 200, 120);
    p.add_probe(300, 140, Detector::Standard);
    p.add_source(50, 50); // stays out of the group
    p
}

#[test]
fn group_moves_clamps_and_roundtrips() {
    let mut p = sample();
    let g = p.group_items(&[ItemRef::Source(0), ItemRef::Part(0), ItemRef::Probe(0)]).unwrap();
    assert_eq!(p.group_members(g).len(), 3);
    assert_eq!(p.group_of(ItemRef::Source(1)), 0);
    // one member selected: the whole group is the moved set
    let set = p.expand_groups(&[ItemRef::Part(0)]);
    assert_eq!(set.len(), 3);
    assert_eq!(p.shift_items(&set, 10, -5), (10, -5));
    assert_eq!((p.sources[0].x, p.sources[0].y), (110, 95));
    assert_eq!((p.parts[0].x, p.parts[0].y), (210, 115));
    assert_eq!((p.probes[0].ax, p.probes[0].ay, p.probes[0].box_x), (310, 135, 310));
    assert_eq!((p.sources[1].x, p.sources[1].y), (50, 50));
    // the shift is limited by the member nearest an edge, so the formation holds
    let (dx, _) = p.shift_items(&set, -1000, 0);
    assert_eq!(dx, -110);
    assert_eq!(p.sources[0].x, 0);
    assert_eq!(p.parts[0].x, 100);
    // survives a save/load
    let q = Project::load_str(&p.save_string()).unwrap();
    assert_eq!(q.group_of(ItemRef::Part(0)), g);
    assert_eq!(q.group_of(ItemRef::Source(1)), 0);
}

#[test]
fn duplicate_copies_whole_group_into_a_new_group() {
    let mut p = sample();
    let g = p.group_items(&[ItemRef::Source(0), ItemRef::Part(0)]).unwrap();
    let new = p.duplicate_items(&[ItemRef::Source(0)]);
    assert_eq!(new, vec![ItemRef::Source(2), ItemRef::Part(1)]);
    let g2 = p.group_of(new[0]);
    assert!(g2 != 0 && g2 != g);
    assert_eq!(p.group_of(new[1]), g2);
    assert_eq!(p.group_members(g).len(), 2);
    // moving the copy leaves the original in place
    p.shift_items(&p.expand_groups(&[new[1]]), 7, 7);
    assert_eq!(p.sources[0].x, 100);
    assert_eq!(p.sources[2].x, 107);
    assert_ne!(p.sources[2].name, p.sources[0].name);
}

#[test]
fn ungroup_frees_every_member() {
    let mut p = sample();
    p.group_items(&[ItemRef::Source(0), ItemRef::Part(0)]);
    assert_eq!(p.ungroup_items(&[ItemRef::Part(0)]), 2);
    assert_eq!(p.group_of(ItemRef::Source(0)), 0);
    assert!(p.group_items(&[ItemRef::Source(0)]).is_none());
}
