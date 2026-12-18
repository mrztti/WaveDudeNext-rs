//! The application's icons: the drawings of the original program's `Icons.xaml`, path data unchanged.
//!
//! Each icon is an SVG path in a small box, stroked (the 16 px outline icons, 1 px lines on half pixels) and/or filled
//! (the transport glyphs, with the even-odd rule WPF uses). They are rasterised by egui's SVG loader at the screen's
//! pixel density and tinted with the text colour, so one drawing serves every theme and every state.

use eframe::egui::{self, Color32, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use wavedude_core::model::part::PartKind;

/// One drawing: stroked path data, filled path data (either may be empty), the line width and the box it lives in.
#[derive(Clone, Copy)]
pub struct Icon {
    pub name: &'static str,
    stroke: &'static str,
    fill: &'static str,
    width: f32,
    size: (f32, f32),
}

const fn outline(name: &'static str, d: &'static str) -> Icon {
    Icon {
        name,
        stroke: d,
        fill: "",
        width: 1.0,
        size: (16.0, 16.0),
    }
}
const fn solid(name: &'static str, d: &'static str, w: f32, h: f32) -> Icon {
    Icon {
        name,
        stroke: "",
        fill: d,
        width: 1.0,
        size: (w, h),
    }
}
const fn both(name: &'static str, stroke: &'static str, fill: &'static str) -> Icon {
    Icon {
        name,
        stroke,
        fill,
        width: 1.0,
        size: (16.0, 16.0),
    }
}
const fn line(name: &'static str, d: &'static str, w: f32, h: f32, width: f32) -> Icon {
    Icon {
        name,
        stroke: d,
        fill: "",
        width,
        size: (w, h),
    }
}

impl Icon {
    /// The drawing as a white SVG document, tinted when drawn.
    fn svg(&self) -> String {
        let (w, h) = self.size;
        let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">");
        if !self.fill.is_empty() {
            s += &format!(
                "<path d=\"{}\" fill=\"#fff\" fill-rule=\"evenodd\"/>",
                self.fill
            );
        }
        if !self.stroke.is_empty() {
            s += &format!(
                "<path d=\"{}\" fill=\"none\" stroke=\"#fff\" stroke-width=\"{}\"/>",
                self.stroke, self.width
            );
        }
        s + "</svg>"
    }

    /// The icon's own size in points.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.size.0, self.size.1)
    }

    fn bytes(&self) -> Arc<[u8]> {
        static CACHE: OnceLock<Mutex<HashMap<&'static str, Arc<[u8]>>>> = OnceLock::new();
        let mut map = CACHE.get_or_init(Default::default).lock().unwrap();
        map.entry(self.name)
            .or_insert_with(|| Arc::from(self.svg().into_bytes()))
            .clone()
    }

    /// The icon as an image of its natural size, tinted `color`.
    pub fn image(&self, color: Color32) -> egui::Image<'static> {
        self.image_sized(self.size(), color)
    }

    pub fn image_sized(&self, size: Vec2, color: Color32) -> egui::Image<'static> {
        egui::Image::from_bytes(
            format!("bytes://icon-{}.svg", self.name),
            egui::load::Bytes::Shared(self.bytes()),
        )
        .fit_to_exact_size(size)
        .tint(color)
    }

    /// Paints the icon centred in `rect`.
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect, color: Color32) {
        let r = egui::Rect::from_center_size(rect.center(), self.size());
        self.image(color).paint_at(ui, r);
    }
}

// ---- the chrome's glyphs
pub const CHECK: Icon = line("Check", "M0,4 L3,7 L8,1", 8.0, 8.0, 1.5);
pub const CHEVRON_RIGHT: Icon = line("ChevronRight", "M0,0 L5,5 L0,10", 5.0, 10.0, 1.2);
pub const CHEVRON_DOWN: Icon = line("ChevronDown", "M0,0 L5,5 L10,0", 10.0, 5.0, 1.2);
pub const CLOSE: Icon = solid(
    "Close",
    "M0,1 L1,0 L4,3 L7,0 L8,1 L5,4 L8,7 L7,8 L4,5 L1,8 L0,7 L3,4 Z",
    8.0,
    8.0,
);
pub const DROP_DOWN: Icon = solid("DropDown", "M0,0 L8,0 L4,4 Z", 8.0, 4.0);

