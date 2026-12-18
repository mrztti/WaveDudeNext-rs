//! The preview: the pictures with their header strips, handles and probe graph boxes, then the timeline and the
//! transport bar.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use eframe::egui_wgpu;
use std::sync::Arc;
use wavedude_core::model::*;
use wavedude_core::runs::RunState;

use super::widgets::{icon_button, rotated_text, spinner};
use super::Shell;
use super::{draw_graph, graph_values};
use crate::app::{DragWhat, Pane, ZoomCmd};
use crate::icons as ic;
use crate::picture::PictureCallback;
use crate::props::Sel;
use crate::theme::Palette;
use crate::vertices::{self, Role};

const STRIP: f32 = 26.0;
const HANDLE: Color32 = Color32::from_rgb(0xd0, 0xd0, 0xd0);
const HANDLE_SEL: Color32 = Color32::from_rgb(0xff, 0xd4, 0x00);
/// The most the pictures can be magnified.
const MAX_ZOOM: f32 = 40.0;

/// How a handle on a picture is drawn.
enum Look<'a> {
    Glyph(&'a ic::Icon),
    /// A vertex of a shape.
    Square,
    /// The handle of a fibre node's tangent.
    Round,
}

/// A handle on a picture: what dragging it edits, where it is on the screen and how it looks.
struct Item<'a> {
    what: DragWhat,
    pos: Pos2,
    selected: bool,
    look: Look<'a>,
    label: String,
}

