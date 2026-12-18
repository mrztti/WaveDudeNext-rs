//! The property forms of instances, wires and blocks.

use wavedude_core::circuit::Component;
use wavedude_core::model::part::{fmt_num, normalize_angle, PartKind};
use wavedude_core::model::Project;

use crate::props::{Field, Kind};

fn field(section: &'static str, key: impl Into<String>, label: impl Into<String>, kind: Kind) -> Field {
    Field { key: key.into(), label: label.into(), kind, section }
}

/// The values of a block's items worth changing per instance: (item, attribute, label, value when not overridden).
fn knobs(c: &Component) -> Vec<(String, &'static str, &'static str, String)> {
    let mut v = Vec::new();
    for s in &c.sources {
        let item = || s.name.clone();
        v.push((item(), "Enabled", "enabled", s.enabled.to_string()));
        v.push((item(), "Frequency", "frequency", fmt_num(s.frequency)));
        v.push((item(), "Phase", "phase", fmt_num(s.phase)));
        v.push((item(), "Schedule", "on during", s.schedule.clone()));
        if let Some(l) = &s.laser {
            v.push((item(), "Laser.Power", "power", fmt_num(l.power)));
        }
    }
    for p in c.parts.iter().filter(|p| p.kind == PartKind::KerrRing) {
        for (key, label) in [("Radius", "radius"), ("Gap", "gap"), ("Nonlinearity", "nonlinearity"), ("ResponseTime", "response time")] {
            v.push((p.name.clone(), key, label, fmt_num(p.num(key))));
        }
    }
    v
}

fn block_of<'a>(p: &'a Project, i: usize) -> Option<&'a Component> {
    let n = p.instances.get(i)?;
    p.components.iter().find(|c| c.name == n.component)
}

pub fn instance_fields(p: &Project, i: usize) -> Vec<Field> {
    let Some(n) = p.instances.get(i) else { return vec![] };
    let mut v = vec![
        field("General", "Name", "Name", Kind::Text),
        field("General", "Enabled", "Enabled", Kind::Bool),
        field("General", "Block", "Block", Kind::Info),
        field("Position", "X", "X", Kind::Number),
        field("Position", "Y", "Y", Kind::Number),
        field("Position", "Angle", "Angle (degrees)", Kind::Number),
        field("Position", "Flip", "Mirrored", Kind::Bool),
    ];
    if let Some(c) = block_of(p, i) {
        for (item, key, label, value) in knobs(c) {
            let kind = if key == "Enabled" || value == "true" || value == "false" { Kind::Bool } else { Kind::Text };
            v.push(field("This instance", format!("set|{item}|{key}"), format!("{item}: {label}"), kind));
        }
        v.push(field("This instance", "NewSet", "Set other: item:Key=value", Kind::Text));
        if !n.overrides.is_empty() {
            v.push(field("This instance", "Reset", "Back to the block's values", Kind::Action));
        }
    }
    v
}

pub fn instance_get(p: &Project, i: usize, key: &str) -> String {
    let Some(n) = p.instances.get(i) else { return String::new() };
    match key {
        "Name" => n.name.clone(),
        "Enabled" => n.enabled.to_string(),
        "Block" => n.component.clone(),
        "X" => n.x.to_string(),
        "Y" => n.y.to_string(),
        "Angle" => fmt_num(n.angle),
        "Flip" => n.flip.to_string(),
        _ => {
            let Some((item, attr)) = key.strip_prefix("set|").and_then(|k| k.split_once('|')) else {
                return String::new();
            };
            n.overrides.iter().find(|o| o.target == item && o.key == attr).map(|o| o.value.clone()).unwrap_or_else(|| {
                block_of(p, i).and_then(|c| knobs(c).into_iter().find(|k| k.0 == item && k.1 == attr)).map(|k| k.3).unwrap_or_default()
            })
        }
    }
}

pub fn instance_set(p: &mut Project, i: usize, key: &str, v: &str) {
    let Some(n) = p.instances.get_mut(i) else { return };
    let num = v.trim().parse::<f64>().ok();
    match key {
        "Name" => {
            let name = v.trim().replace(['.', '/'], "_");
            if !name.is_empty() {
                n.name = name;
            }
        }
        "Enabled" => n.enabled = v == "true",
        "X" => n.x = num.map_or(n.x, |x| x.round() as i32).max(0),
        "Y" => n.y = num.map_or(n.y, |x| x.round() as i32).max(0),
        "Angle" => n.angle = num.map_or(n.angle, normalize_angle),
        "Flip" => n.flip = v == "true",
        "Reset" => n.overrides.clear(),
        "NewSet" => {
            if let Some((target, rest)) = v.split_once(':') {
                if let Some((attr, value)) = rest.split_once('=') {
                    n.set(target.trim(), attr.trim(), value.trim());
                }
            }
        }
        _ => {
            if let Some((item, attr)) = key.strip_prefix("set|").and_then(|k| k.split_once('|')) {
                n.set(item, attr, v.trim());
            }
        }
    }
}

