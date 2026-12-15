use super::*;
use crate::named_enum;
use crate::rendering::scheme::ColorScheme;

named_enum!(SceneMode { Canvas, Image });
named_enum!(EdgeMode { Open, Reflective });

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub mode: SceneMode,
    pub width: i32,
    pub height: i32,
    /// Negative: a damping rim of that many cells outside the canvas. Positive: a band inside.
    pub damping_edge: i32,
    pub edges: EdgeMode,
    pub refractive_index: f64,
    pub image_sources: bool,
    pub image_source_scale: f64,
    pub object_sources: bool,
    pub image_path: String,
    /// PNG/JPEG bytes of an embedded scene image, base64 in the file.
    pub image_data: Vec<u8>,
}

impl Default for Scene {
    fn default() -> Self {
        Scene {
            mode: SceneMode::Canvas,
            width: 1920,
            height: 1080,
            damping_edge: -32,
            edges: EdgeMode::Open,
            refractive_index: 1.0,
            image_sources: false,
            image_source_scale: 1.0,
            object_sources: true,
            image_path: String::new(),
            image_data: Vec::new(),
        }
    }
}

impl Scene {
    pub fn normalize(&mut self) {
        self.width = self.width.clamp(8, 16384);
        self.height = self.height.clamp(8, 16384);
        self.damping_edge = self.damping_edge.clamp(-8192, 8192);
        self.refractive_index = part::normalize_index(self.refractive_index);
        self.image_source_scale = if self.image_source_scale.is_finite() { self.image_source_scale.clamp(0.0, 1000.0) } else { 1.0 };
    }
    /// Cells of rim outside the canvas on every side.
    pub fn rim(&self) -> i32 {
        (-self.damping_edge).max(0)
    }
    pub fn has_rim(&self) -> bool {
        self.damping_edge < 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Simulation {
    pub steps: i32,
    pub visualize_every: i32,
    pub fourth_order_laplacian: bool,
    pub wave_speed: f64,
    pub time_decay: f64,
    pub source_frequency_scale: f64,
    pub intensity_scale: f64,
}

impl Default for Simulation {
    fn default() -> Self {
        Simulation {
            steps: 2500,
            visualize_every: 2,
            fourth_order_laplacian: true,
            wave_speed: 1.0,
            time_decay: 10.0,
            source_frequency_scale: 2.0,
            intensity_scale: 1.0,
        }
    }
}

impl Simulation {
    pub fn normalize(&mut self) {
        self.steps = self.steps.clamp(1, 10_000_000);
        self.visualize_every = self.visualize_every.clamp(1, 1000);
        self.wave_speed = clampf(self.wave_speed, 1e-6, 1e6, 1.0);
        self.time_decay = clampf(self.time_decay, 1.0, 100.0, 10.0);
        self.source_frequency_scale = clampf(self.source_frequency_scale, 0.0, 1000.0, 2.0);
        self.intensity_scale = clampf(self.intensity_scale, 1e-7, 1e6, 1.0);
    }

    /// Wavelength in cells of a source at frequency `level` (0..255).
    pub fn wavelength(level: f64, wave_speed: f64, scale: f64) -> f64 {
        let cycles_per_step = level / 255.0 * 0.5 * scale / (2.0 * std::f64::consts::PI);
        if cycles_per_step <= 0.0 {
            f64::NAN
        } else {
            wave_speed / cycles_per_step
        }
    }

    pub fn wavelength_of(&self, level: f64) -> f64 {
        Self::wavelength(level, self.wave_speed, self.source_frequency_scale)
    }
}

fn clampf(v: f64, lo: f64, hi: f64, def: f64) -> f64 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        def
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayLayer {
    pub color_scheme: String,
    pub brightness: f64,
    pub black_level: f64,
    pub preview: bool,
    pub overlay: bool,
    pub overlay_gain: f64,
    pub overlay_in_export: bool,
}

impl DisplayLayer {
    pub fn field() -> Self {
        DisplayLayer {
            color_scheme: "Default field".into(),
            brightness: 30.0,
            black_level: -0.05,
            preview: true,
            overlay: true,
            overlay_gain: 3.0,
            overlay_in_export: true,
        }
    }
    pub fn intensity() -> Self {
        DisplayLayer { color_scheme: "Default intensity".into(), black_level: 0.0, ..Self::field() }
    }
    pub fn normalize(&mut self) {
        self.brightness = clampf(self.brightness, 1e-4, 1e5, 30.0);
        self.black_level = clampf(self.black_level, -10.0, 1.0, 0.0);
        self.overlay_gain = clampf(self.overlay_gain, 0.0, 5.0, 3.0);
    }
    fn to_xml(&self, name: &str, init: &DisplayLayer) -> Node {
        let mut n = Node::new(name);
        n.set("ColorScheme", self.color_scheme.clone());
        put_f(&mut n, "Brightness", self.brightness, 30.0);
        put_f(&mut n, "BlackLevel", self.black_level, 0.0);
        put_b(&mut n, "Preview", self.preview, true);
        put_b(&mut n, "Overlay", self.overlay, true);
        put_f(&mut n, "OverlayGain", self.overlay_gain, 3.0);
        put_b(&mut n, "OverlayInExport", self.overlay_in_export, true);
        let _ = init;
        n
    }
    fn from_xml(n: &Node, init: DisplayLayer, version: i32) -> DisplayLayer {
        let mut l = init;
        l.color_scheme = get_s(n, "ColorScheme", &l.color_scheme);
        l.brightness = get_f(n, "Brightness", l.brightness);
        l.black_level = get_f(n, "BlackLevel", l.black_level);
        l.preview = get_b(n, "Preview", true);
        l.overlay = get_b(n, "Overlay", true);
        l.overlay_gain = get_f(n, "OverlayGain", l.overlay_gain);
        // Files before version 4 meant "off" when the attribute was missing.
        l.overlay_in_export = get_b(n, "OverlayInExport", version >= 4);
        l
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub fps: i32,
    pub quality: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub field: DisplayLayer,
    pub intensity: DisplayLayer,
    pub video: Video,
    pub export_from: i32,
    pub export_to: i32,
    pub probe_graphs_in_export: bool,
    pub probe_markers_in_export: bool,
    pub source_markers_in_export: bool,
    pub handles_in_preview: bool,
    pub labels_in_preview: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            field: DisplayLayer::field(),
            intensity: DisplayLayer::intensity(),
            video: Video { fps: 60, quality: 85 },
            export_from: 0,
            export_to: 0,
            probe_graphs_in_export: true,
            probe_markers_in_export: true,
            source_markers_in_export: false,
            handles_in_preview: true,
            labels_in_preview: true,
        }
    }
}

impl Display {
    pub fn normalize(&mut self) {
        self.field.normalize();
        self.intensity.normalize();
        self.video.fps = self.video.fps.clamp(1, 240);
        self.video.quality = self.video.quality.clamp(1, 100);
        self.export_from = self.export_from.max(0);
        self.export_to = self.export_to.max(0);
        if self.export_to != 0 && self.export_to < self.export_from {
            self.export_to = 0;
        }
    }