// ---- the tree's row and toolbar buttons, 8 px, stroked at 1.2
pub const PLUS: Icon = line("Plus", "M4,0 L4,8 M0,4 L8,4", 8.0, 8.0, 1.2);

// ---- the transport bar
pub const RUN: Icon = solid(
    "Run",
    "M0,7 A7,7 0 1 1 14,7 A7,7 0 1 1 0,7 Z M1.4,7 A5.6,5.6 0 1 0 12.6,7 A5.6,5.6 0 1 0 1.4,7 Z M5.2,3.5 L10.8,7 L5.2,10.5 Z",
    14.0,
    14.0,
);
pub const PAUSE_RUN: Icon = solid(
    "PauseRun",
    "M0,7 A7,7 0 1 1 14,7 A7,7 0 1 1 0,7 Z M1.4,7 A5.6,5.6 0 1 0 12.6,7 A5.6,5.6 0 1 0 1.4,7 Z M4.5,4 L6.2,4 L6.2,10 L4.5,10 Z M7.8,4 L9.5,4 L9.5,10 L7.8,10 Z",
    14.0,
    14.0,
);
pub const FIELD: Icon = solid(
    "Field",
    "M0,6 C1.5,1 2.5,1 4,6 C5.5,11 6.5,11 8,6 C9,3 10,3 11,6 L11,7.5 C10,5 9,5 8,7.5 C6.5,12.5 5.5,12.5 4,7.5 C2.5,2.5 1.5,2.5 0,7.5 Z",
    11.0,
    11.0,
);
pub const INTENSITY: Icon = solid(
    "Intensity",
    "M3,5 A2,2 0 1 1 7,5 A2,2 0 1 1 3,5 Z M4.4,0 L5.6,0 L5.6,2 L4.4,2 Z M4.4,8 L5.6,8 L5.6,10 L4.4,10 Z M0,4.4 L2,4.4 L2,5.6 L0,5.6 Z M8,4.4 L10,4.4 L10,5.6 L8,5.6 Z",
    10.0,
    10.0,
);
pub const PLAY: Icon = solid("Play", "M0,0 L9,5 L0,10 Z", 9.0, 10.0);
pub const PAUSE: Icon = solid(
    "Pause",
    "M0,0 L3,0 L3,10 L0,10 Z M6,0 L9,0 L9,10 L6,10 Z",
    9.0,
    10.0,
);
pub const SIDE_BY_SIDE: Icon = solid(
    "SideBySide",
    "M0,0 L5,0 L5,10 L0,10 Z M7,0 L12,0 L12,10 L7,10 Z",
    12.0,
    10.0,
);
pub const STACKED: Icon = solid(
    "Stacked",
    "M0,0 L12,0 L12,4 L0,4 Z M0,6 L12,6 L12,10 L0,10 Z",
    12.0,
    10.0,
);
pub const STEP_BACK: Icon = solid(
    "StepBack",
    "M7,0 L9,0 L9,10 L7,10 Z M0,5 L6,0 L6,10 Z",
    9.0,
    10.0,
);
pub const STEP_FORWARD: Icon = solid(
    "StepForward",
    "M0,0 L2,0 L2,10 L0,10 Z M3,0 L9,5 L3,10 Z",
    9.0,
    10.0,
);
pub const SET_IN: Icon = solid(
    "SetIn",
    "M0,0 L4,0 L4,2 L2,2 L2,8 L4,8 L4,10 L0,10 Z M6,2 L11,5 L6,8 Z",
    11.0,
    10.0,
);
pub const SET_OUT: Icon = solid(
    "SetOut",
    "M11,0 L7,0 L7,2 L9,2 L9,8 L7,8 L7,10 L11,10 Z M5,2 L0,5 L5,8 Z",
    11.0,
    10.0,
);
pub const CLEAR_RANGE: Icon = solid(
    "ClearRange",
    "M0,1.5 L1.5,0 L5,3.5 L8.5,0 L10,1.5 L6.5,5 L10,8.5 L8.5,10 L5,6.5 L1.5,10 L0,8.5 L3.5,5 Z",
    10.0,
    10.0,
);
pub const LOOP: Icon = solid(
    "Loop",
    "M1,2 L8,2 L8,0 L12,3 L8,6 L8,4 L3,4 L3,6 L1,6 Z M11,8 L4,8 L4,10 L0,7 L4,4 L4,6 L9,6 L9,4 L11,4 Z",
    12.0,
    10.0,
);
pub const LIVE: Icon = solid(
    "Live",
    "M0.5,5 A4.5,4.5 0 1 1 9.5,5 A4.5,4.5 0 1 1 0.5,5 Z M1.5,5 A3.5,3.5 0 1 0 8.5,5 A3.5,3.5 0 1 0 1.5,5 Z M3.5,5 A1.5,1.5 0 1 1 6.5,5 A1.5,1.5 0 1 1 3.5,5 Z",
    10.0,
    10.0,
);

