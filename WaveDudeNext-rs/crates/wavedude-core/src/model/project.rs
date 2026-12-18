use super::*;
use crate::circuit::{Component, Instance, Wire};
use crate::rendering::scheme::ColorScheme;
use crate::xml::{self, Node};

pub const CURRENT_VERSION: i32 = 4;

#[derive(Clone, Debug)]
pub struct Project {
    pub version: i32,
    pub seed: i32,
    pub description: String,
    pub scene: Scene,
    pub simulation: Simulation,
    pub display: Display,
    pub sources: Vec<Source>,
    pub parts: Vec<Part>,
    pub probes: Vec<Probe>,
    pub color_schemes: Vec<ColorScheme>,
    /// Blocks, their placements and the waveguides between ports (see [`crate::circuit`]).
    pub components: Vec<Component>,
    pub instances: Vec<Instance>,
    pub wires: Vec<Wire>,
}

/// Name for a new item: `stem n`, n the first free number from 1 (case-insensitive).
pub fn next_name<'a>(stem: &str, existing: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<String> = existing.into_iter().map(|s| s.to_lowercase()).collect();
    for n in 1.. {
        let cand = format!("{} {}", stem, n);
        if !names.contains(&cand.to_lowercase()) {
            return cand;
        }
    }
    unreachable!()
}

/// Name for a duplicate: `name copy`, then `name copy 2`, `name copy 3`, ...
pub fn copy_name<'a>(name: &str, existing: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<String> = existing.into_iter().map(|s| s.to_lowercase()).collect();
    let first = format!("{} copy", name);
    if !names.contains(&first.to_lowercase()) {
        return first;
    }
    for n in 2.. {
        let cand = format!("{} copy {}", name, n);
        if !names.contains(&cand.to_lowercase()) {
            return cand;
        }
    }
    unreachable!()
}

fn new_seed() -> i32 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    ((t ^ (t >> 29)).wrapping_mul(0x9E3779B97F4A7C15) >> 33) as i32 & 0x7fff_ffff
}

impl Default for Project {
    fn default() -> Self {
        Project::new()
    }
}

impl Project {
    /// An empty project with the defaults and a fresh seed.
    pub fn new() -> Project {
        Project {
            version: CURRENT_VERSION,
            seed: new_seed(),
            description: String::new(),
            scene: Scene::default(),
            simulation: Simulation::default(),
            display: Display::default(),
            sources: Vec::new(),
            parts: Vec::new(),
            probes: Vec::new(),
            color_schemes: Vec::new(),
            components: Vec::new(),
            instances: Vec::new(),
            wires: Vec::new(),
        }
    }

    /// The project a first start shows: one source at the centre of the canvas.
    pub fn starter() -> Project {
        let mut p = Project::new();
        p.add_source(p.scene.width / 2, p.scene.height / 2);
        p
    }

    pub fn reseed(&mut self) {
        self.seed = new_seed();
        self.normalize();
    }

    pub fn normalize(&mut self) {
        self.scene.normalize();
        self.simulation.normalize();
        self.display.normalize();
        for s in &mut self.sources {
            s.normalize();
        }
        for p in &mut self.parts {
            p.seed = self.seed;
            p.normalize();
        }
        for c in &mut self.components {
            for p in &mut c.parts {
                p.seed = self.seed;
                p.normalize();
            }
        }
        for p in &mut self.probes {
            p.normalize();
        }
        for c in &mut self.color_schemes {
            c.normalize();
        }
    }

    // ---- adding, duplicating, removing, moving ----

    pub fn add_source(&mut self, x: i32, y: i32) -> usize {
        let name = next_name("Source", self.sources.iter().map(|s| s.name.as_str()));
        let mut s = Source::new(&name, x, y);
        s.normalize();
        self.sources.push(s);
        self.sources.len() - 1
    }

    pub fn add_laser(&mut self, x: i32, y: i32) -> usize {
        let name = next_name("Laser", self.sources.iter().map(|s| s.name.as_str()));
        let mut s = Source::new(&name, x, y);
        s.laser = Some(Laser::default());
        s.normalize();
        self.sources.push(s);
        self.sources.len() - 1
    }

    pub fn add_part(&mut self, kind: PartKind, x: i32, y: i32) -> usize {
        let name = next_name(kind.stem(), self.parts.iter().map(|p| p.name.as_str()));
        let mut p = Part::new(kind, &name, x, y);
        p.seed = self.seed;
        p.normalize();
        self.parts.push(p);
        self.parts.len() - 1
    }

