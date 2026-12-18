//! The design view: the circuit as outlines on the grid of the simulation. Nothing is simulated here.

use eframe::egui::{self, Align2, Color32, FontId, Key, Modifiers, PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use wavedude_core::model::*;
use wavedude_core::paint::WaveContext;

use super::Shell;
use crate::design::{Gesture, HandleKind, Pick};
use crate::vertices::{self, Role};
use crate::theme::Palette;

/// Screen distance in points within which the pointer takes hold of a thing.
const REACH: f32 = 7.0;

const GLASS: Color32 = Color32::from_rgb(0x8a, 0xb4, 0xe8);
const MIRROR: Color32 = Color32::from_rgb(0xe8, 0xd4, 0x6a);
const ABSORBER: Color32 = Color32::from_rgb(0xb0, 0x7a, 0x55);
const KERR: Color32 = Color32::from_rgb(0xd0, 0x7a, 0xd8);
const WIRE: Color32 = Color32::from_rgb(0x4e, 0xc9, 0xb0);
const SOURCE: Color32 = Color32::from_rgb(0xff, 0x8a, 0x6a);
const PROBE: Color32 = Color32::from_rgb(0x9a, 0xe0, 0x70);
const PORT: Color32 = Color32::from_rgb(0xff, 0xc8, 0x3a);

/// Lines of one item in canvas coordinates.
struct Drawn {
    pick: Pick,
    name: String,
    lines: Vec<(Vec<(f64, f64)>, bool)>,
    colour: Color32,
    dim: bool,
}

impl Drawn {
    fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut pts = self.lines.iter().flat_map(|l| l.0.iter());
        let first = pts.next()?;
        Some(pts.fold((first.0, first.1, first.0, first.1), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))))
    }

    /// Whether the point is on a line (within `reach`) or inside a closed one.
    fn hit(&self, at: (f64, f64), reach: f64) -> bool {
        self.lines.iter().any(|(pts, closed)| {
            let n = pts.len();
            let mut inside = false;
            for i in 0..n {
                if i + 1 == n && !closed {
                    break;
                }
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let l2 = (dx * dx + dy * dy).max(1e-12);
                let t = (((at.0 - a.0) * dx + (at.1 - a.1) * dy) / l2).clamp(0.0, 1.0);
                if (at.0 - a.0 - t * dx).hypot(at.1 - a.1 - t * dy) <= reach {
                    return true;
                }
                if (a.1 > at.1) != (b.1 > at.1) && at.0 < dx * (at.1 - a.1) / dy + a.0 {
                    inside = !inside;
                }
            }
            *closed && inside
        })
    }
}

fn lines_of(part: &Part, ctx: &WaveContext) -> Vec<(Vec<(f64, f64)>, bool)> {
    let (sin, cos) = part.angle.to_radians().sin_cos();
    part.kind
        .def()
        .outline(part, ctx)
        .into_iter()
        .map(|l| {
            let pts = l.points.iter().map(|&(u, v)| (part.x as f64 + cos * u - sin * v, part.y as f64 + sin * u + cos * v)).collect();
            (pts, l.closed)
        })
        .collect()
}

fn colour_of(p: &Part) -> Color32 {
    if p.kind == PartKind::Absorber {
        ABSORBER
    } else if p.kind.def().needs_kerr(p) {
        KERR
    } else if p.has("Mirror") && p.flag("Mirror") {
        MIRROR
    } else {
        GLASS
    }
}

/// Every part, wire and instance as outlines, in drawing order.
fn drawn(p: &Project) -> Vec<Drawn> {
    let ctx = WaveContext { wave_speed: p.simulation.wave_speed, source_frequency_scale: p.simulation.source_frequency_scale };
    let mut out = Vec::new();
    for (i, part) in p.parts.iter().enumerate() {
        out.push(Drawn { pick: Pick::Part(i), name: part.name.clone(), lines: lines_of(part, &ctx), colour: colour_of(part), dim: !part.enabled });
    }
    for (i, inst) in p.instances.iter().enumerate() {
        let mut shown = p.clone_instance_parts(i);
        let lines = shown.drain(..).flat_map(|part| lines_of(&part, &ctx)).collect();
        out.push(Drawn { pick: Pick::Instance(i), name: inst.name.clone(), lines, colour: GLASS, dim: !inst.enabled });
    }
    for (i, w) in p.wires.iter().enumerate() {
        if let Some(part) = p.wire_part(i) {
            out.push(Drawn { pick: Pick::Wire(i), name: w.name.clone(), lines: lines_of(&part, &ctx), colour: WIRE, dim: !w.enabled });
        }
    }
    out
}