// ---- the handles on the pictures, 21 px with the point at the centre pixel
pub const SOURCE_GLYPH: Icon = line(
    "SourceGlyph",
    "M4.5,10.5 A6,6 0 1 1 16.5,10.5 A6,6 0 1 1 4.5,10.5 M10.5,0.5 L10.5,3 M10.5,18 L10.5,20.5 M0.5,10.5 L3,10.5 M18,10.5 L20.5,10.5",
    21.0,
    21.0,
    1.5,
);
pub const PROBE_GLYPH: Icon = line(
    "ProbeGlyph",
    "M5,5 L16,5 L16,16 L5,16 Z M10.5,0.5 L10.5,3 M10.5,18 L10.5,20.5 M0.5,10.5 L3,10.5 M18,10.5 L20.5,10.5",
    21.0,
    21.0,
    1.5,
);
pub const PART_GLYPH: Icon = line(
    "PartGlyph",
    "M4.5,10.5 A6,6 0 1 1 16.5,10.5 A6,6 0 1 1 4.5,10.5 M8,10.5 A2.5,2.5 0 1 1 13,10.5 A2.5,2.5 0 1 1 8,10.5 M10.5,0.5 L10.5,3 M10.5,18 L10.5,20.5 M0.5,10.5 L3,10.5 M18,10.5 L20.5,10.5",
    21.0,
    21.0,
    1.5,
);