    pub fn add_probe(&mut self, x: i32, y: i32, detector: Detector) -> usize {
        let stem = match detector {
            Detector::Standard => "Probe",
            _ => "Detector",
        };
        let name = next_name(stem, self.probes.iter().map(|p| p.name.as_str()));
        let mut p = Probe::new_detector(&name, x, y, detector);
        if p.kind == ProbeKind::Line {
            p.bx = p.ax + 100;
            p.by = p.ay;
        }
        self.probes.push(p);
        self.probes.len() - 1
    }

    pub fn duplicate_source(&mut self, i: usize) -> Option<usize> {
        let mut s = self.sources.get(i)?.clone();
        s.name = copy_name(&s.name, self.sources.iter().map(|s| s.name.as_str()));
        self.sources.insert(i + 1, s);
        Some(i + 1)
    }
    pub fn duplicate_part(&mut self, i: usize) -> Option<usize> {
        let mut p = self.parts.get(i)?.clone();
        p.name = copy_name(&p.name, self.parts.iter().map(|p| p.name.as_str()));
        self.parts.insert(i + 1, p);
        Some(i + 1)
    }
    pub fn duplicate_probe(&mut self, i: usize) -> Option<usize> {
        let mut p = self.probes.get(i)?.clone();
        p.name = copy_name(&p.name, self.probes.iter().map(|p| p.name.as_str()));
        self.probes.insert(i + 1, p);
        Some(i + 1)
    }

    /// Resolves the colour scheme a layer names: the project's own first, then the shipped ones.
    pub fn find_scheme(&self, name: &str) -> Option<ColorScheme> {
        self.color_schemes
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
            .cloned()
            .or_else(|| crate::rendering::scheme::shipped_by_name(name))
    }

    // ---- file format ----

    pub fn to_xml(&self) -> Node {
        let mut n = Node::new("Project");
        n.set("Version", self.version.to_string());
        n.set("Seed", self.seed.to_string());
        if !self.description.is_empty() {
            let mut d = Node::new("Description");
            d.text = self.description.clone();
            n.children.push(d);
        }
        n.children.push(scene_to_xml(&self.scene));
        n.children.push(sim_to_xml(&self.simulation));
        n.children.push(self.display.to_xml());
        for s in &self.sources {
            n.children.push(s.to_xml());
        }
        for p in &self.parts {
            n.children.push(p.to_xml());
        }
        for p in &self.probes {
            n.children.push(p.to_xml());
        }
        for c in &self.color_schemes {
            n.children.push(c.to_xml());
        }
        n.children.extend(self.components.iter().map(Component::to_xml));
        n.children.extend(self.instances.iter().map(Instance::to_xml));
        n.children.extend(self.wires.iter().map(Wire::to_xml));
        n
    }

    pub fn save_string(&self) -> String {
        xml::write(&self.to_xml())
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        std::fs::write(path, self.save_string()).map_err(|e| format!("{}: {}", path.display(), e))
    }

    pub fn load(path: &std::path::Path) -> Result<Project, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        Project::load_str(&text)
    }

    pub fn load_str(text: &str) -> Result<Project, String> {
        let root = xml::parse(text)?;
        if root.name != "Project" {
            return Err("The document is not a WaveDude Next project.".into());
        }
        let version = get_i(&root, "Version", 0);
        let mut p = Project::new();
        p.seed = get_i(&root, "Seed", 0);
        p.description = root.child("Description").map(|d| d.text.clone()).unwrap_or_default();
        if let Some(s) = root.child("Scene") {
            p.scene = scene_from_xml(s, version);
        } else if version < 3 {
            p.scene.damping_edge = 0;
        }
        if version < 2 {
            p.scene.edges = EdgeMode::Reflective;
        }
        if let Some(s) = root.child("Simulation") {
            p.simulation = sim_from_xml(s);
        }
        p.display = match root.child("Display") {
            Some(d) => Display::from_xml(d, version),
            None => {
                let mut d = Display::default();
                d.field.overlay_in_export = version >= 4;
                d.intensity.overlay_in_export = version >= 4;
                d
            }
        };
        for c in &root.children {
            match c.name.as_str() {
                "Source" => p.sources.push(Source::from_xml(c)),
                "Probe" => p.probes.push(Probe::from_xml(c)),
                "ColorScheme" => p.color_schemes.push(ColorScheme::from_xml(c)),
                "Block" => p.components.push(Component::from_xml(c)),
                "Instance" => p.instances.push(Instance::from_xml(c)),
                "Wire" => p.wires.push(Wire::from_xml(c)),
                other => {
                    if let Some(part) = Part::from_xml(c, version) {
                        p.parts.push(part);
                    } else if !matches!(other, "Description" | "Scene" | "Simulation" | "Display") {
                        // unknown elements are ignored, as the C# serializer does
                    }
                }
            }
        }
        p.version = CURRENT_VERSION;
        p.normalize();
        Ok(p)
    }
}