/// The parts an instance stands for, shown even while it is switched off.
trait InstanceParts {
    fn clone_instance_parts(&self, i: usize) -> Vec<Part>;
}

impl InstanceParts for Project {
    fn clone_instance_parts(&self, i: usize) -> Vec<Part> {
        if self.instances[i].enabled {
            return self.expand_instance(i).1;
        }
        let mut one = Project { instances: vec![self.instances[i].clone()], components: self.components.clone(), ..Project::new() };
        one.instances[0].enabled = true;
        one.expand_instance(0).1
    }
}

struct Frame {
    origin: Pos2,
    scale: f32,
}

impl Frame {
    fn screen(&self, p: (f64, f64)) -> Pos2 {
        self.origin + Vec2::new(p.0 as f32, p.1 as f32) * self.scale
    }
    fn canvas(&self, p: Pos2) -> (f64, f64) {
        let v = (p - self.origin) / self.scale;
        (v.x as f64, v.y as f64)
    }
}

impl Shell {
    pub(super) fn design_view(&mut self, ui: &mut Ui) {
        self.app.prune_picks();
        self.design_keys(ui.ctx());
        self.design_toolbar(ui);
        self.design_canvas(ui);
    }

    fn design_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if key(Key::R) {
            self.app.design_turn(false);
        }
        if key(Key::F) {
            self.app.design_turn(true);
        }
        if key(Key::Escape) {
            self.app.design.gesture = Gesture::None;
            self.app.design_select(None, false);
        }
        let step = if self.app.design.snap { 10 } else { 1 };
        for (k, dx, dy) in [(Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0), (Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1)] {
            if key(k) {
                self.app.design_nudge(dx * step, dy * step);
            }
        }
    }

    fn design_toolbar(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        egui::Frame::new().fill(p.tool).inner_margin(egui::Margin::symmetric(6, 3)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(name) = self.app.editing.last().map(|e| e.block.clone()) {
                    ui.label(RichText::new(format!("Editing block “{name}”")).color(PORT).strong());
                    if ui.button("Done").on_hover_text("Write the changes back into the block").clicked() {
                        self.app.finish_block();
                    }
                    ui.separator();
                }
                ui.menu_button("Add block", |ui| self.block_menu(ui));
                let can = self.app.can_make_block();
                if ui.add_enabled(can, egui::Button::new("Make block")).on_hover_text("Pack the selected items into a reusable block").clicked() {
                    self.app.make_block();
                }
                let inst = matches!(self.app.sel, crate::props::Sel::Instance(_));
                let block = self.app.selected_block();
                if ui.add_enabled(block.is_some(), egui::Button::new("Edit block")).clicked() {
                    if let Some(b) = &block {
                        self.app.edit_block(b);
                    }
                }
                if ui.add_enabled(inst, egui::Button::new("Unpack")).on_hover_text("Replace the instance by its parts").clicked() {
                    self.app.unpack_selected();
                }
                ui.separator();
                let any = !self.app.design.picks.is_empty();
                if ui.add_enabled(any, egui::Button::new("Rotate (R)")).clicked() {
                    self.app.design_turn(false);
                }
                if ui.add_enabled(any, egui::Button::new("Flip (F)")).clicked() {
                    self.app.design_turn(true);
                }
                if ui.add_enabled(any, egui::Button::new("Duplicate")).clicked() {
                    self.app.design_duplicate();
                }
                ui.separator();
                ui.checkbox(&mut self.app.design.cells, "Cell lines");
                ui.checkbox(&mut self.app.design.names, "Names");
                ui.checkbox(&mut self.app.design.snap, "Snap 10");
                if ui.button("Fit").clicked() {
                    self.app.design.zoom = 1.0;
                    self.app.design.pan = Vec2::ZERO;
                }
                ui.separator();
                if ui.button("Simulate").on_hover_text("Leave the design view and run (F5)").clicked() {
                    self.app.set_design(false);
                    self.request_run();
                }
            });
        });
    }

    /// The blocks to place, at the middle of the canvas.
    pub(super) fn block_menu(&mut self, ui: &mut Ui) {
        let (own, built) = self.app.block_names();
        let saved = self.app.library_names();
        let built: Vec<String> = built.into_iter().filter(|b| !saved.contains(b)).collect();
        let (x, y) = (self.app.project.scene.width / 2, self.app.project.scene.height / 2);
        for name in &own {
            if ui.button(name).clicked() {
                self.app.place_block(name, x, y);
                ui.close();
            }
        }
        if !own.is_empty() && !saved.is_empty() {
            ui.separator();
        }
        for name in &saved {
            if ui.button(format!("{name} (library)")).clicked() {
                self.app.place_block(name, x, y);
                ui.close();
            }
        }
        if !own.is_empty() && !built.is_empty() {
            ui.separator();
        }
        for name in &built {
            if ui.button(format!("{name} (built in)")).clicked() {
                self.app.place_block(name, x, y);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Import block…").clicked() {
            self.app.import_block();
            ui.close();
        }
        if !self.app.library.is_empty() {
            let names: Vec<String> = self.app.library.iter().map(|(n, _)| n.clone()).collect();
            ui.menu_button("Remove from library", |ui| {
                for n in names {
                    if ui.button(&n).clicked() {
                        self.app.remove_from_library(&n);
                        ui.close();
                    }
                }
            });
        }
        if let Some(b) = self.app.selected_block() {
            if ui.button(format!("Export “{b}”…")).clicked() {
                self.app.export_block(&b);
                ui.close();
            }
            if ui.button(format!("Save “{b}” to the library")).clicked() {
                self.app.save_to_library(&b);
                ui.close();
            }
            if ui.button(format!("Copy “{b}” as a new block")).clicked() {
                self.app.copy_block(&b);
                ui.close();
            }
        }
    }

    fn design_canvas(&mut self, ui: &mut Ui) {
        let pal = Palette::get(ui.ctx());
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let area = resp.rect;
        let (w, h) = (self.app.project.scene.width as f32, self.app.project.scene.height as f32);
        // the damping rim is drawn around the canvas and fits into the view with it
        let around = 2.0 * self.app.project.scene.rim() as f32;
        let fit = ((area.width() - 40.0) / (w + around)).min((area.height() - 40.0) / (h + around)).max(0.02);
        let frame_for = |zoom: f32, pan: Vec2| {
            let scale = fit * zoom;
            Frame { origin: area.center() - Vec2::new(w, h) * scale / 2.0 + pan, scale }
        };

        // zoom about the pointer
        if let Some(pointer) = resp.hover_pos() {
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta.y * 0.0025).exp());
            if (factor - 1.0).abs() > 1e-4 {
                let before = frame_for(self.app.design.zoom, self.app.design.pan);
                let at = before.canvas(pointer);
                let zoom = (self.app.design.zoom * factor).clamp(0.3, 60.0);
                let after = frame_for(zoom, self.app.design.pan);
                self.app.design.pan += pointer - after.screen(at);
                self.app.design.zoom = zoom;
            }
        }
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            self.app.design.pan += resp.drag_delta();
        }
        let fr = frame_for(self.app.design.zoom, self.app.design.pan);
        let painter = painter.with_clip_rect(area);

        painter.rect_filled(area, 0.0, pal.document);
        let board = Rect::from_min_max(fr.screen((0.0, 0.0)), fr.screen((w as f64, h as f64)));
        painter.rect_filled(board, 0.0, Color32::from_rgb(0x12, 0x14, 0x18));
        if self.app.design.cells {
            cell_lines(&painter, &fr, area, w as i32, h as i32);
        }
        painter.rect_stroke(board, 0.0, Stroke::new(1.0, pal.gray), StrokeKind::Outside);
        let rim = self.app.project.scene.rim() as f32;
        if rim > 0.0 {
            painter.rect_stroke(board.expand(rim * fr.scale), 0.0, Stroke::new(1.0, pal.border), StrokeKind::Outside);
        }

        let items = drawn(&self.app.project);
        let selected = |k: Pick| self.app.design.picks.contains(&k);
        for d in &items {
            let sel = selected(d.pick);
            let mut colour = if sel { Color32::WHITE } else { d.colour };
            if d.dim {
                colour = colour.gamma_multiply(0.35);
            }
            let stroke = Stroke::new(if sel { 2.0 } else { 1.2 }, colour);
            for (pts, closed) in &d.lines {
                let pts: Vec<Pos2> = pts.iter().map(|&p| fr.screen(p)).collect();
                painter.add(if *closed { Shape::closed_line(pts, stroke) } else { Shape::line(pts, stroke) });
            }
            let Some(b) = d.bounds() else { continue };
            let top = fr.screen((b.0, b.1));
            if matches!(d.pick, Pick::Instance(_)) {
                let r = Rect::from_min_max(top, fr.screen((b.2, b.3))).expand(6.0);
                painter.rect_stroke(r, 3.0, Stroke::new(1.0, if sel { Color32::WHITE } else { pal.gray }), StrokeKind::Outside);
                painter.text(r.left_top() - Vec2::new(0.0, 2.0), Align2::LEFT_BOTTOM, &d.name, FontId::proportional(12.0), pal.text);
            } else if self.app.design.names && !matches!(d.pick, Pick::Wire(_)) {
                painter.text(fr.screen(((b.0 + b.2) / 2.0, b.1)) - Vec2::new(0.0, 2.0), Align2::CENTER_BOTTOM, &d.name, FontId::proportional(10.5), pal.gray);
            }
        }

        // sources and probes: the project's own can be picked, those inside blocks are only shown
        let flat = self.app.project.flattened();
        let own_sources = self.app.project.sources.len();
        for (i, s) in flat.sources.iter().enumerate() {
            let at = fr.screen((s.x as f64, s.y as f64));
            let sel = i < own_sources && selected(Pick::Source(i));
            let mut colour = if sel { Color32::WHITE } else { SOURCE };
            if !s.enabled {
                colour = colour.gamma_multiply(0.35);
            }
            painter.circle_stroke(at, if i < own_sources { 5.0 } else { 3.5 }, Stroke::new(1.5, colour));
            if let Some(l) = &s.laser {
                let (dx, dy) = l.direction();
                let dir = Vec2::new(dx as f32, dy as f32);
                let side = Vec2::new(-dir.y, dir.x);
                let half = (l.width as f32 / 2.0 * fr.scale).max(3.0);
                painter.line_segment([at - side * half, at + side * half], Stroke::new(2.0, colour));
                painter.arrow(at, dir * 26.0, Stroke::new(1.5, colour));
            }
            if self.app.design.names {
                let when = if s.schedule.is_empty() { String::new() } else { format!("  [{}]", s.schedule) };
                painter.text(at + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, format!("{}{when}", s.name), FontId::proportional(10.5), colour);
            }
        }
        let own_probes = self.app.project.probes.len();
        for (i, q) in flat.probes.iter().enumerate() {
            let sel = i < own_probes && selected(Pick::Probe(i));
            let mut colour = if sel { Color32::WHITE } else { PROBE };
            if !q.active {
                colour = colour.gamma_multiply(0.35);
            }
            let a = fr.screen((q.ax as f64, q.ay as f64));
            painter.line_segment([a - Vec2::new(5.0, 5.0), a + Vec2::new(5.0, 5.0)], Stroke::new(1.5, colour));
            painter.line_segment([a - Vec2::new(5.0, -5.0), a + Vec2::new(5.0, -5.0)], Stroke::new(1.5, colour));
            if q.kind == ProbeKind::Line {
                painter.line_segment([a, fr.screen((q.bx as f64, q.by as f64))], Stroke::new(1.5, colour));
            }
            if self.app.design.names {
                painter.text(a + Vec2::new(8.0, -4.0), Align2::LEFT_BOTTOM, &q.name, FontId::proportional(10.5), colour);
            }
        }

        let ports = self.app.project.ports();
        let pointer = resp.hover_pos();
        let port_at = |p: Pos2| {
            ports
                .iter()
                .map(|q| (fr.screen((q.x, q.y)).distance(p), q))
                .filter(|(d, _)| *d <= REACH + 2.0)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, q)| q.name.clone())
        };
        for q in &ports {
            let at = fr.screen((q.x, q.y));
            let used = self.app.project.wires.iter().any(|x| x.from == q.name || x.to == q.name);
            let (dx, dy) = q.direction();
            painter.line_segment([at, at + Vec2::new(dx as f32, dy as f32) * 8.0], Stroke::new(1.5, PORT));
            if used {
                painter.circle_filled(at, 3.0, PORT);
            } else {
                painter.circle(at, 4.0, pal.document, Stroke::new(1.5, PORT));
            }
        }

        // handles on the one selected item: the vertices of a part, the far end of a line probe
        let handles = handles_of(&self.app.project, &self.app.design.picks, &fr);
        for h in &handles {
            let hover = pointer.is_some_and(|p| p.distance(h.at) <= REACH);
            if let Some(from) = h.from {
                painter.line_segment([from, h.at], Stroke::new(1.0, PORT));
            }
            let fill = if hover { Color32::from_rgb(0xff, 0xe0, 0x70) } else { Color32::WHITE };
            if h.round {
                painter.circle(h.at, 4.0, fill, Stroke::new(1.5, Color32::BLACK));
            } else {
                painter.rect(Rect::from_center_size(h.at, Vec2::splat(8.0)), 0.0, fill, Stroke::new(1.5, Color32::BLACK), StrokeKind::Outside);
            }
            if hover {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }

        // ---- gestures
        let press = ui.input(|i| i.pointer.press_origin());
        let mods = ui.input(|i| i.modifiers);
        let add = mods.command || mods.shift;
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = press {
                self.app.design.gesture = if let Some(h) = handles.iter().find(|h| h.at.distance(p) <= REACH) {
                    Gesture::Handle { what: h.what, saved: false }
                } else if let Some(from) = port_at(p) {
                    Gesture::Wire { from }
                } else if let Some(k) = pick_at(&self.app.project, &items, &fr, p) {
                    if !self.app.design.picks.contains(&k) {
                        self.app.design_select(Some(k), add);
                    }
                    Gesture::Move { from: fr.canvas(p), done: (0, 0), saved: false }
                } else {
                    Gesture::Marquee { from: fr.canvas(p) }
                };
            }
        }
        let now = resp.interact_pointer_pos().or(pointer);
        match (self.app.design.gesture.clone(), now) {
            (Gesture::Move { from, done, saved }, Some(p)) if resp.dragged_by(PointerButton::Primary) => {
                let at = fr.canvas(p);
                let step = if self.app.design.snap { 10.0 } else { 1.0 };
                let want = ((((at.0 - from.0) / step).round() * step) as i32, (((at.1 - from.1) / step).round() * step) as i32);
                if want != done {
                    if !saved {
                        self.app.snapshot();
                    }
                    self.app.design_shift(want.0 - done.0, want.1 - done.1);
                    self.app.design.gesture = Gesture::Move { from, done: want, saved: true };
                }
            }
            (Gesture::Handle { what, saved }, Some(p)) if resp.dragged_by(PointerButton::Primary) => {
                let at = fr.canvas(p);
                let step = if self.app.design.snap { 10.0 } else { 1.0 };
                let target = ((at.0 / step).round() * step, (at.1 / step).round() * step);
                if !saved {
                    self.app.snapshot();
                    self.app.design.gesture = Gesture::Handle { what, saved: true };
                }
                self.app.design_handle(what, target);
            }
            (Gesture::Wire { from }, Some(p)) => {
                if let Some(q) = ports.iter().find(|q| q.name == from) {
                    let end = port_at(p).filter(|t| *t != from).and_then(|t| ports.iter().find(|q| q.name == t)).map_or(p, |q| fr.screen((q.x, q.y)));
                    painter.line_segment([fr.screen((q.x, q.y)), end], Stroke::new(2.0, WIRE));
                }
            }
            (Gesture::Marquee { from }, Some(p)) => {
                let r = Rect::from_two_pos(fr.screen(from), p);
                painter.rect(r, 0.0, pal.accent.gamma_multiply(0.15), Stroke::new(1.0, pal.accent), StrokeKind::Inside);
            }
            _ => {}
        }
        if resp.drag_stopped() {
            let gesture = std::mem::take(&mut self.app.design.gesture);
            match (gesture, now) {
                (Gesture::Move { saved: true, .. }, _) => self.app.rebuild(),
                (Gesture::Handle { saved: true, .. }, _) => self.app.rebuild(),
                (Gesture::Wire { from }, Some(p)) => {
                    if let Some(to) = port_at(p).filter(|t| *t != from) {
                        self.connect_ports(&from, &to);
                    }
                }
                (Gesture::Marquee { from }, Some(p)) => {
                    let to = fr.canvas(p);
                    let (x0, y0, x1, y1) = (from.0.min(to.0), from.1.min(to.1), from.0.max(to.0), from.1.max(to.1));
                    let inside = |x: f64, y: f64| x >= x0 && x <= x1 && y >= y0 && y <= y1;
                    let mut found: Vec<Pick> = items.iter().filter(|d| d.bounds().is_some_and(|b| inside(b.0, b.1) && inside(b.2, b.3))).map(|d| d.pick).collect();
                    let pr = &self.app.project;
                    found.extend(pr.sources.iter().enumerate().filter(|(_, s)| inside(s.x as f64, s.y as f64)).map(|(i, _)| Pick::Source(i)));
                    found.extend(pr.probes.iter().enumerate().filter(|(_, q)| inside(q.ax as f64, q.ay as f64)).map(|(i, _)| Pick::Probe(i)));
                    if add {
                        found.extend(self.app.design.picks.iter().copied());
                    }
                    found.sort();
                    found.dedup();
                    self.app.design_select(None, false);
                    for k in found {
                        self.app.design_select(Some(k), true);
                    }
                }
                _ => {}
            }
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                self.app.design_select(pick_at(&self.app.project, &items, &fr, p), add);
            }
        }
        if resp.double_clicked() {
            if let Some(b) = self.app.selected_block() {
                self.app.edit_block(&b);
                return;
            }
        }
        if resp.secondary_clicked() {
            // a right click on a fibre node offers to add or remove nodes
            self.app.design.menu_node = resp.interact_pointer_pos().and_then(|p| {
                handles.iter().find(|h| h.at.distance(p) <= REACH).and_then(|h| match h.what {
                    HandleKind::Vertex(i, Role::Node, k) => Some((i, k)),
                    _ => None,
                })
            });
            if let Some(k) = resp.interact_pointer_pos().and_then(|p| pick_at(&self.app.project, &items, &fr, p)) {
                self.app.design_select(Some(k), false);
            }
        }
        resp.context_menu(|ui| {
            if self.app.design.picks.is_empty() {
                self.block_menu(ui);
                return;
            }
            let mut done = false;
            if let Some((i, k)) = self.app.design.menu_node {
                let nodes = self.app.project.parts.get(i).map_or(0, |p| p.nodes.len());
                if ui.add_enabled(k + 1 < nodes, egui::Button::new("Add a node after this one")).clicked() {
                    self.app.design_insert_node(i, k);
                    done = true;
                }
                if ui.add_enabled(nodes > 2, egui::Button::new("Remove this node")).clicked() {
                    self.app.design_remove_node(i, k);
                    done = true;
                }
                ui.separator();
            }
            if ui.button("Rotate (R)").clicked() {
                self.app.design_turn(false);
                done = true;
            }
            if ui.button("Flip (F)").clicked() {
                self.app.design_turn(true);
                done = true;
            }
            if ui.button("Duplicate").clicked() {
                self.app.design_duplicate();
                done = true;
            }
            if ui.add_enabled(self.app.can_make_block(), egui::Button::new("Make block")).clicked() {
                self.app.make_block();
                done = true;
            }
            if let Some(b) = self.app.selected_block() {
                if ui.button("Edit block").clicked() {
                    self.app.edit_block(&b);
                    done = true;
                }
                if ui.button("Export block…").clicked() {
                    self.app.export_block(&b);
                    done = true;
                }
                if ui.button("Save to the library").on_hover_text("Keep it in the application data folder, to place in any project").clicked() {
                    self.app.save_to_library(&b);
                    done = true;
                }
                if ui.button("Unpack").clicked() {
                    self.app.unpack_selected();
                    done = true;
                }
            }
            if ui.button("Delete").clicked() {
                self.app.design_delete();
                done = true;
            }
            if done {
                ui.close();
            }
        });

        // the cell under the pointer and what can be done here
        if let Some(p) = pointer {
            let c = fr.canvas(p);
            let mut text = format!("x {}  y {}", c.0.round(), c.1.round());
            if let Some(port) = port_at(p) {
                text = format!("{text}   port {port}: drag to another port to wire them");
            }
            painter.text(area.left_bottom() + Vec2::new(8.0, -6.0), Align2::LEFT_BOTTOM, text, FontId::monospace(11.0), pal.text);
        }
    }

    fn connect_ports(&mut self, from: &str, to: &str) {
        let before = self.app.project.save_string();
        match self.app.project.connect(from, to) {
            Ok(i) => {
                self.app.push_undo(before);
                self.app.design.picks = vec![Pick::Wire(i)];
                self.app.sel = crate::props::Sel::Wire(i);
                self.app.say(format!("Wired {from} to {to}"));
                self.app.form_version += 1;
                self.app.rebuild();
            }
            Err(e) => self.app.say(e),
        }
    }
}