// ---- the tree's rows (16 px)
pub const SOURCE: Icon = outline(
    "Source",
    "M3.5,7.5 A4,4 0 1 1 11.5,7.5 A4,4 0 1 1 3.5,7.5 M7.5,0 V2 M7.5,13 V15 M0,7.5 H2 M13,7.5 H15",
);
pub const LASER: Icon = outline(
    "Laser",
    "M0.5,5.5 H6.5 V9.5 H0.5 Z M6.5,7.5 H15 M12,4.5 L15,7.5 L12,10.5",
);
pub const ABSORBER: Icon = outline(
    "Absorber",
    "M2.5,3.5 H13.5 V11.5 H2.5 Z M6,11.5 L9,3.5 M9,11.5 L12,3.5 M12,11.5 L13.5,7.5",
);
pub const AMPLIFIER: Icon = outline(
    "Amplifier",
    "M2.5,3.5 V11.5 L12.5,7.5 Z M0,7.5 H2.5 M12.5,7.5 H15",
);
pub const KERR_RING: Icon = outline(
    "KerrRing",
    "M3.5,7 A4,4 0 1 0 11.5,7 A4,4 0 1 0 3.5,7 M0,13.5 H15",
);
pub const PROBE: Icon = outline(
    "Probe",
    "M4.5,4.5 H10.5 V10.5 H4.5 Z M7.5,0 V2 M7.5,13 V15 M0,7.5 H2 M13,7.5 H15",
);
pub const COUNTING_DETECTOR: Icon = outline(
    "CountingDetector",
    "M0,12.5 H15 M2.5,12.5 V5 M5.5,12.5 V9 M8.5,12.5 V1 M11.5,12.5 V7 M13.5,12.5 V10",
);
pub const IMAGING_DETECTOR: Icon = outline(
    "ImagingDetector",
    "M0,14.5 H15 M2.5,14.5 V11 M4.5,14.5 V7 M6.5,14.5 V2 M8.5,14.5 V1 M10.5,14.5 V5 M12.5,14.5 V10",
);
pub const PART: Icon = outline(
    "Part",
    "M3.5,7.5 A4,4 0 1 1 11.5,7.5 A4,4 0 1 1 3.5,7.5 M5.5,7.5 A2,2 0 1 1 9.5,7.5 A2,2 0 1 1 5.5,7.5 M7.5,0 V2 M7.5,13 V15 M0,7.5 H2 M13,7.5 H15",
);
pub const PLUS_BADGE: Icon = outline("PlusBadge", "M12.5,10 V15 M10,12.5 H15");
pub const PROJECT: Icon = outline(
    "Project",
    "M1.5,2.5 H14.5 V13.5 H1.5 Z M3,8 C4.5,4.5 6.5,4.5 8,8 C9.5,11.5 11.5,11.5 13,8",
);
pub const SCENE: Icon = outline(
    "Scene",
    "M1.5,2.5 H14.5 V13.5 H1.5 Z M4.5,5.5 A1,1 0 1 1 6.5,5.5 A1,1 0 1 1 4.5,5.5 M2.5,12 L6,8.5 L8.5,11 L11,7.5 L13.5,10.5",
);
pub const SIMULATION: Icon = outline(
    "Simulation",
    "M2.5,8.5 A5,5 0 1 1 12.5,8.5 A5,5 0 1 1 2.5,8.5 M6,1.5 H9 M7.5,1.5 V3.5 M7.5,8.5 L10,6",
);
pub const DISPLAY: Icon = outline(
    "Display",
    "M1.5,2.5 H14.5 V11.5 H1.5 Z M7.5,11.5 V14.5 M4.5,14.5 H10.5",
);
pub const COLOR_SCHEMES: Icon = both(
    "ColorSchemes",
    "M2,8 A6,5.5 0 1 1 14,8 A6,5.5 0 1 1 2,8 Z",
    "M5,6 h2 v2 h-2 Z M8,4 h2 v2 h-2 Z M10,8 h2 v2 h-2 Z",
);

