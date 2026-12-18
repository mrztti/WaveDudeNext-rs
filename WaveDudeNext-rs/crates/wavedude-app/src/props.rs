//! Property schema: which fields the form shows for the selected item, and how they are
//! read from and written to the project. The form itself is generic over this.

use wavedude_core::model::part::{fmt_num, ParamType};
use wavedude_core::model::*;
use wavedude_core::rendering::scheme::{parse_hex, shipped_schemes, to_hex, Stop};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sel {
    Project,
    Scene,
    Simulation,
    Display,
    Source(usize),
    Part(usize),
    Probe(usize),
    Scheme(usize),
    Instance(usize),
    Wire(usize),
    /// A reusable block in the project's library.
    Block(usize),
}

impl Sel {
    /// A source, part, probe or colour scheme, as against a settings object.
    pub fn is_item(self) -> bool {
        !matches!(
            self,
            Sel::Project | Sel::Scene | Sel::Simulation | Sel::Display
        )
    }
    pub fn id(self) -> String {
        format!("{:?}", self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    Number,
    Bool,
    Choice(Vec<String>),
    Action,
    Info,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: Kind,
    pub section: &'static str,
}

fn f(section: &'static str, key: &str, label: &str, kind: Kind) -> Field {
    Field {
        key: key.to_string(),
        label: label.to_string(),
        kind,
        section,
    }
}
fn num(section: &'static str, key: &str, label: &str) -> Field {
    f(section, key, label, Kind::Number)
}
fn flag(section: &'static str, key: &str, label: &str) -> Field {
    f(section, key, label, Kind::Bool)
}
fn choice<T: Copy>(
    section: &'static str,
    key: &str,
    label: &str,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) -> Field {
    f(
        section,
        key,
        label,
        Kind::Choice(all.iter().map(|&t| name(t).to_string()).collect()),
    )
}

pub fn scheme_names(p: &Project) -> Vec<String> {
    let mut v: Vec<String> = p.color_schemes.iter().map(|s| s.name.clone()).collect();
    for s in shipped_schemes() {
        if !v.iter().any(|n| n.eq_ignore_ascii_case(&s.name)) {
            v.push(s.name);
        }
    }
    v
}

pub fn title(p: &Project, sel: Sel) -> String {
    match sel {
        Sel::Project => "Project".into(),
        Sel::Scene => "Scene".into(),
        Sel::Simulation => "Simulation".into(),
        Sel::Display => "Display".into(),
        Sel::Source(i) => p.sources.get(i).map(|s| s.name.clone()).unwrap_or_default(),
        Sel::Part(i) => p.parts.get(i).map(|s| s.name.clone()).unwrap_or_default(),
        Sel::Probe(i) => p.probes.get(i).map(|s| s.name.clone()).unwrap_or_default(),
        Sel::Scheme(i) => p
            .color_schemes
            .get(i)
            .map(|s| s.name.clone())
            .unwrap_or_default(),
        Sel::Instance(i) => p.instances.get(i).map(|s| s.name.clone()).unwrap_or_default(),
        Sel::Wire(i) => p.wires.get(i).map(|s| s.name.clone()).unwrap_or_default(),
        Sel::Block(i) => p.components.get(i).map(|s| format!("Block {}", s.name)).unwrap_or_default(),
    }
}

pub fn fields(p: &Project, sel: Sel) -> Vec<Field> {
    match sel {
        Sel::Instance(i) => crate::circuit_form::instance_fields(p, i),
        Sel::Wire(i) => crate::circuit_form::wire_fields(p, i),
        Sel::Block(i) => crate::circuit_form::block_fields(p, i),
        Sel::Project => vec![
            num("General", "Seed", "Random seed"),
            f("General", "Reseed", "New random seed", Kind::Action),
            f("General", "Description", "Description", Kind::Text),
        ],
        Sel::Scene => vec![
            choice("Scene", "Mode", "Mode", SceneMode::ALL, SceneMode::name),
            num("Scene", "Width", "Width"),
            num("Scene", "Height", "Height"),
            num("Scene", "DampingEdge", "Damping edge (negative = rim)"),
            choice("Scene", "Edges", "Edges", EdgeMode::ALL, EdgeMode::name),
            num("Scene", "RefractiveIndex", "Background index"),
            flag("Sources", "ObjectSources", "Object sources"),
            flag("Sources", "ImageSources", "Image sources (green channel)"),
            num("Sources", "ImageSourceScale", "Image source scale"),
            f("Image", "ImagePath", "Image file (PNG)", Kind::Text),
            f("Image", "Drop", "Remove the image", Kind::Action),
        ],
        Sel::Simulation => vec![
            num("Time", "Steps", "Steps"),
            num("Time", "VisualizeEvery", "Frame every n steps"),
            flag("Solver", "FourthOrderLaplacian", "4th-order Laplacian"),
            num("Solver", "WaveSpeed", "Wave speed"),
            num("Solver", "TimeDecay", "Intensity time decay"),
            num("Solver", "SourceFrequencyScale", "Source frequency scale"),
            num("Solver", "IntensityScale", "Intensity scale"),
        ],
        Sel::Display => {
            let names = scheme_names(p);
            let mut v = Vec::new();
            for (pre, label, sec) in [("F", "Field", "Field"), ("I", "Intensity", "Intensity")] {
                v.push(f(
                    sec,
                    &format!("{}Scheme", pre),
                    "Colour scheme",
                    Kind::Choice(names.clone()),
                ));
                v.push(num(sec, &format!("{}Brightness", pre), "Brightness"));
                v.push(num(sec, &format!("{}BlackLevel", pre), "Black level"));
                v.push(flag(
                    sec,
                    &format!("{}Preview", pre),
                    &format!("Show {} picture", label.to_lowercase()),
                ));
                v.push(flag(sec, &format!("{}Overlay", pre), "Scene outline"));
                v.push(num(sec, &format!("{}OverlayGain", pre), "Outline gain"));
                v.push(flag(
                    sec,
                    &format!("{}OverlayInExport", pre),
                    "Outline in the export",
                ));
            }
            v.push(num("Video", "Fps", "Frames per second"));
            v.push(num("Video", "Quality", "Quality"));
            v.push(num("Export", "ExportFrom", "Export from frame"));
            v.push(num("Export", "ExportTo", "Export to frame (0 = end)"));
            v.push(flag(
                "Export",
                "ProbeGraphsInExport",
                "Probe graphs in the export",
            ));
            v.push(flag(
                "Export",
                "ProbeMarkersInExport",
                "Probe markers in the export",
            ));
            v.push(flag(
                "Export",
                "SourceMarkersInExport",
                "Source markers in the export",
            ));
            v.push(flag(
                "Preview",
                "HandlesInPreview",
                "Handles in the preview",
            ));
            v.push(flag("Preview", "LabelsInPreview", "Labels in the preview"));
            v
        }
        Sel::Source(i) => {
            let Some(source) = p.sources.get(i) else {
                return vec![];
            };
            let mut v = vec![
                f("General", "Name", "Name", Kind::Text),
                flag("General", "Enabled", "Enabled"),
                num("Position", "X", "X"),
                num("Position", "Y", "Y"),
                num("Wave", "Frequency", "Frequency level (0.01..255)"),
                f("Wave", "Wavelength", "Wavelength (cells)", Kind::Info),
                num("Wave", "Amplitude", "Amplitude (%)"),
                num("Wave", "Phase", "Phase (degrees)"),
                choice("Pulse", "Mode", "Mode", SourceMode::ALL, SourceMode::name),
                choice(
                    "Pulse",
                    "PulseShape",
                    "Pulse shape",
                    PulseShape::ALL,
                    PulseShape::name,
                ),
                num("Pulse", "PulseWidth", "Pulse width (cycles)"),
                num("Pulse", "OffWidth", "Off width (cycles)"),
                num("Pulse", "DetachAfter", "Detach after step (-1 = never)"),
                f("Pulse", "Schedule", "On during steps (e.g. 0-3000,5000-)", Kind::Text),
                num("Array", "SizeX", "Columns"),
                num("Array", "SizeY", "Rows"),
                num("Array", "SpacingX", "Column spacing"),
                num("Array", "SpacingY", "Row spacing"),
                num("Array", "ArrayAngle", "Array angle"),
                num("Random", "RandomFrequency", "Random frequency"),
                num("Random", "RandomPhase", "Random phase"),
                num("Random", "RandomOffWidth", "Random off width"),
                num("Random", "RandomPosition", "Random position"),
            ];
            if source.laser.is_some() {
                // a laser lays out its own emitters
                v.retain(|f| f.section != "Array" && f.section != "Random");
                let at = v.iter().position(|f| f.section == "Wave").unwrap_or(v.len());
                let beam = [
                    num("Beam", "LaserAngle", "Direction (degrees, clockwise)"),
                    num("Beam", "BeamWidth", "Beam width (cells)"),
                    num("Beam", "Focus", "Focus distance (0 = collimated)"),
                    num("Beam", "LaserPower", "Power (multiplies amplitude)"),
                    flag("Beam", "OneWay", "Emit forwards only"),
                ];
                v.splice(at..at, beam);
            }
            v
        }
        Sel::Part(i) => {
            let Some(part) = p.parts.get(i) else {
                return vec![];
            };
            let mut v = vec![
                f("General", "Name", "Name", Kind::Text),
                flag("General", "Enabled", "Enabled"),
                num("Position", "X", "X"),
                num("Position", "Y", "Y"),
                num("Position", "Angle", "Angle (degrees)"),
            ];
            for d in part.kind.spec() {
                let sec: &'static str = match d.category {
                    "Coating" => "Coating",
                    "Kerr" => "Kerr",
                    "Material" => "Material",
                    _ => "Shape",
                };
                v.push(match &d.ty {
                    ParamType::Bool => flag(sec, d.name, d.name),
                    ParamType::Enum(names) => f(
                        sec,
                        d.name,
                        d.name,
                        Kind::Choice(names.iter().map(|s| s.to_string()).collect()),
                    ),
                    _ => num(sec, d.name, d.name),
                });
            }
            for k in 0..part.points.len() {
                v.push(f(
                    "Points",
                    &format!("pt:{}", k),
                    &format!("Point {} (x, y)", k + 1),
                    Kind::Text,
                ));
            }
            if part.kind == PartKind::Outline {
                v.push(f("Points", "add:pt", "Add a point", Kind::Action));
                v.push(f("Points", "del:pt", "Remove the last point", Kind::Action));
            }
            for k in 0..part.nodes.len() {
                v.push(f(
                    "Nodes",
                    &format!("node:{}", k),
                    &format!("Node {} (x, y, in x, in y, out x, out y)", k + 1),
                    Kind::Text,
                ));
                if part.kind == PartKind::Fiber {
                    if k + 1 < part.nodes.len() {
                        v.push(f("Nodes", &format!("ins:node:{k}"), &format!("Add a node between {} and {}", k + 1, k + 2), Kind::Action));
                    }
                    if part.nodes.len() > 2 {
                        v.push(f("Nodes", &format!("del:node:{k}"), &format!("Remove node {}", k + 1), Kind::Action));
                    }
                }
            }
            if part.kind == PartKind::Fiber {
                v.push(f("Nodes", "add:node", "Add a node", Kind::Action));
                v.push(f("Nodes", "del:node", "Remove the last node", Kind::Action));
            }
            for k in 0..part.layers.len() {
                v.push(f(
                    "Layers",
                    &format!("layer:{}", k),
                    &format!("Layer {} (thickness, index)", k + 1),
                    Kind::Text,
                ));
            }
            if part.kind == PartKind::InterferenceFilter {
                v.push(f("Layers", "add:layer", "Add a layer", Kind::Action));
                v.push(f(
                    "Layers",
                    "del:layer",
                    "Remove the last layer",
                    Kind::Action,
                ));
            }
            v
        }
        Sel::Probe(i) => {
            let Some(pr) = p.probes.get(i) else {
                return vec![];
            };
            let mut v = vec![
                f("General", "Name", "Name", Kind::Text),
                flag("General", "Active", "Active"),
                choice(
                    "Measure",
                    "Detector",
                    "Detector",
                    Detector::ALL,
                    Detector::name,
                ),
                choice(
                    "Measure",
                    "Layer",
                    "Layer",
                    ProbeLayer::ALL,
                    ProbeLayer::name,
                ),
                choice(
                    "Measure",
                    "Measurement",
                    "Measurement",
                    Measurement::ALL,
                    Measurement::name,
                ),
                choice("Measure", "Kind", "Kind", ProbeKind::ALL, ProbeKind::name),
                num("Position", "AX", "A x"),
                num("Position", "AY", "A y"),
            ];
            if pr.kind == ProbeKind::Line {
                v.push(num("Position", "BX", "B x"));
                v.push(num("Position", "BY", "B y"));
            }
            if pr.detector != Detector::Standard {
                v.push(num("Detector", "Sensitivity", "Sensitivity"));
            }
            if pr.detector == Detector::Imaging {
                v.push(num("Detector", "BinSize", "Bin size"));
            }
            v.push(num("Measure", "StartAfter", "Start after step"));
            v.push(num("Graph", "BoxX", "Box x"));
            v.push(num("Graph", "BoxY", "Box y"));
            v.push(choice(
                "Graph",
                "BoxSize",
                "Box size",
                BoxSize::ALL,
                BoxSize::name,
            ));
            if pr.box_size == BoxSize::Custom {
                v.push(num("Graph", "BoxWidth", "Box width"));
                v.push(num("Graph", "BoxHeight", "Box height"));
            }
            v.push(choice(
                "Graph",
                "ScaleMode",
                "Step axis",
                ScaleMode::ALL,
                ScaleMode::name,
            ));
            v.push(num("Graph", "Window", "Window (steps)"));
            v.push(flag("Graph", "AutoScaleY", "Auto-scale value axis"));
            if !pr.auto_scale_y {
                v.push(num("Graph", "YMin", "Value axis min"));
                v.push(num("Graph", "YMax", "Value axis max"));
            }
            v.push(choice(
                "Graph",
                "YScale",
                "Value scale",
                ValueScale::ALL,
                ValueScale::name,
            ));
            v.push(num("Graph", "Decades", "Decades (logarithmic)"));
            v.push(f("Export", "Csv", "Probe data as CSV…", Kind::Action));
            v
        }
        Sel::Scheme(i) => {
            let Some(s) = p.color_schemes.get(i) else {
                return vec![];
            };
            let mut v = vec![f("General", "Name", "Name", Kind::Text)];
            for k in 0..s.stops.len() {
                v.push(f(
                    "Stops",
                    &format!("stop:{}", k),
                    &format!("Stop {} (position, colour)", k + 1),
                    Kind::Text,
                ));
            }
            v.push(f("Stops", "add:stop", "Add a stop", Kind::Action));
            v.push(f("Stops", "del:stop", "Remove the last stop", Kind::Action));
            v
        }
    }
}

fn b(v: bool) -> String {
    v.to_string()
}

pub fn get(p: &Project, sel: Sel, key: &str) -> String {
    match sel {
        Sel::Instance(i) => crate::circuit_form::instance_get(p, i, key),
        Sel::Wire(i) => crate::circuit_form::wire_get(p, i, key),
        Sel::Block(i) => crate::circuit_form::block_get(p, i, key),
        Sel::Project => match key {
            "Seed" => p.seed.to_string(),
            "Description" => p.description.clone(),
            _ => String::new(),
        },
        Sel::Scene => {
            let s = &p.scene;
            match key {
                "Mode" => s.mode.name().into(),
                "Width" => s.width.to_string(),
                "Height" => s.height.to_string(),
                "DampingEdge" => s.damping_edge.to_string(),
                "Edges" => s.edges.name().into(),
                "RefractiveIndex" => fmt_num(s.refractive_index),
                "ObjectSources" => b(s.object_sources),
                "ImageSources" => b(s.image_sources),
                "ImageSourceScale" => fmt_num(s.image_source_scale),
                "ImagePath" => s.image_path.clone(),
                _ => String::new(),
            }
        }
        Sel::Simulation => {
            let s = &p.simulation;
            match key {
                "Steps" => s.steps.to_string(),
                "VisualizeEvery" => s.visualize_every.to_string(),
                "FourthOrderLaplacian" => b(s.fourth_order_laplacian),
                "WaveSpeed" => fmt_num(s.wave_speed),
                "TimeDecay" => fmt_num(s.time_decay),
                "SourceFrequencyScale" => fmt_num(s.source_frequency_scale),
                "IntensityScale" => fmt_num(s.intensity_scale),
                _ => String::new(),
            }
        }
        Sel::Display => {
            let d = &p.display;
            let (layer, k) = match key.chars().next() {
                Some('F') if key.len() > 1 && key != "Fps" => (Some(&d.field), &key[1..]),
                Some('I') if key.len() > 1 => (Some(&d.intensity), &key[1..]),
                _ => (None, key),
            };
            if let Some(l) = layer {
                return match k {
                    "Scheme" => l.color_scheme.clone(),
                    "Brightness" => fmt_num(l.brightness),
                    "BlackLevel" => fmt_num(l.black_level),
                    "Preview" => b(l.preview),
                    "Overlay" => b(l.overlay),
                    "OverlayGain" => fmt_num(l.overlay_gain),
                    "OverlayInExport" => b(l.overlay_in_export),
                    _ => String::new(),
                };
            }
            match key {
                "Fps" => d.video.fps.to_string(),
                "Quality" => d.video.quality.to_string(),
                "ExportFrom" => d.export_from.to_string(),
                "ExportTo" => d.export_to.to_string(),
                "ProbeGraphsInExport" => b(d.probe_graphs_in_export),
                "ProbeMarkersInExport" => b(d.probe_markers_in_export),
                "SourceMarkersInExport" => b(d.source_markers_in_export),
                "HandlesInPreview" => b(d.handles_in_preview),
                "LabelsInPreview" => b(d.labels_in_preview),
                _ => String::new(),
            }
        }
        Sel::Source(i) => {
            let Some(s) = p.sources.get(i) else {
                return String::new();
            };
            match key {
                "Name" => s.name.clone(),
                "Enabled" => b(s.enabled),
                "X" => s.x.to_string(),
                "Y" => s.y.to_string(),
                "Frequency" => fmt_num(s.frequency),
                "Wavelength" => {
                    let w = p.simulation.wavelength_of(s.frequency);
                    if w.is_finite() {
                        format!("{:.2}", w)
                    } else {
                        "—".into()
                    }
                }
                "Amplitude" => fmt_num(s.amplitude),
                "Phase" => fmt_num(s.phase),
                "Mode" => s.mode.name().into(),
                "PulseShape" => s.pulse_shape.name().into(),
                "PulseWidth" => fmt_num(s.pulse_width),
                "OffWidth" => fmt_num(s.off_width),
                "DetachAfter" => s.detach_after.to_string(),
                "Schedule" => s.schedule.clone(),
                "SizeX" => s.array.size_x.to_string(),
                "SizeY" => s.array.size_y.to_string(),
                "SpacingX" => fmt_num(s.array.spacing_x),
                "SpacingY" => fmt_num(s.array.spacing_y),
                "ArrayAngle" => fmt_num(s.array.angle),
                "RandomFrequency" => fmt_num(s.array.random_frequency),
                "RandomPhase" => fmt_num(s.array.random_phase),
                "RandomOffWidth" => fmt_num(s.array.random_off_width),
                "RandomPosition" => fmt_num(s.array.random_position),
                "LaserAngle" => s.laser.as_ref().map(|l| fmt_num(l.angle)).unwrap_or_default(),
                "BeamWidth" => s.laser.as_ref().map(|l| fmt_num(l.width)).unwrap_or_default(),
                "Focus" => s.laser.as_ref().map(|l| fmt_num(l.focus)).unwrap_or_default(),
                "LaserPower" => s.laser.as_ref().map(|l| fmt_num(l.power)).unwrap_or_default(),
                "OneWay" => b(s.laser.as_ref().is_some_and(|l| l.one_way)),
                _ => String::new(),
            }
        }
        Sel::Part(i) => {
            let Some(part) = p.parts.get(i) else {
                return String::new();
            };
            match key {
                "Name" => return part.name.clone(),
                "Enabled" => return b(part.enabled),
                "X" => return part.x.to_string(),
                "Y" => return part.y.to_string(),
                "Angle" => return fmt_num(part.angle),
                _ => {}
            }
            if let Some(k) = key
                .strip_prefix("pt:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                return part
                    .points
                    .get(k)
                    .map(|q| format!("{}, {}", fmt_num(q.x), fmt_num(q.y)))
                    .unwrap_or_default();
            }
            if let Some(k) = key
                .strip_prefix("node:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                return part
                    .nodes
                    .get(k)
                    .map(|n| {
                        [n.x, n.y, n.in_x, n.in_y, n.out_x, n.out_y]
                            .iter()
                            .map(|v| fmt_num(*v))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
            }
            if let Some(k) = key
                .strip_prefix("layer:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                return part
                    .layers
                    .get(k)
                    .map(|l| format!("{}, {}", fmt_num(l.thickness), fmt_num(l.index)))
                    .unwrap_or_default();
            }
            match part.kind.spec().iter().find(|d| d.name == key) {
                Some(d) => {
                    let v = part.num(key);
                    match &d.ty {
                        ParamType::Bool => b(v != 0.0),
                        ParamType::Enum(names) => names[v as usize].to_string(),
                        ParamType::Int => (v as i64).to_string(),
                        ParamType::Float => fmt_num(v),
                    }
                }
                None => String::new(),
            }
        }
        Sel::Probe(i) => {
            let Some(pr) = p.probes.get(i) else {
                return String::new();
            };
            match key {
                "Name" => pr.name.clone(),
                "Active" => b(pr.active),
                "Detector" => pr.detector.name().into(),
                "Layer" => pr.layer.name().into(),
                "Measurement" => pr.measurement.name().into(),
                "Kind" => pr.kind.name().into(),
                "AX" => pr.ax.to_string(),
                "AY" => pr.ay.to_string(),
                "BX" => pr.bx.to_string(),
                "BY" => pr.by.to_string(),
                "Sensitivity" => fmt_num(pr.sensitivity),
                "BinSize" => pr.bin_size.to_string(),
                "StartAfter" => pr.start_after.to_string(),
                "BoxX" => pr.box_x.to_string(),
                "BoxY" => pr.box_y.to_string(),
                "BoxSize" => pr.box_size.name().into(),
                "BoxWidth" => pr.box_width.to_string(),
                "BoxHeight" => pr.box_height.to_string(),
                "ScaleMode" => pr.scale_mode.name().into(),
                "Window" => pr.window.to_string(),
                "AutoScaleY" => b(pr.auto_scale_y),
                "YMin" => fmt_num(pr.y_min),
                "YMax" => fmt_num(pr.y_max),
                "YScale" => pr.y_scale.name().into(),
                "Decades" => pr.decades.to_string(),
                _ => String::new(),
            }
        }
        Sel::Scheme(i) => {
            let Some(s) = p.color_schemes.get(i) else {
                return String::new();
            };
            if key == "Name" {
                return s.name.clone();
            }
            if let Some(k) = key
                .strip_prefix("stop:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                return s
                    .stops
                    .get(k)
                    .map(|st| format!("{}, {}", fmt_num(st.at), to_hex(st.color)))
                    .unwrap_or_default();
            }
            String::new()
        }
    }
}

fn parse_list(text: &str) -> Vec<f64> {
    text.split([',', ';'])
        .filter_map(|t| t.trim().parse::<f64>().ok())
        .collect()
}

fn pb(v: &str) -> bool {
    matches!(
        v.trim().to_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    )
}

/// Writes a form value into the project. Returns true when the project changed.
pub fn set(p: &mut Project, sel: Sel, key: &str, value: &str) -> bool {
    let before = p.save_string();
    apply(p, sel, key, value);
    p.normalize();
    p.save_string() != before
}

fn apply(p: &mut Project, sel: Sel, key: &str, v: &str) {
    let fnum = || v.trim().parse::<f64>().ok();
    let inum = || v.trim().parse::<f64>().ok().map(|x| x.round() as i32);
    match sel {
        Sel::Instance(i) => crate::circuit_form::instance_set(p, i, key, v),
        Sel::Wire(i) => crate::circuit_form::wire_set(p, i, key, v),
        Sel::Block(i) => crate::circuit_form::block_set(p, i, key, v),
        Sel::Project => match key {
            "Seed" => {
                if let Some(x) = inum() {
                    p.seed = x
                }
            }
            "Reseed" => p.reseed(),
            "Description" => p.description = v.to_string(),
            _ => {}
        },
        Sel::Scene => {
            let s = &mut p.scene;
            match key {
                "Mode" => s.mode = SceneMode::parse(v).unwrap_or(s.mode),
                "Width" => s.width = inum().unwrap_or(s.width),
                "Height" => s.height = inum().unwrap_or(s.height),
                "DampingEdge" => s.damping_edge = inum().unwrap_or(s.damping_edge),
                "Edges" => s.edges = EdgeMode::parse(v).unwrap_or(s.edges),
                "RefractiveIndex" => s.refractive_index = fnum().unwrap_or(s.refractive_index),
                "ObjectSources" => s.object_sources = pb(v),
                "ImageSources" => s.image_sources = pb(v),
                "ImageSourceScale" => s.image_source_scale = fnum().unwrap_or(s.image_source_scale),
                "ImagePath" => {
                    s.image_path = v.trim().to_string();
                    if !s.image_path.is_empty() {
                        if let Ok(bytes) = std::fs::read(&s.image_path) {
                            s.image_data = bytes;
                            s.mode = SceneMode::Image;
                        }
                    }
                }
                "Drop" => {
                    s.image_path.clear();
                    s.image_data.clear();
                    s.mode = SceneMode::Canvas;
                }
                _ => {}
            }
        }
        Sel::Simulation => {
            let s = &mut p.simulation;
            match key {
                "Steps" => s.steps = inum().unwrap_or(s.steps),
                "VisualizeEvery" => s.visualize_every = inum().unwrap_or(s.visualize_every),
                "FourthOrderLaplacian" => s.fourth_order_laplacian = pb(v),
                "WaveSpeed" => s.wave_speed = fnum().unwrap_or(s.wave_speed),
                "TimeDecay" => s.time_decay = fnum().unwrap_or(s.time_decay),
                "SourceFrequencyScale" => {
                    s.source_frequency_scale = fnum().unwrap_or(s.source_frequency_scale)
                }
                "IntensityScale" => s.intensity_scale = fnum().unwrap_or(s.intensity_scale),
                _ => {}
            }
        }
        Sel::Display => {
            let d = &mut p.display;
            if key != "Fps" && key.len() > 1 && (key.starts_with('F') || key.starts_with('I')) {
                let l = if key.starts_with('F') {
                    &mut d.field
                } else {
                    &mut d.intensity
                };
                match &key[1..] {
                    "Scheme" => l.color_scheme = v.to_string(),
                    "Brightness" => l.brightness = fnum().unwrap_or(l.brightness),
                    "BlackLevel" => l.black_level = fnum().unwrap_or(l.black_level),
                    "Preview" => l.preview = pb(v),
                    "Overlay" => l.overlay = pb(v),
                    "OverlayGain" => l.overlay_gain = fnum().unwrap_or(l.overlay_gain),
                    "OverlayInExport" => l.overlay_in_export = pb(v),
                    _ => {}
                }
                return;
            }
            match key {
                "Fps" => d.video.fps = inum().unwrap_or(d.video.fps),
                "Quality" => d.video.quality = inum().unwrap_or(d.video.quality),
                "ExportFrom" => d.export_from = inum().unwrap_or(d.export_from),
                "ExportTo" => d.export_to = inum().unwrap_or(d.export_to),
                "ProbeGraphsInExport" => d.probe_graphs_in_export = pb(v),
                "ProbeMarkersInExport" => d.probe_markers_in_export = pb(v),
                "SourceMarkersInExport" => d.source_markers_in_export = pb(v),
                "HandlesInPreview" => d.handles_in_preview = pb(v),
                "LabelsInPreview" => d.labels_in_preview = pb(v),
                _ => {}
            }
        }
        Sel::Source(i) => {
            let Some(s) = p.sources.get_mut(i) else {
                return;
            };
            match key {
                "Name" => s.name = v.trim().to_string(),
                "Enabled" => s.enabled = pb(v),
                "X" => s.x = inum().unwrap_or(s.x),
                "Y" => s.y = inum().unwrap_or(s.y),
                "Frequency" => s.frequency = fnum().unwrap_or(s.frequency),
                "Amplitude" => s.amplitude = fnum().unwrap_or(s.amplitude),
                "Phase" => s.phase = fnum().unwrap_or(s.phase),
                "Mode" => s.mode = SourceMode::parse(v).unwrap_or(s.mode),
                "PulseShape" => s.pulse_shape = PulseShape::parse(v).unwrap_or(s.pulse_shape),
                "PulseWidth" => s.pulse_width = fnum().unwrap_or(s.pulse_width),
                "OffWidth" => s.off_width = fnum().unwrap_or(s.off_width),
                "DetachAfter" => s.detach_after = inum().unwrap_or(s.detach_after),
                "Schedule" => s.schedule = v.trim().to_string(),
                "SizeX" => s.array.size_x = inum().unwrap_or(s.array.size_x),
                "SizeY" => s.array.size_y = inum().unwrap_or(s.array.size_y),
                "SpacingX" => s.array.spacing_x = fnum().unwrap_or(s.array.spacing_x),
                "SpacingY" => s.array.spacing_y = fnum().unwrap_or(s.array.spacing_y),
                "ArrayAngle" => s.array.angle = fnum().unwrap_or(s.array.angle),
                "RandomFrequency" => {
                    s.array.random_frequency = fnum().unwrap_or(s.array.random_frequency)
                }
                "RandomPhase" => s.array.random_phase = fnum().unwrap_or(s.array.random_phase),
                "RandomOffWidth" => {
                    s.array.random_off_width = fnum().unwrap_or(s.array.random_off_width)
                }
                "RandomPosition" => {
                    s.array.random_position = fnum().unwrap_or(s.array.random_position)
                }
                "LaserAngle" => {
                    if let (Some(l), Some(x)) = (&mut s.laser, fnum()) {
                        l.angle = x
                    }
                }
                "BeamWidth" => {
                    if let (Some(l), Some(x)) = (&mut s.laser, fnum()) {
                        l.width = x
                    }
                }
                "Focus" => {
                    if let (Some(l), Some(x)) = (&mut s.laser, fnum()) {
                        l.focus = x
                    }
                }
                "LaserPower" => {
                    if let (Some(l), Some(x)) = (&mut s.laser, fnum()) {
                        l.power = x
                    }
                }
                "OneWay" => {
                    if let Some(l) = &mut s.laser {
                        l.one_way = pb(v)
                    }
                }
                _ => {}
            }
        }
        Sel::Part(i) => {
            let Some(part) = p.parts.get_mut(i) else {
                return;
            };
            match key {
                "Name" => {
                    part.name = v.trim().to_string();
                    return;
                }
                "Enabled" => {
                    part.enabled = pb(v);
                    return;
                }
                "X" => {
                    part.x = inum().unwrap_or(part.x);
                    return;
                }
                "Y" => {
                    part.y = inum().unwrap_or(part.y);
                    return;
                }
                "Angle" => {
                    part.angle = fnum().unwrap_or(part.angle);
                    return;
                }
                "add:pt" => {
                    let (x, y) = part
                        .points
                        .last()
                        .map(|q| (q.x + 10.0, q.y + 10.0))
                        .unwrap_or((0.0, 0.0));
                    part.points.push(PartPoint { x, y });
                    return;
                }
                "del:pt" => {
                    if part.points.len() > 3 {
                        part.points.pop();
                    }
                    return;
                }
                "add:node" => {
                    let l = part.nodes.last().cloned().unwrap_or(FiberNode {
                        x: 0.0,
                        y: 0.0,
                        in_x: -50.0,
                        in_y: 0.0,
                        out_x: 50.0,
                        out_y: 0.0,
                    });
                    part.nodes.push(FiberNode {
                        x: l.x + 100.0,
                        ..l
                    });
                    return;
                }
                "del:node" => {
                    if part.nodes.len() > 2 {
                        part.nodes.pop();
                    }
                    return;
                }
                "add:layer" => {
                    part.layers.push(FilterLayer {
                        thickness: 2.0,
                        index: 1.5,
                    });
                    return;
                }
                "del:layer" => {
                    if part.layers.len() > 1 {
                        part.layers.pop();
                    }
                    return;
                }
                _ => {}
            }
            if let Some(k) = key.strip_prefix("ins:node:").and_then(|s| s.parse::<usize>().ok()) {
                part.insert_node_after(k);
                return;
            }
            if let Some(k) = key.strip_prefix("del:node:").and_then(|s| s.parse::<usize>().ok()) {
                part.remove_node(k);
                return;
            }
            if let Some(k) = key
                .strip_prefix("pt:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let l = parse_list(v);
                if let (Some(q), true) = (part.points.get_mut(k), l.len() >= 2) {
                    q.x = l[0];
                    q.y = l[1];
                }
                return;
            }
            if let Some(k) = key
                .strip_prefix("node:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let l = parse_list(v);
                if let (Some(n), true) = (part.nodes.get_mut(k), l.len() >= 6) {
                    *n = FiberNode {
                        x: l[0],
                        y: l[1],
                        in_x: l[2],
                        in_y: l[3],
                        out_x: l[4],
                        out_y: l[5],
                    };
                }
                return;
            }
            if let Some(k) = key
                .strip_prefix("layer:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let l = parse_list(v);
                if let (Some(n), true) = (part.layers.get_mut(k), l.len() >= 2) {
                    n.thickness = l[0];
                    n.index = l[1];
                }
                return;
            }
            if let Some(d) = part.kind.spec().iter().find(|d| d.name == key).cloned() {
                let val = match &d.ty {
                    ParamType::Bool => Some(pb(v) as i32 as f64),
                    ParamType::Enum(names) => names
                        .iter()
                        .position(|n| n.eq_ignore_ascii_case(v.trim()))
                        .map(|k| k as f64),
                    _ => fnum(),
                };
                if let Some(val) = val {
                    part.set_num(key, val);
                }
            }
        }
        Sel::Probe(i) => {
            let Some(s) = p.probes.get_mut(i) else { return };
            match key {
                "Name" => s.name = v.trim().to_string(),
                "Active" => s.active = pb(v),
                "Detector" => s.detector = Detector::parse(v).unwrap_or(s.detector),
                "Layer" => s.layer = ProbeLayer::parse(v).unwrap_or(s.layer),
                "Measurement" => s.measurement = Measurement::parse(v).unwrap_or(s.measurement),
                "Kind" => s.kind = ProbeKind::parse(v).unwrap_or(s.kind),
                "AX" => {
                    let old = (s.ax, s.ay);
                    s.ax = inum().unwrap_or(s.ax);
                    if s.box_x == old.0 && s.box_y == old.1 {
                        s.box_x = s.ax;
                    }
                }
                "AY" => {
                    let old = (s.ax, s.ay);
                    s.ay = inum().unwrap_or(s.ay);
                    if s.box_x == old.0 && s.box_y == old.1 {
                        s.box_y = s.ay;
                    }
                }
                "BX" => s.bx = inum().unwrap_or(s.bx),
                "BY" => s.by = inum().unwrap_or(s.by),
                "Sensitivity" => s.sensitivity = fnum().unwrap_or(s.sensitivity),
                "BinSize" => s.bin_size = inum().unwrap_or(s.bin_size),
                "StartAfter" => s.start_after = inum().unwrap_or(s.start_after),
                "BoxX" => s.box_x = inum().unwrap_or(s.box_x),
                "BoxY" => s.box_y = inum().unwrap_or(s.box_y),
                "BoxSize" => s.box_size = BoxSize::parse(v).unwrap_or(s.box_size),
                "BoxWidth" => s.box_width = inum().unwrap_or(s.box_width),
                "BoxHeight" => s.box_height = inum().unwrap_or(s.box_height),
                "ScaleMode" => s.scale_mode = ScaleMode::parse(v).unwrap_or(s.scale_mode),
                "Window" => s.window = inum().unwrap_or(s.window),
                "AutoScaleY" => s.auto_scale_y = pb(v),
                "YMin" => s.y_min = fnum().unwrap_or(s.y_min),
                "YMax" => s.y_max = fnum().unwrap_or(s.y_max),
                "YScale" => s.y_scale = ValueScale::parse(v).unwrap_or(s.y_scale),
                "Decades" => s.decades = inum().unwrap_or(s.decades),
                _ => {}
            }
        }
        Sel::Scheme(i) => {
            let old_name = p.color_schemes.get(i).map(|s| s.name.clone());
            let Some(s) = p.color_schemes.get_mut(i) else {
                return;
            };
            match key {
                "Name" => {
                    s.name = v.trim().to_string();
                    let new = s.name.clone();
                    if let Some(old) = old_name {
                        // renaming a project scheme repoints the layers that used it
                        if p.display.field.color_scheme == old {
                            p.display.field.color_scheme = new.clone();
                        }
                        if p.display.intensity.color_scheme == old {
                            p.display.intensity.color_scheme = new;
                        }
                    }
                }
                "add:stop" => {
                    let c = s.evaluate(1.0);
                    s.stops.push(Stop { at: 1.0, color: c });
                }
                "del:stop" => {
                    if s.stops.len() > 2 {
                        s.stops.pop();
                    }
                }
                _ => {
                    if let Some(k) = key
                        .strip_prefix("stop:")
                        .and_then(|s| s.parse::<usize>().ok())
                    {
                        let mut it = v.split(',');
                        let at = it.next().and_then(|t| t.trim().parse::<f64>().ok());
                        let col = it.next().and_then(parse_hex);
                        if let Some(st) = s.stops.get_mut(k) {
                            if let Some(a) = at {
                                st.at = a;
                            }
                            if let Some(c) = col {
                                st.color = c;
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Sel {
    /// The source, part or probe this selects (none for settings objects and colour schemes).
    pub fn item_ref(self) -> Option<ItemRef> {
        match self {
            Sel::Source(i) => Some(ItemRef::Source(i)),
            Sel::Part(i) => Some(ItemRef::Part(i)),
            Sel::Probe(i) => Some(ItemRef::Probe(i)),
            _ => None,
        }
    }
    pub fn from_ref(r: ItemRef) -> Sel {
        match r {
            ItemRef::Source(i) => Sel::Source(i),
            ItemRef::Part(i) => Sel::Part(i),
            ItemRef::Probe(i) => Sel::Probe(i),
        }
    }
}