/// What is under a point of the screen: sources and probes first, then the smallest outline.
fn pick_at(project: &Project, items: &[Drawn], fr: &Frame, p: Pos2) -> Option<Pick> {
    let at = fr.canvas(p);
    let reach = (REACH / fr.scale) as f64;
    let near = |x: i32, y: i32| fr.screen((x as f64, y as f64)).distance(p) <= REACH + 3.0;
    if let Some(i) = project.sources.iter().position(|s| near(s.x, s.y)) {
        return Some(Pick::Source(i));
    }
    if let Some(i) = project.probes.iter().position(|q| near(q.ax, q.ay) || (q.kind == ProbeKind::Line && near(q.bx, q.by))) {
        return Some(Pick::Probe(i));
    }
    let area = |d: &Drawn| d.bounds().map_or(f64::MAX, |b| (b.2 - b.0 + 1.0) * (b.3 - b.1 + 1.0));
    items.iter().filter(|d| d.hit(at, reach)).min_by(|a, b| area(a).total_cmp(&area(b))).map(|d| d.pick)
}

/// The grid of the simulation: every cell when they are big enough to tell apart, else every tenth or hundredth.
fn cell_lines(painter: &egui::Painter, fr: &Frame, area: Rect, w: i32, h: i32) {
    let step = if fr.scale >= 4.0 { 1 } else if fr.scale * 10.0 >= 4.0 { 10 } else { 100 };
    let (a, b) = (fr.canvas(area.min), fr.canvas(area.max));
    let shade = |v: i32| if v % (step * 10) == 0 { Color32::from_gray(70) } else { Color32::from_gray(38) };
    let range = |lo: f64, hi: f64, max: i32| {
        let first = (lo.max(0.0) as i32 / step) * step;
        (first..=(hi.ceil() as i32).min(max)).step_by(step as usize)
    };
    // cell (x, y) spans from x - 0.5 to x + 0.5: the lines run between cells
    for x in range(a.0, b.0, w) {
        let s = fr.screen((x as f64 - 0.5, -0.5));
        let e = fr.screen((x as f64 - 0.5, h as f64 - 0.5));
        painter.line_segment([s, e], Stroke::new(1.0, shade(x)));
    }
    for y in range(a.1, b.1, h) {
        let s = fr.screen((-0.5, y as f64 - 0.5));
        let e = fr.screen((w as f64 - 0.5, y as f64 - 0.5));
        painter.line_segment([s, e], Stroke::new(1.0, shade(y)));
    }
}