// ---- the part kinds
pub const LENS: Icon = outline(
    "Lens",
    "M4,1.5 C7.5,4.5 7.5,11.5 4,14.5 C0.5,11.5 0.5,4.5 4,1.5 Z M13.5,1.5 V14.5 H10.5 C12.5,11.5 12.5,4.5 10.5,1.5 Z",
);
pub const FRESNEL_LENS: Icon = outline(
    "FresnelLens",
    "M11.5,1.5 H6.5 L4.5,4.5 H6 L4.5,8 L6,11.5 H4.5 L6.5,14.5 H11.5 Z",
);
pub const FIBER: Icon = outline(
    "Fiber",
    "M1,13.5 C7,13.5 9,5.5 15,5.5 M1,10.5 C7,10.5 9,2.5 15,2.5",
);
pub const BRAGG: Icon = solid(
    "BraggReflector",
    "M2,2 H4 V14 H2 Z M6,2 H8 V14 H6 Z M10,2 H12 V14 H10 Z",
    16.0,
    16.0,
);
pub const GRIN_LENS: Icon = outline(
    "GrinLens",
    "M2.5,2.5 H13.5 V13.5 H2.5 Z M2.5,8 H13.5 M4,6 H12 M4,10 H12 M6,4.5 H10 M6,11.5 H10",
);
pub const ZONE_PLATE: Icon = solid(
    "ZonePlate",
    "M6,3 H10 V6 H6 Z M6,10 H10 V13 H6 Z M6,0.5 H10 V1.75 H6 Z M6,14.25 H10 V15.5 H6 Z",
    16.0,
    16.0,
);
pub const DIFFUSER: Icon = outline(
    "Diffuser",
    "M12.5,1.5 V14.5 H5.5 L3.5,13 L6.5,11 L3.5,9 L6.5,7 L3.5,5 L6.5,3 L5.5,1.5 Z",
);
pub const INTERFERENCE_FILTER: Icon = outline(
    "InterferenceFilter",
    "M7.5,1.5 H13.5 V14.5 H7.5 Z M2.5,1.5 V14.5 M4.5,1.5 V14.5 M6.5,1.5 V14.5 M2.5,1.5 H7.5 M2.5,14.5 H7.5",
);
pub const DIFFRACTION_GRATINGS: Icon = solid(
    "DiffractionGratings",
    "M7,0 H9 V2 H7 Z M7,4 H9 V6 H7 Z M7,8 H9 V10 H7 Z M7,12 H9 V14 H7 Z",
    16.0,
    16.0,
);
pub const META_SURFACES: Icon = outline(
    "MetaSurfaces",
    "M10.5,1.5 V14.5 H13.5 V1.5 Z M6.5,2.5 H10.5 V3.5 H6.5 Z M6.5,5.5 H10.5 V6.5 H6.5 Z M6.5,8.5 H10.5 V9.5 H6.5 Z M6.5,11.5 H10.5 V12.5 H6.5 Z",
);
pub const META_LENS: Icon = outline(
    "MetaLens",
    "M10.5,1.5 V14.5 H13.5 V1.5 Z M8.5,2.5 H10.5 V3.5 H8.5 Z M6.5,5.5 H10.5 V6.5 H6.5 Z M4.5,8.5 H10.5 V9.5 H4.5 Z M6.5,11.5 H10.5 V12.5 H6.5 Z",
);
pub const META_PRISM: Icon = outline(
    "MetaPrism",
    "M10.5,1.5 V14.5 H13.5 V1.5 Z M8.5,2.5 H10.5 V3.5 H8.5 Z M7.5,5.5 H10.5 V6.5 H7.5 Z M6,8.5 H10.5 V9.5 H6 Z M4.5,11.5 H10.5 V12.5 H4.5 Z",
);
pub const META_AXICON: Icon = outline(
    "MetaAxicon",
    "M10.5,1.5 V14.5 H13.5 V1.5 Z M7.5,1.5 H10.5 V2.5 H7.5 Z M6,4.5 H10.5 V5.5 H6 Z M4.5,7.5 H10.5 V8.5 H4.5 Z M6,10.5 H10.5 V11.5 H6 Z M7.5,13.5 H10.5 V14.5 H7.5 Z",
);
pub const FACETTED_GRATING: Icon = outline(
    "FacettedGrating",
    "M12.5,1.5 H7.5 L4.5,5 H7.5 L4.5,8.5 H7.5 L4.5,12 H7.5 V14.5 H12.5 Z",
);
pub const SIMPLE_GRATING: Icon = solid(
    "SimpleGrating",
    "M2,2 H4 V4 H2 Z M7,2 H9 V4 H7 Z M12,2 H14 V4 H12 Z M2,7 H4 V9 H2 Z M7,7 H9 V9 H7 Z M12,7 H14 V9 H12 Z M2,12 H4 V14 H2 Z M7,12 H9 V14 H7 Z M12,12 H14 V14 H12 Z",
    16.0,
    16.0,
);
pub const POLYGON: Icon = outline("Polygon", "M5,2.5 L11,2.5 L14,8 L11,13.5 L5,13.5 L2,8 Z");
pub const RECTANGLE: Icon = outline("Rectangle", "M2.5,4.5 H13.5 V11.5 H2.5 Z");
pub const ELLIPSE: Icon = outline("Ellipse", "M2,8 A6,4.5 0 1 1 14,8 A6,4.5 0 1 1 2,8 Z");
pub const TRIANGLE: Icon = outline("Triangle", "M8,2.5 L14,13.5 L2,13.5 Z");
pub const OUTLINE: Icon = outline(
    "Outline",
    "M2.5,12.5 L5,3.5 L9.5,6.5 L13.5,2.5 L12.5,13.5 Z",
);
pub const OPTICAL_LOGIC: Icon = outline(
    "OpticalLogic",
    "M2.5,3.5 H8 A4.5,4.5 0 0 1 8,12.5 H2.5 Z M0,6 H2.5 M0,10 H2.5 M12.5,8 H16",
);
pub const XOR_GATE: Icon = outline(
    "XorGate",
    "M4,3.5 Q7,8 4,12.5 Q11,12.5 13.5,8 Q11,3.5 4,3.5 Z M2,3.5 Q5,8 2,12.5 M13.5,8 H16",
);
pub const AND_GATE: Icon = outline(
    "AndGate",
    "M2.5,3.5 H8 A4.5,4.5 0 0 1 8,12.5 H2.5 Z M12.5,8 H16",
);
pub const OR_GATE: Icon = outline(
    "OrGate",
    "M2.5,3.5 Q5.5,8 2.5,12.5 Q10,12.5 13.5,8 Q10,3.5 2.5,3.5 Z M13.5,8 H16",
);