impl Shell {
    pub(super) fn preview(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        let (field_on, intensity_on) = (
            self.app.project.display.field.preview,
            self.app.project.display.intensity.preview,
        );
        if self
            .app
            .view
            .solo
            .is_some_and(|l| !(if l == 0 { field_on } else { intensity_on }))
        {
            self.app.view.solo = None;
        }
        let layers: Vec<usize> = match self.app.view.solo {
            Some(l) => vec![l],
            None => [(0, field_on), (1, intensity_on)]
                .into_iter()
                .filter_map(|(l, on)| on.then_some(l))
                .collect(),
        };
        let avail = ui.available_rect_before_wrap();
        ui.painter().rect_filled(avail, 0.0, p.document);
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(avail) {
            self.app.view.active = Pane::Preview;
        }
        if layers.is_empty() {
            ui.painter().text(
                avail.center(),
                Align2::CENTER_CENTER,
                "No picture is shown. Turn one on in the transport bar.",
                FontId::proportional(13.0),
                p.gray,
            );
            return;
        }
        let (cw, ch) = (
            self.app.project.scene.width.max(1) as f32,
            self.app.project.scene.height.max(1) as f32,
        );
        let n = layers.len() as f32;
        let stacked = self.app.view.stacked;
        let gap = 6.0;
        let inner = avail.shrink(6.0);
        let (cols, rows) = if stacked { (1.0, n) } else { (n, 1.0) };
        let cell_w = (inner.width() - gap * (cols - 1.0)) / cols;
        let cell_h = (inner.height() - gap * (rows - 1.0)) / rows;
        let area_size = Vec2::new((cell_w - STRIP).max(1.0), cell_h.max(1.0));
        let fit = (area_size.x / cw).min(area_size.y / ch).max(0.05);
        let cell_origin = |k: usize| {
            if stacked {
                inner.min + Vec2::new(0.0, k as f32 * (cell_h + gap))
            } else {
                inner.min + Vec2::new(k as f32 * (cell_w + gap), 0.0)
            }
        };
        let area_of =
            |k: usize| Rect::from_min_size(cell_origin(k) + Vec2::new(STRIP, 0.0), area_size);

        // Zoom with a pinch or Ctrl/Cmd and the scroll wheel about the pointer, or with the buttons about the middle:
        // each picture has its own magnification, which eases towards its target so that zooming glides.
        let hovered = (0..layers.len()).find_map(|k| {
            ui.rect_contains_pointer(area_of(k))
                .then(|| ui.input(|i| i.pointer.hover_pos()))
                .flatten()
                .map(|ptr| (k, ptr))
        });
        let (zoom_delta, scroll, dt) =
            ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.stable_dt.min(0.05)));
        let command = self.app.view.zoom_cmd.take();
        let ease = 1.0 - (-dt * 16.0).exp();
        let mut sizes = Vec::with_capacity(layers.len());
        for (k, &layer) in layers.iter().enumerate() {
            let area = area_of(k);
            let mut z = self.app.view.zoom[layer];
            let scale_now = fit * z.level;
            if let Some(cmd) = command {
                let centre = area.size() / 2.0;
                z.anchor = Some((centre, (centre - z.pan) / scale_now));
                z.target = match cmd {
                    ZoomCmd::Step(f) => (z.target * f).clamp(1.0, MAX_ZOOM),
                    ZoomCmd::Fit => 1.0,
                };
            }
            if let Some((hk, ptr)) = hovered.filter(|&(hk, _)| hk == k) {
                let _ = hk;
                let at = ptr - area.min;
                if zoom_delta != 1.0 {
                    z.target = (z.target * zoom_delta).clamp(1.0, MAX_ZOOM);
                    z.anchor = Some((at, (at - z.pan) / scale_now));
                } else if scroll != Vec2::ZERO && z.target > 1.0 {
                    z.pan += scroll;
                    z.anchor = None;
                }
            }
            // ease the level towards the target, keeping the anchored canvas point under its screen point
            if (z.level - z.target).abs() > 0.002 * z.target {
                z.level *= (z.target / z.level).powf(ease);
                ui.ctx().request_repaint();
            } else {
                z.level = z.target;
                z.anchor = None;
            }
            let scale = fit * z.level;
            if let Some((at, canvas)) = z.anchor {
                z.pan = at - canvas * scale;
            } else if z.target <= 1.0 {
                z.pan *= 1.0 - ease;
            }
            let size = Vec2::new(cw * scale, ch * scale);
            let clamp_axis = |pan: f32, picture: f32, area: f32| {
                if picture <= area {
                    0.0
                } else {
                    pan.clamp(area - picture, 0.0)
                }
            };
            z.pan = Vec2::new(
                clamp_axis(z.pan.x, size.x, area_size.x),
                clamp_axis(z.pan.y, size.y, area_size.y),
            );
            self.app.view.zoom[layer] = z;
            sizes.push((size, z.pan, scale));
        }

        for (k, &layer) in layers.iter().enumerate() {
            let (size, pan, scale) = sizes[k];
            self.app.scale = scale;
            let area = area_of(k);
            let full = Rect::from_min_size(area.min + pan, size);
            let strip =
                Rect::from_min_size(cell_origin(k), Vec2::new(STRIP, size.y.min(area_size.y)));
            self.strip(ui, layer, strip);
            self.picture(ui, layer, full, full.intersect(area));
        }
    }

    /// The vertical header strip of a picture: its title, "Brightness", the value with its steppers, "Auto".
    fn strip(&mut self, ui: &mut Ui, layer: usize, rect: Rect) {
        let p = Palette::get(ui.ctx());
        ui.painter().rect_filled(rect, 0.0, p.tool);
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, p.tool_border),
            egui::StrokeKind::Inside,
        );
        let (title, key, l) = if layer == 0 {
            ("Field", "FBrightness", &self.app.project.display.field)
        } else {
            (
                "Intensity",
                "IBrightness",
                &self.app.project.display.intensity,
            )
        };
        let brightness = l.brightness;
        let font = FontId::proportional(12.5);
        // from the bottom up: title, caption, [<] value [>], Auto
        let mut y = rect.bottom() - 6.0;
        let title_w = ui
            .painter()
            .layout_no_wrap(title.into(), font.clone(), p.text)
            .size()
            .x;
        rotated_text(
            ui,
            Pos2::new(rect.center().x, y - title_w / 2.0),
            title,
            font.clone(),
            p.text,
        );
        // a double click on the title shows this picture alone, or both again
        let title_box = Rect::from_min_max(
            Pos2::new(rect.left(), y - title_w - 4.0),
            Pos2::new(rect.right(), y + 4.0),
        );
        let title_resp = ui.interact(
            title_box,
            ui.scope_id().with(("title", layer)),
            Sense::click(),
        );
        let tip = if self.app.view.solo == Some(layer) {
            "Double-click to show both pictures"
        } else {
            "Double-click to show this picture alone"
        };
        let toggle_solo = title_resp
            .on_hover_text(crate::i18n::tr(tip))
            .double_clicked();
        y -= title_w + 12.0;
        let mut new_value = None;
        let mut auto = false;
        let room = y - rect.top();
        if room > 190.0 {
            let cap = ui
                .painter()
                .layout_no_wrap("Brightness".into(), FontId::proportional(11.5), p.gray)
                .size()
                .x;
            rotated_text(
                ui,
                Pos2::new(rect.center().x, y - cap / 2.0),
                "Brightness",
                FontId::proportional(11.5),
                p.gray,
            );
            y -= cap + 8.0;
        }
        if room > 110.0 {
            let step = |ui: &mut Ui, y0: f32, up: bool, tip: &str| {
                let r = Rect::from_min_size(
                    Pos2::new(rect.left() + 2.0, y0 - 20.0),
                    Vec2::new(rect.width() - 4.0, 20.0),
                );
                let resp = ui.interact(r, ui.scope_id().with(("step", layer, tip)), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 0.0, p.button_hover);
                }
                let img = ic::CHEVRON_DOWN.image(p.text);
                let img = if up {
                    img.uv(Rect::from_min_max(Pos2::new(0.0, 1.0), Pos2::new(1.0, 0.0)))
                } else {
                    img
                };
                img.paint_at(
                    ui,
                    Rect::from_center_size(r.center(), ic::CHEVRON_DOWN.size()),
                );
                resp.on_hover_text(tip).clicked()
            };
            // [<] below the value, [>] above it, as the original's rotated box reads bottom to top
            if step(ui, y, false, "Dimmer") {
                new_value = Some(brightness / 1.05);
            }
            y -= 22.0;
            let vr = Rect::from_min_size(
                Pos2::new(rect.left() + 2.0, y - 44.0),
                Vec2::new(rect.width() - 4.0, 44.0),
            );
            let vresp = ui.interact(
                vr,
                ui.scope_id().with(("bright", layer)),
                Sense::click_and_drag(),
            );
            ui.painter().rect_filled(vr, 0.0, p.field);
            ui.painter().rect_stroke(
                vr,
                0.0,
                Stroke::new(
                    1.0,
                    if vresp.hovered() {
                        p.field_hover_border
                    } else {
                        p.field_border
                    },
                ),
                egui::StrokeKind::Inside,
            );
            rotated_text(
                ui,
                vr.center(),
                &wavedude_core::model::part::fmt_num(brightness),
                FontId::proportional(12.0),
                p.text,
            );
            if vresp.dragged() {
                let dy = -vresp.drag_delta().y;
                new_value = Some(brightness * (1.0 + f64::from(dy) * 0.01));
            }
            if vresp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll != 0.0 {
                    new_value = Some(brightness * (1.0 + f64::from(scroll) * 0.002));
                }
            }
            vresp.on_hover_text("Brightness (drag or scroll)");
            y -= 46.0;
            if step(ui, y, true, "Brighter") {
                new_value = Some(brightness * 1.05);
            }
            y -= 24.0;
        }
        // Auto brightness fits the 99.5th percentile of the frame shown
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 2.0, y - 36.0),
            Vec2::new(rect.width() - 4.0, 36.0),
        );
        if r.top() > rect.top() {
            ui.painter().rect_filled(r, 0.0, p.button);
            ui.painter().rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, p.button_border),
                egui::StrokeKind::Inside,
            );
            let ar = ui.interact(r, ui.scope_id().with(("auto", layer)), Sense::click());
            if ar.hovered() {
                ui.painter().rect_filled(r, 0.0, p.button_hover);
            }
            rotated_text(ui, r.center(), "Auto", FontId::proportional(12.0), p.text);
            if ar
                .on_hover_text("Fit the brightness to the frame shown")
                .clicked()
            {
                auto = true;
            }
        }
        if toggle_solo {
            let solo = self.app.view.solo;
            self.app.set_solo(if solo == Some(layer) {
                None
            } else {
                Some(layer)
            });
        }
        if auto {
            self.app.auto_brightness(layer);
        }
        if let Some(v) = new_value {
            let v = v.clamp(1e-4, 1e5);
            self.app
                .edit(Sel::Display, key, &wavedude_core::model::part::fmt_num(v));
        }
    }

    /// One picture. `full` is the whole magnified picture on the screen, `visible` the part of it inside its cell.
    fn picture(&mut self, ui: &mut Ui, layer: usize, full: Rect, visible: Rect) {
        ui.painter().rect_filled(visible, 0.0, Color32::BLACK);
        let spec = self.app.spec.clone();
        match (self.app.picture_inputs(layer), spec) {
            (Some((frame, lut, plane_key, lut_key)), Some(spec)) => {
                let l = if layer == 0 {
                    &self.app.project.display.field
                } else {
                    &self.app.project.display.intensity
                };
                let (w, h) = (full.width().max(1.0), full.height().max(1.0));
                let cb = PictureCallback {
                    layer,
                    frame,
                    dims: (spec.out_width as u32, spec.out_height as u32),
                    plane_key,
                    lut,
                    lut_key,
                    outline: if l.overlay {
                        self.app.outline_reduced.clone()
                    } else {
                        Arc::new(Vec::new())
                    },
                    outline_key: self
                        .app
                        .version
                        .wrapping_mul(2)
                        .wrapping_add(u64::from(l.overlay))
                        ^ (layer as u64) << 56,
                    outline_gain: l.overlay_gain as f32,
                    uv: [
                        (visible.min.x - full.min.x) / w,
                        (visible.min.y - full.min.y) / h,
                        (visible.max.x - full.min.x) / w,
                        (visible.max.y - full.min.y) / h,
                    ],
                };
                ui.painter()
                    .add(egui_wgpu::Callback::new_paint_callback(visible, cb));
            }
            _ => {
                let p = Palette::get(ui.ctx());
                spinner(ui, visible.center(), 16.0, p.gray, self.app.progress());
            }
        }
        // the empty part of a magnified picture moves it; double-clicking it goes back to the whole picture
        let zoomed = self.app.view.zoom[layer].target > 1.001;
        let bg = ui.interact(
            visible,
            ui.scope_id().with(("picture", layer)),
            Sense::click_and_drag(),
        );
        if zoomed && bg.hovered() {
            ui.ctx().set_cursor_icon(if bg.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
        if bg.dragged() {
            let z = &mut self.app.view.zoom[layer];
            z.pan += bg.drag_delta();
            z.anchor = None;
        }
        if bg.double_clicked() {
            let z = &mut self.app.view.zoom[layer];
            z.target = 1.0;
            z.anchor = None;
        }
        self.edge_line(ui, full, visible);
        self.handles(ui, layer, full, visible);
        self.graph_boxes(ui, layer, full, visible);
    }

    /// A 1 px line in the colour of what a wave meets at the canvas edge: red for a wall, blue for a damping rim.
    fn edge_line(&self, ui: &Ui, full: Rect, visible: Rect) {
        let s = &self.app.project.scene;
        let colour = if s.damping_edge < 0 {
            Some(Color32::from_rgb(0, 0, 255))
        } else if s.edges == EdgeMode::Reflective {
            Some(Color32::from_rgb(255, 0, 0))
        } else {
            None
        };
        if let Some(c) = colour {
            ui.painter()
                .with_clip_rect(visible.expand(2.0))
                .rect_stroke(full, 0.0, Stroke::new(1.0, c), egui::StrokeKind::Outside);
        }
    }

    fn handles(&mut self, ui: &mut Ui, layer: usize, full: Rect, visible: Rect) {
        let s = self.app.scale;
        let to_screen = |x: f64, y: f64| full.min + Vec2::new(x as f32 * s, y as f32 * s);
        let d = self.app.project.display.clone();
        let sel = self.app.sel;
        let hl = self.app.highlight_set();
        let mut items: Vec<Item> = Vec::new();
        let p = &self.app.project;
        for (i, x) in p.sources.iter().enumerate() {
            items.push(Item {
                what: DragWhat::Source(i),
                pos: to_screen(x.x as f64, x.y as f64),
                selected: sel == Sel::Source(i) || hl.contains(&ItemRef::Source(i)),
                look: Look::Glyph(&ic::SOURCE_GLYPH),
                label: x.name.clone(),
            });
        }
        for (i, x) in p.parts.iter().enumerate() {
            items.push(Item {
                what: DragWhat::Part(i),
                pos: to_screen(x.x as f64, x.y as f64),
                selected: sel == Sel::Part(i) || hl.contains(&ItemRef::Part(i)),
                look: Look::Glyph(&ic::PART_GLYPH),
                label: x.name.clone(),
            });
        }
        let mut lines: Vec<(Pos2, Pos2, bool)> = Vec::new();
        // a laser shows its aperture and an arrow along the beam; the selected one can be turned by its tip
        for (i, x) in p.sources.iter().enumerate() {
            let Some(l) = &x.laser else { continue };
            let selected = sel == Sel::Source(i) || hl.contains(&ItemRef::Source(i));
            let (dx, dy) = l.direction();
            let (cx, cy, half) = (x.x as f64, x.y as f64, l.width / 2.0);
            let tip = to_screen(cx + dx * crate::app::LASER_ARROW, cy + dy * crate::app::LASER_ARROW);
            if d.handles_in_preview || selected {
                lines.push((to_screen(cx + dy * half, cy - dx * half), to_screen(cx - dy * half, cy + dx * half), selected));
                lines.push((to_screen(cx, cy), tip, selected));
            }
            if sel == Sel::Source(i) {
                items.push(Item {
                    what: DragWhat::LaserAim(i),
                    pos: tip,
                    selected: true,
                    look: Look::Round,
                    label: String::new(),
                });
            }
        }
        for (i, x) in p.probes.iter().enumerate() {
            if (x.layer == ProbeLayer::Field) != (layer == 0) {
                continue;
            }
            let selected = sel == Sel::Probe(i) || hl.contains(&ItemRef::Probe(i));
            items.push(Item {
                what: DragWhat::ProbeA(i),
                pos: to_screen(x.ax as f64, x.ay as f64),
                selected,
                look: Look::Glyph(&ic::PROBE_GLYPH),
                label: x.name.clone(),
            });
            if x.kind == ProbeKind::Line {
                items.push(Item {
                    what: DragWhat::ProbeB(i),
                    pos: to_screen(x.bx as f64, x.by as f64),
                    selected,
                    look: Look::Glyph(&ic::PROBE_GLYPH),
                    label: String::new(),
                });
                lines.push((
                    to_screen(x.ax as f64, x.ay as f64),
                    to_screen(x.bx as f64, x.by as f64),
                    selected,
                ));
            }
        }
        // the selected part's shape has a handle on each of its vertices
        if let Sel::Part(i) = sel {
            if let Some(part) = p.parts.get(i) {
                for v in vertices::list(part) {
                    let at = vertices::to_world(part, v.at);
                    let pos = to_screen(at.0, at.1);
                    let look = if matches!(v.role, Role::NodeIn | Role::NodeOut) {
                        Look::Round
                    } else {
                        Look::Square
                    };
                    if matches!(v.role, Role::NodeIn | Role::NodeOut) {
                        if let Some(n) = part.nodes.get(v.index) {
                            let node = vertices::to_world(part, (n.x, n.y));
                            lines.push((to_screen(node.0, node.1), pos, true));
                        }
                    }
                    items.push(Item {
                        what: DragWhat::Vertex(i, v.role, v.index),
                        pos,
                        selected: true,
                        look,
                        label: String::new(),
                    });
                }
            }
        }
        let painter = ui.painter().with_clip_rect(visible);
        for (a, b, selected) in lines {
            if d.handles_in_preview || selected {
                painter.line_segment([a, b], Stroke::new(3.0, Color32::from_black_alpha(140)));
                painter.line_segment(
                    [a, b],
                    Stroke::new(1.5, if selected { HANDLE_SEL } else { HANDLE }),
                );
            }
        }
        let mut begun = None;
        for (n, item) in items.into_iter().enumerate() {
            let Item {
                what,
                pos,
                selected,
                look,
                label,
            } = item;
            if !(d.handles_in_preview || selected) || !visible.expand(12.0).contains(pos) {
                continue;
            }
            let hit = Rect::from_center_size(
                pos,
                Vec2::splat(if matches!(look, Look::Glyph(_)) {
                    18.0
                } else {
                    14.0
                }),
            );
            let r = ui.interact(
                hit.intersect(visible),
                ui.scope_id().with(("handle", layer, n)),
                Sense::click_and_drag(),
            );
            let colour = if selected || r.hovered() {
                HANDLE_SEL
            } else {
                HANDLE
            };
            match look {
                Look::Glyph(glyph) => {
                    glyph.paint(ui, hit, Color32::from_black_alpha(160));
                    glyph.paint(ui, hit.shrink(1.0), colour);
                }
                Look::Square => {
                    let colour = if r.hovered() || r.dragged() {
                        HANDLE_SEL
                    } else {
                        Color32::WHITE
                    };
                    painter.rect_filled(
                        Rect::from_center_size(pos, Vec2::splat(9.0)),
                        0.0,
                        Color32::from_black_alpha(200),
                    );
                    painter.rect_filled(Rect::from_center_size(pos, Vec2::splat(7.0)), 0.0, colour);
                }
                Look::Round => {
                    painter.circle_filled(pos, 4.5, Color32::from_black_alpha(200));
                    painter.circle_filled(
                        pos,
                        3.5,
                        if r.hovered() || r.dragged() {
                            HANDLE_SEL
                        } else {
                            Color32::from_rgb(0x9c, 0xdc, 0xfe)
                        },
                    );
                }
            }
            if r.hovered() && !matches!(look, Look::Glyph(_)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if (d.labels_in_preview || selected) && !label.is_empty() {
                let t = Pos2::new(pos.x + 11.0, pos.y - 1.0);
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    painter.text(
                        t + Vec2::new(dx, dy),
                        Align2::LEFT_CENTER,
                        &label,
                        FontId::proportional(11.5),
                        Color32::from_black_alpha(200),
                    );
                }
                painter.text(
                    t,
                    Align2::LEFT_CENTER,
                    &label,
                    FontId::proportional(11.5),
                    colour,
                );
            }
            if r.drag_started() || r.clicked() && self.app.drag.is_none() {
                if let Some(m) = r.interact_pointer_pos() {
                    begun = Some((what, (m.x, m.y)));
                }
            }
            if r.dragged() {
                if let Some(m) = r.interact_pointer_pos() {
                    if begun.is_none() {
                        self.app.drag_to((m.x, m.y));
                    }
                }
            }
            if r.drag_stopped() || (r.clicked() && self.app.drag.is_some()) {
                self.app.end_drag();
            }
        }
        if let Some((what, m)) = begun {
            self.app.begin_drag(what, m);
        }
    }

    /// The probes' graph boxes lie over the picture of the layer they measure, where their `Box x` and `Box y` put them.
    fn graph_boxes(&mut self, ui: &mut Ui, layer: usize, full: Rect, visible: Rect) {
        let p = Palette::get(ui.ctx());
        let s = self.app.scale;
        let traces = self.app.traces();
        let every = self.app.project.simulation.visualize_every.max(1) as usize;
        let position = self.app.shown_position();
        let sel = self.app.sel;
        let hl = self.app.highlight_set();
        let mut moves: Vec<(usize, i32, i32)> = Vec::new();
        let mut pick = None;
        // probes inside blocks are drawn too; only the project's own, which come first, can be moved
        let flat = self.app.project.flattened();
        let own = self.app.project.probes.len();
        for (i, pr) in flat.probes.iter().enumerate() {
            if !pr.active || (pr.layer == ProbeLayer::Field) != (layer == 0) {
                continue;
            }
            let (w, h) = pr.box_size.dims().unwrap_or((pr.box_width, pr.box_height));
            let size = Vec2::new(w as f32 * s, h as f32 * s).max(Vec2::new(80.0, 48.0));
            let min = full.min + Vec2::new(pr.box_x as f32 * s, pr.box_y as f32 * s);
            let b = Rect::from_min_size(min, size).intersect(visible);
            if b.width() < 20.0 || b.height() < 20.0 {
                continue;
            }
            let r = ui.interact(
                b,
                ui.scope_id().with(("graph", layer, i)),
                Sense::click_and_drag(),
            );
            let selected = sel == Sel::Probe(i) || hl.contains(&ItemRef::Probe(i));
            let painter = ui.painter().with_clip_rect(visible);
            painter.rect_filled(
                b,
                0.0,
                Color32::from_rgba_unmultiplied(0x14, 0x14, 0x14, 0xe6),
            );
            painter.rect_stroke(
                b,
                0.0,
                Stroke::new(1.0, if selected { HANDLE_SEL } else { p.border }),
                egui::StrokeKind::Inside,
            );
            let t = traces.iter().find(|t| t.name == pr.name);
            let (values, label) = graph_values(
                pr,
                t,
                position,
                every,
                self.app.project.simulation.steps.max(1) as usize,
            );
            painter.text(
                b.left_top() + Vec2::new(5.0, 3.0),
                Align2::LEFT_TOP,
                &pr.name,
                FontId::proportional(11.0),
                Color32::from_gray(0xdd),
            );
            painter.text(
                b.right_top() + Vec2::new(-5.0, 3.0),
                Align2::RIGHT_TOP,
                label,
                FontId::proportional(10.0),
                Color32::GRAY,
            );
            let plot =
                Rect::from_min_max(b.min + Vec2::new(4.0, 18.0), b.max - Vec2::new(4.0, 4.0));
            draw_graph(ui, plot, pr, &values);
            if i < own && (r.clicked() || r.drag_started()) {
                pick = Some(Sel::Probe(i));
            }
            if i < own && r.dragged() && s > 0.0 {
                let dv = r.drag_delta() / s;
                moves.push((
                    i,
                    pr.box_x + dv.x.round() as i32,
                    pr.box_y + dv.y.round() as i32,
                ));
            }
        }
        drop(flat);
        if let Some(sl) = pick {
            self.app.sel = sl;
        }
        for (i, x, y) in moves {
            self.app.edit(Sel::Probe(i), "BoxX", &x.to_string());
            self.app.edit(Sel::Probe(i), "BoxY", &y.to_string());
        }
    }

    // ------------------------------------------------------------ timeline
    pub(super) fn timeline(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        let n = self.app.frame_count();
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 34.0),
            Sense::click_and_drag(),
        );
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, p.tool);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, p.tool_border),
            egui::StrokeKind::Inside,
        );
        let (x0, x1) = (rect.left() + 10.0, rect.right() - 10.0);
        let span = (n.max(2) - 1) as f32;
        let x_of = |k: usize| x0 + (x1 - x0) * k as f32 / span;
        // ticks: one every frame when there is room, the labels every so many
        let px_per_frame = (x1 - x0) / span;
        let mut label_every = 1usize;
        for c in [
            1usize, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000,
        ] {
            label_every = c;
            if c as f32 * px_per_frame >= 46.0 {
                break;
            }
        }
        let minor_every = if px_per_frame >= 3.0 {
            1
        } else {
            (3.0 / px_per_frame).ceil() as usize
        };
        let mut k = 0;
        while k < n {
            let x = x_of(k).round() + 0.5;
            let major = k % label_every == 0;
            let top = if major {
                rect.bottom() - 12.0
            } else {
                rect.bottom() - 6.0
            };
            painter.line_segment(
                [Pos2::new(x, top), Pos2::new(x, rect.bottom() - 1.0)],
                Stroke::new(1.0, p.tick),
            );
            if major {
                painter.text(
                    Pos2::new(x, rect.top() + 3.0),
                    Align2::CENTER_TOP,
                    k.to_string(),
                    FontId::proportional(10.5),
                    p.gray,
                );
            }
            k += minor_every;
        }
        // the export range
        let d = &self.app.project.display;
        let (from, to) = (
            d.export_from.max(0) as usize,
            if d.export_to > 0 {
                d.export_to as usize
            } else {
                n - 1
            },
        );
        if d.export_from > 0 || d.export_to > 0 {
            let r = Rect::from_min_max(
                Pos2::new(x_of(from.min(n - 1)), rect.top()),
                Pos2::new(x_of(to.min(n - 1)), rect.bottom()),
            );
            painter.rect_filled(r, 0.0, p.accent.gamma_multiply(0.18));
            for x in [r.left(), r.right()] {
                painter.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(1.5, p.accent),
                );
            }
        }
        // the playhead with its badge
        let px = x_of(self.app.position.min(n - 1)).round();
        painter.line_segment(
            [
                Pos2::new(px + 0.5, rect.top()),
                Pos2::new(px + 0.5, rect.bottom()),
            ],
            Stroke::new(1.0, p.accent),
        );
        let badge = painter.layout_no_wrap(
            self.app.position.to_string(),
            FontId::proportional(10.5),
            Color32::WHITE,
        );
        let br = Rect::from_center_size(
            Pos2::new(px + 0.5, rect.top() + 8.0),
            badge.size() + Vec2::new(8.0, 2.0),
        );
        painter.rect_filled(br, 0.0, p.accent);
        painter.galley(br.center() - badge.size() / 2.0, badge, Color32::WHITE);
        if resp.is_pointer_button_down_on() {
            if let Some(m) = resp.interact_pointer_pos() {
                let k = (((m.x - x0) / (x1 - x0)).clamp(0.0, 1.0) * span).round() as usize;
                self.app.playing = false;
                self.app.set_position(k.min(n - 1));
                self.app.view.active = Pane::Preview;
            }
        }
    }

    // ------------------------------------------------------------ transport
    pub(super) fn transport(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        let n = self.app.frame_count();
        egui::Frame::new()
            .fill(p.tool)
            .inner_margin(egui::Margin::symmetric(4, 3))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                ui.horizontal(|ui| {
                    let state = self.app.run.as_ref().map(|r| r.state());
                    let active = self
                        .app
                        .run
                        .as_ref()
                        .map(|r| r.is_active())
                        .unwrap_or(false);
                    if ui.button("Design").on_hover_text("Design view: outlines and cell lines, nothing is computed (D)").clicked() {
                        self.app.set_design(true);
                    }
                    sep(ui, p.separator);
                    if icon_button(ui, &ic::RUN, "Run (F5)", true, false).clicked() {
                        self.request_run();
                    }
                    let paused = state == Some(RunState::Paused);
                    if icon_button(
                        ui,
                        &ic::PAUSE_RUN,
                        if paused {
                            "Resume the simulation (F6)"
                        } else {
                            "Pause the simulation (F6)"
                        },
                        active || paused,
                        paused,
                    )
                    .clicked()
                    {
                        self.app.toggle_pause();
                    }
                    sep(ui, p.separator);
                    let play = if self.app.playing {
                        (&ic::PAUSE, "Pause (Space)")
                    } else {
                        (&ic::PLAY, "Play (Space)")
                    };
                    if icon_button(ui, play.0, play.1, true, false).clicked() {
                        self.toggle_playback();
                    }
                    if icon_button(
                        ui,
                        &ic::STEP_BACK,
                        "Previous frame (,)",
                        self.app.position > 0,
                        false,
                    )
                    .clicked()
                    {
                        self.app.playing = false;
                        self.app.set_position(self.app.position - 1);
                    }
                    if icon_button(
                        ui,
                        &ic::STEP_FORWARD,
                        "Next frame (.)",
                        self.app.position + 1 < n,
                        false,
                    )
                    .clicked()
                    {
                        self.app.playing = false;
                        self.app.set_position(self.app.position + 1);
                    }
                    sep(ui, p.separator);
                    let pos = self.app.position.to_string();
                    if icon_button(
                        ui,
                        &ic::SET_IN,
                        "Start the export range at this frame (I)",
                        true,
                        false,
                    )
                    .clicked()
                    {
                        self.app.edit(Sel::Display, "ExportFrom", &pos);
                    }
                    if icon_button(
                        ui,
                        &ic::SET_OUT,
                        "End the export range at this frame (O)",
                        true,
                        false,
                    )
                    .clicked()
                    {
                        self.app.edit(Sel::Display, "ExportTo", &pos);
                    }
                    if icon_button(
                        ui,
                        &ic::CLEAR_RANGE,
                        "Clear the export range (X)",
                        true,
                        false,
                    )
                    .clicked()
                    {
                        self.app.edit(Sel::Display, "ExportFrom", "0");
                        self.app.edit(Sel::Display, "ExportTo", "0");
                    }
                    sep(ui, p.separator);
                    if icon_button(ui, &ic::LOOP, "Loop (L)", true, self.app.looping).clicked() {
                        self.app.looping = !self.app.looping;
                    }
                    if icon_button(
                        ui,
                        &ic::LIVE,
                        "Follow the newest frame while a run is in progress (F)",
                        true,
                        self.app.view.live,
                    )
                    .clicked()
                    {
                        self.app.view.live = !self.app.view.live;
                    }
                    sep(ui, p.separator);
                    let step = self.app.position as u64
                        * self.app.project.simulation.visualize_every.max(1) as u64;
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}   step {}",
                            self.app.position,
                            n.saturating_sub(1),
                            step
                        ))
                        .color(p.text),
                    );
                    // a ring that turns while the engine works, filling as the run steps, with the share beside it
                    let progress = self.app.progress();
                    if self.app.computing || self.app.preparing() || progress.is_some() {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        spinner(ui, r.center(), 7.0, p.text, progress);
                        resp.on_hover_text(match progress {
                            Some(f) => format!(
                                "The simulation is running: {:.0} % of the steps",
                                f * 100.0
                            ),
                            None => "Computing a frame".to_string(),
                        });
                        if let Some(f) = progress {
                            ui.label(
                                egui::RichText::new(format!("{:.0} %", f * 100.0)).color(p.gray),
                            );
                        }
                    }
                    sep(ui, p.separator);
                    ui.label(egui::RichText::new("Speed").color(p.gray));
                    let mut speed = self.app.speed;
                    egui::ComboBox::from_id_salt("speed")
                        .width(64.0)
                        .selected_text(format!("{}x", fmt_speed(speed)))
                        .show_ui(ui, |ui| {
                            for s in [0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 4.0, 8.0] {
                                ui.selectable_value(&mut speed, s, format!("{}x", fmt_speed(s)));
                            }
                        });
                    self.app.speed = speed;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let v = &mut self.app.view;
                        let d = self.app.project.display.clone();
                        let mut toggles: Vec<(&str, &str)> = Vec::new();
                        if icon_button(
                            ui,
                            &ic::STACKED,
                            "Pictures above each other",
                            true,
                            v.stacked,
                        )
                        .clicked()
                        {
                            v.stacked = true;
                        }
                        if icon_button(
                            ui,
                            &ic::SIDE_BY_SIDE,
                            "Pictures side by side",
                            true,
                            !v.stacked,
                        )
                        .clicked()
                        {
                            v.stacked = false;
                        }
                        sep(ui, p.separator);
                        // the magnification of the pictures: a pinch or Ctrl/Cmd and the wheel work as well
                        let shown = match self.app.view.solo {
                            Some(l) => l,
                            None => {
                                if self.app.project.display.field.preview {
                                    0
                                } else {
                                    1
                                }
                            }
                        };
                        let (zoom, zoomed) = (self.app.view.zoom[shown].target, self.app.zoomed());
                        if ui
                            .add_enabled(
                                zoom < 40.0,
                                egui::Button::new("+").min_size(Vec2::new(20.0, 20.0)),
                            )
                            .on_hover_text(crate::i18n::tr("Zoom in (Ctrl++)"))
                            .clicked()
                        {
                            self.app.zoom_by(1.5);
                        }
                        if ui
                            .add_enabled(
                                zoomed,
                                egui::Button::new(format!("{:.0} %", zoom * 100.0))
                                    .min_size(Vec2::new(54.0, 20.0)),
                            )
                            .on_hover_text(crate::i18n::tr("Fit the pictures (Ctrl+0)"))
                            .clicked()
                        {
                            self.app.zoom_fit();
                        }
                        if ui
                            .add_enabled(
                                zoomed,
                                egui::Button::new("−").min_size(Vec2::new(20.0, 20.0)),
                            )
                            .on_hover_text(crate::i18n::tr("Zoom out (Ctrl+-)"))
                            .clicked()
                        {
                            self.app.zoom_by(1.0 / 1.5);
                        }
                        sep(ui, p.separator);
                        // which pictures are shown: both, or one alone filling the whole pane
                        let solo = self.app.view.solo;
                        let mut pick = None;
                        for (text, value) in
                            [("Intensity", Some(1)), ("Field", Some(0)), ("Both", None)]
                        {
                            if ui
                                .selectable_label(solo == value, text)
                                .on_hover_text(crate::i18n::tr(match value {
                                    None => "Show both pictures",
                                    Some(0) => "Show the field picture alone, filling the pane",
                                    _ => "Show the intensity picture alone, filling the pane",
                                }))
                                .clicked()
                            {
                                pick = Some(value);
                            }
                        }
                        if let Some(v) = pick {
                            self.app.set_solo(v);
                        }
                        sep(ui, p.separator);
                        if icon_button(
                            ui,
                            &ic::INTENSITY,
                            "Show the intensity picture",
                            true,
                            d.intensity.preview,
                        )
                        .clicked()
                        {
                            toggles.push((
                                "IPreview",
                                if d.intensity.preview { "false" } else { "true" },
                            ));
                        }
                        if icon_button(
                            ui,
                            &ic::FIELD,
                            "Show the field picture",
                            true,
                            d.field.preview,
                        )
                        .clicked()
                        {
                            toggles
                                .push(("FPreview", if d.field.preview { "false" } else { "true" }));
                        }
                        for (k, val) in toggles {
                            self.app.edit(Sel::Display, k, val);
                        }
                    });
                });
            });
    }
}

fn fmt_speed(s: f64) -> String {
    if (s - s.round()).abs() < 1e-9 {
        format!("{}", s as i64)
    } else {
        format!("{}", s)
    }
}

fn sep(ui: &mut Ui, colour: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 22.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(r.center().x, r.top() + 3.0),
            Pos2::new(r.center().x, r.bottom() - 3.0),
        ],
        Stroke::new(1.0, colour),
    );
}