/// One handle on screen.
struct HandleAt {
    what: HandleKind,
    at: Pos2,
    /// A tangent handle is joined to its node by a line.
    from: Option<Pos2>,
    round: bool,
}

/// The handles of the single selected item of the project itself.
fn handles_of(project: &Project, picks: &[Pick], fr: &Frame) -> Vec<HandleAt> {
    let [one] = picks else { return Vec::new() };
    let mut out = Vec::new();
    match *one {
        Pick::Part(i) => {
            let Some(part) = project.parts.get(i) else { return out };
            for v in vertices::list(part) {
                let at = fr.screen(vertices::to_world(part, v.at));
                let tangent = matches!(v.role, Role::NodeIn | Role::NodeOut);
                let from = tangent.then(|| part.nodes.get(v.index)).flatten().map(|n| fr.screen(vertices::to_world(part, (n.x, n.y))));
                out.push(HandleAt { what: HandleKind::Vertex(i, v.role, v.index), at, from, round: tangent });
            }
        }
        Pick::Probe(i) => {
            if let Some(q) = project.probes.get(i).filter(|q| q.kind == ProbeKind::Line) {
                out.push(HandleAt { what: HandleKind::ProbeB(i), at: fr.screen((q.bx as f64, q.by as f64)), from: None, round: false });
            }
        }
        _ => {}
    }
    out
}