pub fn for_part(kind: PartKind) -> Icon {
    use PartKind::*;
    match kind {
        Lens => LENS,
        Polygon => POLYGON,
        Rectangle => RECTANGLE,
        Ellipse => ELLIPSE,
        Triangle => TRIANGLE,
        Outline => OUTLINE,
        Fiber => FIBER,
        BraggReflector => BRAGG,
        GrinLens => GRIN_LENS,
        XorGate => XOR_GATE,
        AndGate => AND_GATE,
        OrGate => OR_GATE,
        ZonePlate => ZONE_PLATE,
        Diffuser => DIFFUSER,
        InterferenceFilter => INTERFERENCE_FILTER,
        SimpleGrating => SIMPLE_GRATING,
        FacettedGrating => FACETTED_GRATING,
        MetaLens => META_LENS,
        MetaPrism => META_PRISM,
        MetaAxicon => META_AXICON,
        FresnelLens => FRESNEL_LENS,
        Absorber => ABSORBER,
        KerrRing => KERR_RING,
        Amplifier => AMPLIFIER,
    }
}

// ---- the menus
pub const NEW: Icon = outline(
    "New",
    "M3.5,0.5 H9.5 L12.5,3.5 V14.5 H3.5 Z M9.5,0.5 V3.5 H12.5",
);
pub const OPEN: Icon = outline(
    "Open",
    "M0.5,3.5 H5.5 L7,5 H14.5 V13.5 H0.5 Z M0.5,6.5 H14.5",
);
pub const RECENT: Icon = outline(
    "Recent",
    "M7.5,0.5 A7,7 0 1 0 7.5,14.5 A7,7 0 1 0 7.5,0.5 Z M7.5,3.5 V7.5 H10.5",
);
pub const EXAMPLES: Icon = outline("Examples", "M1.5,1.5 H4.5 V14.5 H1.5 Z M6.5,1.5 H9.5 V14.5 H6.5 Z M10.3,2.2 L13.2,1.6 L14.4,14 L11.5,14.5 Z");
pub const SAVE: Icon = outline(
    "Save",
    "M1.5,1.5 H11.5 L14.5,4.5 V14.5 H1.5 Z M4.5,1.5 V6.5 H10.5 V1.5 M4.5,14.5 V9.5 H11.5 V14.5",
);
pub const SAVE_AS: Icon = outline("SaveAs", "M1.5,1.5 H9.5 M1.5,1.5 V14.5 H14.5 V7 M4.5,1.5 V6.5 H9.5 M4.5,14.5 V9.5 H11.5 V14.5 M12.5,0.5 V5.5 M10,3 H15");
pub const EXPORT: Icon = outline(
    "Export",
    "M1.5,3.5 H7 M1.5,3.5 V13.5 H11.5 V8 M7,8 L13.5,1.5 M9,1.5 H13.5 V6",
);
pub const EXPORT_LAST: Icon = outline(
    "ExportLast",
    "M2.5,6 A5,5 0 0 1 11.5,4 M12.5,1 V4.5 H9 M12.5,9 A5,5 0 0 1 3.5,11 M2.5,14 V10.5 H6",
);
pub const CLOSE_PROJECT: Icon = outline("CloseProject", "M2.5,2.5 L12.5,12.5 M12.5,2.5 L2.5,12.5");
pub const EXIT: Icon = outline("Exit", "M7.5,0.5 V7.5 M3.9,3.2 A6,6 0 1 0 11.1,3.2");
pub const UNDO: Icon = outline(
    "Undo",
    "M5,2.5 L1.5,6 L5,9.5 M1.5,6 H9.5 A3.5,3.5 0 0 1 9.5,13 H5.5",
);
pub const REDO: Icon = outline(
    "Redo",
    "M10,2.5 L13.5,6 L10,9.5 M13.5,6 H5.5 A3.5,3.5 0 0 0 5.5,13 H9.5",
);
pub const CUT: Icon = outline(
    "Cut",
    "M3.5,8.5 A2,2 0 1 0 3.5,12.5 A2,2 0 1 0 3.5,8.5 Z M11.5,8.5 A2,2 0 1 0 11.5,12.5 A2,2 0 1 0 11.5,8.5 Z M5,9 L12.5,1 M10,9 L2.5,1",
);
pub const COPY: Icon = outline(
    "Copy",
    "M5.5,0.5 H14.5 V10.5 H5.5 Z M9.5,10.5 V14.5 H0.5 V4.5 H5.5",
);
pub const PASTE: Icon = outline(
    "Paste",
    "M4.5,2.5 H1.5 V14.5 H13.5 V2.5 H10.5 M5.5,0.5 H9.5 V4.5 H5.5 Z M4,8 H11 M4,11 H11",
);
pub const DELETE: Icon = outline(
    "Delete",
    "M1.5,3.5 H13.5 M5.5,3.5 V1.5 H9.5 V3.5 M3,3.5 L3.5,14.5 H11.5 L12,3.5 M6,6.5 V12 M9,6.5 V12",
);
pub const SELECT_ALL: Icon = outline(
    "SelectAll",
    "M0.5,0.5 H3 M5,0.5 H10 M12,0.5 H14.5 V3 M14.5,5 V10 M14.5,12 V14.5 H12 M10,14.5 H5 M3,14.5 H0.5 V12 M0.5,10 V5 M0.5,3 V0.5 M4.5,4.5 H10.5 V10.5 H4.5 Z",
);
pub const DUPLICATE: Icon = outline(
    "Duplicate",
    "M1.5,0.5 H9.5 V10.5 H1.5 Z M5.5,10.5 V14.5 H13.5 V4.5 H9.5 M11.5,7 V12 M9,9.5 H14",
);
pub const REMOVE: Icon = outline("Remove", "M1.5,7.5 H13.5");
pub const MOVE_UP: Icon = outline("MoveUp", "M7.5,13.5 V2 M2.5,7 L7.5,2 L12.5,7");
pub const MOVE_DOWN: Icon = outline("MoveDown", "M7.5,1.5 V13 M2.5,8 L7.5,13 L12.5,8");
pub const MENU_RUN: Icon = outline("MenuRun", "M3.5,1.5 L13,7.5 L3.5,13.5 Z");
pub const MENU_PAUSE: Icon = outline(
    "MenuPause",
    "M3.5,1.5 H6.5 V13.5 H3.5 Z M8.5,1.5 H11.5 V13.5 H8.5 Z",
);
pub const MENU_STOP: Icon = outline("MenuStop", "M2.5,2.5 H12.5 V12.5 H2.5 Z");
pub const PANES: Icon = outline(
    "Panes",
    "M0.5,1.5 H14.5 V13.5 H0.5 Z M5.5,1.5 V13.5 M0.5,4.5 H14.5",
);
pub const THEME: Icon = both(
    "Theme",
    "M7.5,0.5 A7,7 0 1 0 7.5,14.5 A7,7 0 1 0 7.5,0.5 Z",
    "M7.5,0.5 A7,7 0 0 1 7.5,14.5 Z",
);
pub const ZOOM: Icon = outline(
    "Zoom",
    "M6.5,1.5 A5,5 0 1 0 6.5,11.5 A5,5 0 1 0 6.5,1.5 Z M10,10 L14.5,14.5",
);
pub const LANGUAGE: Icon = outline(
    "Language",
    "M7.5,0.5 A7,7 0 1 0 7.5,14.5 A7,7 0 1 0 7.5,0.5 Z M0.5,7.5 H14.5 M7.5,0.5 C4.5,4 4.5,11 7.5,14.5 M7.5,0.5 C10.5,4 10.5,11 7.5,14.5",
);
pub const ABOUT: Icon = outline(
    "About",
    "M7.5,0.5 A7,7 0 1 0 7.5,14.5 A7,7 0 1 0 7.5,0.5 Z M7.5,6.5 V11.5 M7.5,3.5 V4.5",
);
pub const MANUAL: Icon = outline(
    "Manual",
    "M1.5,1.5 H13.5 V13.5 H1.5 Z M4.5,1.5 V13.5 M7,4.5 H11 M7,7.5 H11",
);
pub const PREVIEW_RESOLUTION: Icon = outline(
    "PreviewResolution",
    "M2.5,2.5 H13.5 V13.5 H2.5 Z M6.5,2.5 V13.5 M10.5,2.5 V13.5 M2.5,6.5 H13.5 M2.5,10.5 H13.5",
);
pub const PREVIEW_FRAMES: Icon = outline(
    "PreviewFrames",
    "M1.5,3.5 H14.5 V12.5 H1.5 Z M5.5,3.5 V12.5 M10.5,3.5 V12.5",
);
pub const PREVIEW_SAMPLES: Icon = outline(
    "PreviewSamples",
    "M1.5,14.5 V11.5 H4.5 V8.5 H7.5 V5.5 H10.5 V2.5 H14.5",
);
pub const FRAME_MEMORY: Icon = outline("FrameMemory", "M2.5,4.5 H13.5 V11.5 H2.5 Z M4.5,11.5 V14 M7,11.5 V14 M9,11.5 V14 M11.5,11.5 V14 M5,7 H11 V9 H5 Z");