    pub fn to_xml(&self) -> Node {
        let mut n = Node::new("Display");
        put_i(&mut n, "ExportFrom", self.export_from, 0);
        put_i(&mut n, "ExportTo", self.export_to, 0);
        put_b(&mut n, "ProbeGraphsInExport", self.probe_graphs_in_export, true);
        put_b(&mut n, "ProbeMarkersInExport", self.probe_markers_in_export, true);
        put_b(&mut n, "SourceMarkersInExport", self.source_markers_in_export, false);
        put_b(&mut n, "HandlesInPreview", self.handles_in_preview, true);
        put_b(&mut n, "LabelsInPreview", self.labels_in_preview, true);
        n.children.push(self.field.to_xml("Field", &DisplayLayer::field()));
        n.children.push(self.intensity.to_xml("Intensity", &DisplayLayer::intensity()));
        let mut v = Node::new("Video");
        put_i(&mut v, "Fps", self.video.fps, 60);
        put_i(&mut v, "Quality", self.video.quality, 85);
        n.children.push(v);
        n
    }

    pub fn from_xml(n: &Node, version: i32) -> Display {
        let mut d = Display::default();
        d.export_from = get_i(n, "ExportFrom", 0);
        d.export_to = get_i(n, "ExportTo", 0);
        d.probe_graphs_in_export = get_b(n, "ProbeGraphsInExport", true);
        d.probe_markers_in_export = get_b(n, "ProbeMarkersInExport", true);
        d.source_markers_in_export = get_b(n, "SourceMarkersInExport", false);
        d.handles_in_preview = get_b(n, "HandlesInPreview", true);
        d.labels_in_preview = get_b(n, "LabelsInPreview", true);
        if let Some(f) = n.child("Field") {
            d.field = DisplayLayer::from_xml(f, DisplayLayer::field(), version);
        } else {
            d.field.overlay_in_export = version >= 4;
        }
        if let Some(i) = n.child("Intensity") {
            d.intensity = DisplayLayer::from_xml(i, DisplayLayer::intensity(), version);
        } else {
            d.intensity.overlay_in_export = version >= 4;
        }
        if let Some(v) = n.child("Video") {
            d.video.fps = get_i(v, "Fps", 60);
            d.video.quality = get_i(v, "Quality", 85);
        }
        d
    }
}

pub type Scheme = ColorScheme;
