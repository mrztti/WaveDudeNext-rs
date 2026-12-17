use super::*;
use crate::named_enum;

named_enum!(ProbeLayer { Field, Intensity });
named_enum!(Measurement { Amplitude, Value, IntegratedValue });
named_enum!(ProbeKind { Point, Line });
named_enum!(BoxSize { Tiny, Small, Medium, Large, Custom });
named_enum!(ScaleMode { Running, Full });
named_enum!(ValueScale { Linear, Logarithmic });
named_enum!(Detector { Standard, Counting, Imaging });

impl BoxSize {
    pub fn dims(self) -> Option<(i32, i32)> {
        match self {
            BoxSize::Tiny => Some((160, 80)),
            BoxSize::Small => Some((280, 140)),
            BoxSize::Medium => Some((400, 200)),
            BoxSize::Large => Some((640, 320)),
            BoxSize::Custom => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub name: String,
    /// Group id (0 = none): members of a group move and duplicate together.
    pub group: i32,
    pub active: bool,
    pub layer: ProbeLayer,
    pub measurement: Measurement,
    pub kind: ProbeKind,
    pub ax: i32,
    pub ay: i32,
    pub bx: i32,
    pub by: i32,
    pub box_x: i32,
    pub box_y: i32,
    pub box_size: BoxSize,
    pub box_width: i32,
    pub box_height: i32,
    pub scale_mode: ScaleMode,
    pub window: i32,
    pub auto_scale_y: bool,
    pub y_min: f64,
    pub y_max: f64,
    pub y_scale: ValueScale,
    pub decades: i32,
    pub start_after: i32,
    pub detector: Detector,
    pub sensitivity: f64,
    pub bin_size: i32,
}

impl Probe {
    pub fn new(name: &str, x: i32, y: i32) -> Probe {
        Probe {
            name: name.to_string(),
            group: 0,
            active: true,
            layer: ProbeLayer::Field,
            measurement: Measurement::Amplitude,
            kind: ProbeKind::Point,
            ax: x,
            ay: y,
            bx: x + 100,
            by: y,
            box_x: x,
            box_y: y,
            box_size: BoxSize::Medium,
            box_width: 400,
            box_height: 200,
            scale_mode: ScaleMode::Running,
            window: 500,
            auto_scale_y: true,
            y_min: -1.0,
            y_max: 1.0,
            y_scale: ValueScale::Linear,
            decades: 6,
            start_after: 0,
            detector: Detector::Standard,
            sensitivity: 20.0,
            bin_size: 4,
        }
    }

    pub fn new_detector(name: &str, x: i32, y: i32, det: Detector) -> Probe {
        let mut p = Probe::new(name, x, y);
        p.detector = det;
        p.normalize();
        p
    }

    /// Whether the graph box moves with the probe (box corner coincides with point A).
    pub fn box_attached(&self) -> bool {
        self.box_x == self.ax && self.box_y == self.ay
    }

    /// True for graphs drawn as a profile over the line instead of a series over the steps.
    pub fn shows_profile(&self) -> bool {
        match self.detector {
            Detector::Imaging => true,
            Detector::Counting => false,
            Detector::Standard => self.kind == ProbeKind::Line,
        }
    }

    pub fn normalize(&mut self) {
        if self.detector != Detector::Standard {
            self.kind = ProbeKind::Line;
            self.layer = ProbeLayer::Intensity;
            self.measurement = Measurement::IntegratedValue;
        }
        if self.layer == ProbeLayer::Field {
            self.measurement = Measurement::Amplitude;
            self.y_scale = ValueScale::Linear;
        }
        self.ax = self.ax.max(0);
        self.ay = self.ay.max(0);
        self.bx = self.bx.max(0);
        self.by = self.by.max(0);
        self.sensitivity = self.sensitivity.clamp(0.0, 1e6);
        self.bin_size = self.bin_size.clamp(1, 20);
        self.window = self.window.clamp(10, 1_000_000);
        self.decades = self.decades.clamp(1, 12);
        self.start_after = self.start_after.max(0);
        if let Some((w, h)) = self.box_size.dims() {
            self.box_width = w;
            self.box_height = h;
        }
        self.box_width = self.box_width.clamp(60, 4096);
        self.box_height = self.box_height.clamp(30, 4096);
        if !(self.y_max > self.y_min) || !self.y_min.is_finite() || !self.y_max.is_finite() {
            self.y_min = -1.0;
            self.y_max = 1.0;
        }
    }

    pub fn to_xml(&self) -> Node {
        let d = Probe::new("", 0, 0);
        let mut n = Node::new("Probe");
        n.set("Name", self.name.clone());
        put_b(&mut n, "Active", self.active, true);
        put_i(&mut n, "Group", self.group, 0);
        if self.layer != d.layer {
            n.set("Layer", self.layer.name());
        }
        if self.measurement != d.measurement {
            n.set("Measurement", self.measurement.name());
        }
        if self.kind != d.kind {
            n.set("Kind", self.kind.name());
        }
        n.set("AX", self.ax.to_string());
        n.set("AY", self.ay.to_string());
        if self.kind == ProbeKind::Line {
            n.set("BX", self.bx.to_string());
            n.set("BY", self.by.to_string());
        }
        n.set("BoxX", self.box_x.to_string());
        n.set("BoxY", self.box_y.to_string());
        if self.box_size != d.box_size {
            n.set("BoxSize", self.box_size.name());
        }
        if self.box_size == BoxSize::Custom {
            n.set("BoxWidth", self.box_width.to_string());
            n.set("BoxHeight", self.box_height.to_string());
        }
        if self.scale_mode != d.scale_mode {
            n.set("ScaleMode", self.scale_mode.name());
        }
        put_i(&mut n, "Window", self.window, d.window);
        put_b(&mut n, "AutoScaleY", self.auto_scale_y, true);
        put_f(&mut n, "YMin", self.y_min, -1.0);
        put_f(&mut n, "YMax", self.y_max, 1.0);
        if self.y_scale != d.y_scale {
            n.set("YScale", self.y_scale.name());
        }
        put_i(&mut n, "Decades", self.decades, d.decades);
        put_i(&mut n, "StartAfter", self.start_after, 0);
        if self.detector != d.detector {
            n.set("Detector", self.detector.name());
        }
        put_f(&mut n, "Sensitivity", self.sensitivity, d.sensitivity);
        put_i(&mut n, "BinSize", self.bin_size, d.bin_size);
        n
    }

    pub fn from_xml(n: &Node) -> Probe {
        let mut p = Probe::new(&get_s(n, "Name", "Probe"), 0, 0);
        p.active = get_b(n, "Active", true);
        p.group = get_i(n, "Group", 0).max(0);
        p.layer = n.attr("Layer").and_then(ProbeLayer::parse).unwrap_or(p.layer);
        p.measurement = n.attr("Measurement").and_then(Measurement::parse).unwrap_or(p.measurement);
        p.kind = n.attr("Kind").and_then(ProbeKind::parse).unwrap_or(p.kind);
        p.ax = get_i(n, "AX", 0);
        p.ay = get_i(n, "AY", 0);
        p.bx = get_i(n, "BX", p.ax + 100);
        p.by = get_i(n, "BY", p.ay);
        p.box_x = get_i(n, "BoxX", p.ax);
        p.box_y = get_i(n, "BoxY", p.ay);
        p.box_size = n.attr("BoxSize").and_then(BoxSize::parse).unwrap_or(p.box_size);
        p.box_width = get_i(n, "BoxWidth", p.box_width);
        p.box_height = get_i(n, "BoxHeight", p.box_height);
        p.scale_mode = n.attr("ScaleMode").and_then(ScaleMode::parse).unwrap_or(p.scale_mode);
        p.window = get_i(n, "Window", p.window);
        p.auto_scale_y = get_b(n, "AutoScaleY", true);
        p.y_min = get_f(n, "YMin", -1.0);
        p.y_max = get_f(n, "YMax", 1.0);
        p.y_scale = n.attr("YScale").and_then(ValueScale::parse).unwrap_or(p.y_scale);
        p.decades = get_i(n, "Decades", p.decades);
        p.start_after = get_i(n, "StartAfter", 0);
        p.detector = n.attr("Detector").and_then(Detector::parse).unwrap_or(p.detector);
        p.sensitivity = get_f(n, "Sensitivity", p.sensitivity);
        p.bin_size = get_i(n, "BinSize", p.bin_size);
        p.normalize();
        p
    }
}