/// An empty icon, for the icon column of a menu entry that has none.
pub const BLANK: Icon = outline("Blank", "");

/// The Rust build's own icon: the ripple pattern on a dark rusty brown square.
const APP_ICON_SOURCE: &[u8] =
    include_bytes!("../assets/icons/macos-icon-iOS-Default-1024x1024@1x.png");

/// The application's window/taskbar icon, or none where the system already has one: inside a macOS bundle the Dock shows the
/// icon compiled from the `.icon` file, and a window icon would replace it.
pub fn app_icon() -> Option<eframe::egui::IconData> {
    let decoded = image::load_from_memory(APP_ICON_SOURCE).expect("app icon asset is a valid PNG").to_rgba8();
    if cfg!(target_os = "macos") {
        let bundled = std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS"));
        return (!bundled).then(|| mac_shaped(&decoded));
    }
    let (width, height) = decoded.dimensions();
    Some(eframe::egui::IconData { rgba: decoded.into_raw(), width, height })
}

/// The artwork as macOS draws its icons when it is given a plain picture: a rounded square of 80 % of the canvas, the rest
/// transparent, so that it sits in the Dock as large as the others.
fn mac_shaped(src: &image::RgbaImage) -> eframe::egui::IconData {
    let size = 1024u32;
    let inner = 824u32;
    let margin = (size - inner) / 2;
    let art = image::imageops::resize(src, inner, inner, image::imageops::FilterType::Lanczos3);
    let radius = inner as f32 * 0.2237;
    let mut out = image::RgbaImage::new(size, size);
    for y in 0..inner {
        for x in 0..inner {
            // distance inside the rounded square: positive inside, one pixel of antialiasing at the edge
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, cy) = (px.clamp(radius, inner as f32 - radius), py.clamp(radius, inner as f32 - radius));
            let inside = radius - ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let cover = (inside + 0.5).clamp(0.0, 1.0);
            let mut p = *art.get_pixel(x, y);
            p.0[3] = (p.0[3] as f32 * cover) as u8;
            out.put_pixel(x + margin, y + margin, p);
        }
    }
    eframe::egui::IconData { rgba: out.into_raw(), width: size, height: size }
}