fn scene_to_xml(s: &Scene) -> Node {
    let d = Scene::default();
    let mut n = Node::new("Scene");
    if s.mode != d.mode {
        n.set("Mode", s.mode.name());
    }
    put_i(&mut n, "Width", s.width, d.width);
    put_i(&mut n, "Height", s.height, d.height);
    put_i(&mut n, "DampingEdge", s.damping_edge, d.damping_edge);
    if s.edges != d.edges {
        n.set("Edges", s.edges.name());
    }
    put_f(&mut n, "RefractiveIndex", s.refractive_index, d.refractive_index);
    put_b(&mut n, "ImageSources", s.image_sources, d.image_sources);
    put_f(&mut n, "ImageSourceScale", s.image_source_scale, d.image_source_scale);
    put_b(&mut n, "ObjectSources", s.object_sources, d.object_sources);
    if !s.image_path.is_empty() {
        n.set("ImagePath", s.image_path.clone());
    }
    if !s.image_data.is_empty() {
        let mut c = Node::new("ImageData");
        c.text = base64_encode(&s.image_data);
        n.children.push(c);
    }
    n
}

fn scene_from_xml(n: &Node, version: i32) -> Scene {
    let d = Scene::default();
    let mut s = d.clone();
    s.mode = n.attr("Mode").and_then(SceneMode::parse).unwrap_or(d.mode);
    s.width = get_i(n, "Width", d.width);
    s.height = get_i(n, "Height", d.height);
    s.damping_edge = match n.attr("DampingEdge") {
        Some(_) => get_i(n, "DampingEdge", d.damping_edge),
        None if version < 3 => 0,
        None => d.damping_edge,
    };
    s.edges = n.attr("Edges").and_then(EdgeMode::parse).unwrap_or(d.edges);
    s.refractive_index = get_f(n, "RefractiveIndex", d.refractive_index);
    s.image_sources = get_b(n, "ImageSources", d.image_sources);
    s.image_source_scale = get_f(n, "ImageSourceScale", d.image_source_scale);
    s.object_sources = get_b(n, "ObjectSources", d.object_sources);
    s.image_path = get_s(n, "ImagePath", "");
    if let Some(c) = n.child("ImageData") {
        s.image_data = base64_decode(&c.text);
    }
    s
}

fn sim_to_xml(s: &Simulation) -> Node {
    let d = Simulation::default();
    let mut n = Node::new("Simulation");
    put_i(&mut n, "Steps", s.steps, d.steps);
    put_i(&mut n, "VisualizeEvery", s.visualize_every, d.visualize_every);
    put_b(&mut n, "FourthOrderLaplacian", s.fourth_order_laplacian, d.fourth_order_laplacian);
    put_f(&mut n, "WaveSpeed", s.wave_speed, d.wave_speed);
    put_f(&mut n, "TimeDecay", s.time_decay, d.time_decay);
    put_f(&mut n, "SourceFrequencyScale", s.source_frequency_scale, d.source_frequency_scale);
    put_f(&mut n, "IntensityScale", s.intensity_scale, d.intensity_scale);
    n
}

fn sim_from_xml(n: &Node) -> Simulation {
    let d = Simulation::default();
    Simulation {
        steps: get_i(n, "Steps", d.steps),
        visualize_every: get_i(n, "VisualizeEvery", d.visualize_every),
        fourth_order_laplacian: get_b(n, "FourthOrderLaplacian", d.fourth_order_laplacian),
        wave_speed: get_f(n, "WaveSpeed", d.wave_speed),
        time_decay: get_f(n, "TimeDecay", d.time_decay),
        source_frequency_scale: get_f(n, "SourceFrequencyScale", d.source_frequency_scale),
        intensity_scale: get_f(n, "IntensityScale", d.intensity_scale),
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut o = String::with_capacity(data.len() * 4 / 3 + 4);
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        o.push(B64[(n >> 18) as usize & 63] as char);
        o.push(B64[(n >> 12) as usize & 63] as char);
        o.push(if ch.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if ch.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    o
}

pub fn base64_decode(s: &str) -> Vec<u8> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    o
}