pub fn wire_fields(p: &Project, i: usize) -> Vec<Field> {
    if p.wires.get(i).is_none() {
        return vec![];
    }
    vec![
        field("General", "Name", "Name", Kind::Text),
        field("General", "Enabled", "Enabled", Kind::Bool),
        field("General", "From", "From (item.port)", Kind::Text),
        field("General", "To", "To (item.port)", Kind::Text),
        field("Guide", "CoreDiameter", "Core diameter", Kind::Number),
        field("Guide", "CoreIndex", "Core index", Kind::Number),
        field("Guide", "CladdingIndex", "Cladding index", Kind::Number),
        field("Guide", "CladdingThickness", "Cladding thickness", Kind::Number),
        field("Guide", "Bend", "Bend handle (0 = automatic)", Kind::Number),
    ]
}

pub fn wire_get(p: &Project, i: usize, key: &str) -> String {
    let Some(w) = p.wires.get(i) else { return String::new() };
    match key {
        "Name" => w.name.clone(),
        "Enabled" => w.enabled.to_string(),
        "From" => w.from.clone(),
        "To" => w.to.clone(),
        "CoreDiameter" => fmt_num(w.core_diameter),
        "CoreIndex" => fmt_num(w.core_index),
        "CladdingIndex" => fmt_num(w.cladding_index),
        "CladdingThickness" => fmt_num(w.cladding_thickness),
        "Bend" => fmt_num(w.bend),
        _ => String::new(),
    }
}

pub fn wire_set(p: &mut Project, i: usize, key: &str, v: &str) {
    let ok = p.level().port(v.trim()).is_some();
    let Some(w) = p.wires.get_mut(i) else { return };
    let num = v.trim().parse::<f64>().ok();
    match key {
        "Name" => w.name = v.trim().to_string(),
        "Enabled" => w.enabled = v == "true",
        "From" if ok => w.from = v.trim().to_string(),
        "To" if ok => w.to = v.trim().to_string(),
        "CoreDiameter" => w.core_diameter = num.unwrap_or(w.core_diameter).clamp(1.0, 500.0),
        "CoreIndex" => w.core_index = num.unwrap_or(w.core_index).clamp(1.0, 2.55),
        "CladdingIndex" => w.cladding_index = num.unwrap_or(w.cladding_index).clamp(1.0, 2.55),
        "CladdingThickness" => w.cladding_thickness = num.unwrap_or(w.cladding_thickness).clamp(0.0, 500.0),
        "Bend" => w.bend = num.unwrap_or(w.bend).max(0.0),
        _ => {}
    }
}

pub fn block_fields(p: &Project, i: usize) -> Vec<Field> {
    let Some(c) = p.components.get(i) else { return vec![] };
    let mut v = vec![field("General", "Name", "Name", Kind::Text), field("General", "Description", "Description", Kind::Text), field("General", "Contents", "Contents", Kind::Info)];
    for port in &c.ports {
        v.push(field("Ports", format!("name|{}", port.name), format!("Port {}", port.name), Kind::Text));
        v.push(field("Ports", format!("term|{}", port.name), "  absorb when unwired", Kind::Bool));
    }
    v
}

pub fn block_get(p: &Project, i: usize, key: &str) -> String {
    let Some(c) = p.components.get(i) else { return String::new() };
    match key {
        "Name" => c.name.clone(),
        "Description" => c.description.clone(),
        "Contents" => format!("{} parts, {} sources, {} blocks, {} wires", c.parts.len(), c.sources.len(), c.instances.len(), c.wires.len()),
        _ => match key.split_once('|') {
            Some(("name", n)) => n.to_string(),
            Some(("term", n)) => c.ports.iter().find(|p| p.name == n).is_some_and(|p| p.terminate).to_string(),
            _ => String::new(),
        },
    }
}

pub fn block_set(p: &mut Project, i: usize, key: &str, v: &str) {
    let Some(old) = p.components.get(i).map(|c| c.name.clone()) else { return };
    match key {
        "Name" => {
            let new = v.trim().replace(['.', '/'], "_");
            if new.is_empty() || p.components.iter().any(|c| c.name == new) {
                return;
            }
            p.components[i].name = new.clone();
            let inner = p.components.iter_mut().flat_map(|c| c.instances.iter_mut());
            for n in inner.chain(p.instances.iter_mut()) {
                if n.component == old {
                    n.component = new.clone();
                }
            }
        }
        "Description" => p.components[i].description = v.to_string(),
        _ => match key.split_once('|') {
            Some(("term", name)) => {
                if let Some(port) = p.components[i].ports.iter_mut().find(|p| p.name == name) {
                    port.terminate = v == "true";
                }
            }
            Some(("name", name)) => {
                let new = v.trim().replace('.', "_");
                if new.is_empty() || p.components[i].ports.iter().any(|p| p.name == new) {
                    return;
                }
                if let Some(port) = p.components[i].ports.iter_mut().find(|p| p.name == name) {
                    port.name = new.clone();
                }
                // wires, here and inside other blocks, follow
                let follow = |instances: &[wavedude_core::circuit::Instance], wires: &mut [wavedude_core::circuit::Wire]| {
                    for inst in instances.iter().filter(|n| n.component == old) {
                        let from = format!("{}.{name}", inst.name);
                        for w in wires.iter_mut() {
                            for end in [&mut w.from, &mut w.to] {
                                if *end == from {
                                    *end = format!("{}.{new}", inst.name);
                                }
                            }
                        }
                    }
                };
                for c in &mut p.components {
                    let instances = c.instances.clone();
                    follow(&instances, &mut c.wires);
                }
                let instances = p.instances.clone();
                follow(&instances, &mut p.wires);
            }
            _ => {}
        },
    }
}
