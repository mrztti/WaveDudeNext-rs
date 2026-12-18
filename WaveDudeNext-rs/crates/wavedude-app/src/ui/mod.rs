//! The window: menu bar, the Project and Properties panes, the preview with its timeline and transport bar, the
//! status bar. The pieces live in the child modules; this file holds the layout, the keyboard and the form.

mod design;
mod dialogs;
mod menu;
mod preview;
mod tree;
mod widgets;

use eframe::egui::{
    self, Color32, Key, KeyboardShortcut, Modifiers, Pos2, Rect, RichText, Stroke, Vec2,
};
use wavedude_core::model::part::fmt_num;
use wavedude_core::model::*;
use wavedude_core::probes::ProbeTrace;

use crate::app::{Pane, WaveApp};
use crate::props::{self, Kind};
use crate::theme::Palette;

const GRAPH_BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
const GRAPH_LINE: Color32 = Color32::from_rgb(0x4e, 0xc9, 0xb0);

/// The window around the application state.
pub struct Shell {
    pub app: WaveApp,
    pub pace: Pace,
}

/// Frame pacing, logged once a second while something runs (`WAVEDUDE_PACE=1`): frames drawn, the longest gap
/// between two of them and the CPU time the interface code took, which separates a starved GPU queue from slow code.
pub struct Pace {
    window: std::time::Instant,
    last: std::time::Instant,
    frames: u32,
    worst_gap: f64,
    ui_time: f64,
}

impl Pace {
    pub fn new() -> Pace {
        let now = std::time::Instant::now();
        Pace {
            window: now,
            last: now,
            frames: 0,
            worst_gap: 0.0,
            ui_time: 0.0,
        }
    }

    fn frame(&mut self, started: std::time::Instant, busy: bool) {
        let now = std::time::Instant::now();
        self.frames += 1;
        let gap = started.duration_since(self.last).as_secs_f64();
        let took = now.duration_since(started).as_secs_f64();
        if took > 0.05 && std::env::var_os("WAVEDUDE_PACE").is_some() {
            eprintln!(
                "ui: a frame took {:.0} ms inside the interface code",
                took * 1e3
            );
        }
        if gap > 0.2 && std::env::var_os("WAVEDUDE_PACE").is_some() {
            eprintln!(
                "ui: stall of {:.0} ms before this frame (busy: {busy})",
                gap * 1e3
            );
        }
        self.worst_gap = self.worst_gap.max(gap);
        self.ui_time += now.duration_since(started).as_secs_f64();
        self.last = started;
        let span = now.duration_since(self.window).as_secs_f64();
        if span >= 1.0 {
            if busy && std::env::var_os("WAVEDUDE_PACE").is_some() {
                eprintln!(
                    "ui: {:.0} frames/s, worst gap {:.0} ms, interface code {:.2} ms a frame",
                    self.frames as f64 / span,
                    self.worst_gap * 1e3,
                    self.ui_time * 1e3 / self.frames as f64
                );
            }
            *self = Pace {
                window: now,
                last: self.last,
                frames: 0,
                worst_gap: 0.0,
                ui_time: 0.0,
            };
        }
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let started = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        self.app.tick();
        self.app.save_stored();
        self.shortcuts(&ctx);
        self.extra_keys(&ctx);
        self.drop_files(&ctx);

        let p = Palette::get(&ctx);
        let flat = |fill| egui::Frame::new().fill(fill);
        egui::Panel::top("menu")
            .frame(flat(p.window).inner_margin(egui::Margin::symmetric(2, 1)))
            .show(ui, |ui| self.menu_bar(ui));
        egui::Panel::bottom("status")
            .frame(flat(p.status).inner_margin(egui::Margin::symmetric(8, 3)))
            .show(ui, |ui| self.status_bar(ui));
        let (show_project, show_props) =
            (self.app.view.show_project, self.app.view.show_properties);
        if show_project || show_props {
            egui::Panel::left("side")
                .frame(flat(p.window))
                .resizable(true)
                .default_size(330.0)
                .min_size(220.0)
                .show(ui, |ui| {
                    if show_props {
                        egui::Panel::bottom("properties")
                            .frame(flat(p.window))
                            .resizable(true)
                            .default_size(430.0)
                            .min_size(120.0)
                            .show(ui, |ui| {
                                if self.properties_pane(ui) {
                                    self.app.view.show_properties = false;
                                }
                            });
                    }
                    if show_project {
                        egui::CentralPanel::default()
                            .frame(flat(p.window))
                            .show(ui, |ui| {
                                if self.project_pane(ui) {
                                    self.app.view.show_project = false;
                                }
                            });
                    }
                });
        }
        if self.app.design.on {
            egui::CentralPanel::default()
                .frame(flat(p.document))
                .show(ui, |ui| self.design_view(ui));
        } else {
            egui::Panel::bottom("transport")
                .frame(flat(p.tool))
                .show(ui, |ui| self.transport(ui));
            egui::Panel::bottom("timeline")
                .frame(flat(p.tool))
                .show(ui, |ui| self.timeline(ui));
            egui::CentralPanel::default()
                .frame(flat(p.document))
                .show(ui, |ui| self.preview(ui));
        }
        self.about_window(&ctx);
        self.memory_warning(&ctx);
        self.manual_window(&ctx);
        self.log_window(&ctx);
        let busy = self.app.is_busy();
        self.pace.frame(started, busy);
    }
}

impl Shell {
    // ------------------------------------------------------------ input
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let editing = ctx.egui_wants_keyboard_input();
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let cmd_shift = |k| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, k);
        let (ungroup, group) = ctx.input_mut(|i| (i.consume_shortcut(&cmd_shift(Key::G)), i.consume_shortcut(&cmd(Key::G))));
        let design = !editing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::D));
        if design {
            self.app.set_design(!self.app.design.on);
        }
        if ungroup && !editing {
            self.app.ungroup_selected();
        } else if group && !editing {
            self.app.group_selected();
        }
        let (redo, undo, save, open, new, dup, run, space, del) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&cmd_shift(Key::Z)),
                i.consume_shortcut(&cmd(Key::Z)),
                i.consume_shortcut(&cmd(Key::S)),
                i.consume_shortcut(&cmd(Key::O)),
                i.consume_shortcut(&cmd(Key::N)),
                i.consume_shortcut(&cmd(Key::D)),
                i.consume_key(Modifiers::NONE, Key::F5),
                !editing && i.consume_key(Modifiers::NONE, Key::Space),
                !editing
                    && (i.consume_key(Modifiers::NONE, Key::Delete)
                        || i.consume_key(Modifiers::NONE, Key::Backspace)),
            )
        });
        if redo {
            self.app.redo();
        } else if undo && !editing {
            self.app.undo();
        }
        if save {
            self.save();
        }
        if open {
            self.open();
        }
        if new {
            self.app.new_project();
        }
        let designing = self.app.design.on;
        if dup {
            if designing {
                self.app.design_duplicate();
            } else {
                self.app.duplicate_selected();
            }
        }
        if run {
            self.app.set_design(false);
            self.request_run();
        }
        if space && !designing {
            self.toggle_playback();
        }
        if del {
            if designing && !self.app.design.picks.is_empty() {
                self.app.design_delete();
            } else {
                self.app.remove_selected();
            }
        }
    }

    fn drop_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = dropped {
            self.app.open_path(&p, false);
        }
    }

    fn toggle_playback(&mut self) {
        self.app.playing = !self.app.playing;
        if self.app.playing {
            let a = &self.app;
            if a.run
                .as_ref()
                .map(|r| !r.is_active() && a.run_stale)
                .unwrap_or(true)
            {
                self.request_run();
                if self.app.view.ram_question {
                    self.app.playing = false;
                }
            }
            let a = &mut self.app;
            if a.position + 1 >= a.frame_count() {
                a.position = 0;
            }
        }
    }

    fn open(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("WaveDude projects", &["wdproj"])
            .pick_file()
        {
            self.app.open_path(&p, false);
        }
    }

    fn save(&mut self) {
        match self.app.path.clone() {
            Some(p) => self.app.save_to(p),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("WaveDude projects", &["wdproj"])
            .set_file_name("Project.wdproj")
            .save_file()
        {
            self.app.save_to(p);
        }
    }

    /// The Properties pane: its header, then the form of the selected item. True when its close button was pressed.
    fn properties_pane(&mut self, ui: &mut egui::Ui) -> bool {
        let closed =
            widgets::pane_header(ui, "Properties", self.app.view.active == Pane::Properties);
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.app.view.active = Pane::Properties;
        }
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| self.form(ui));
        closed
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let info = self
            .app
            .spec
            .as_ref()
            .map(|s| {
                format!(
                    "{}×{} · {} steps · {} frames · {} · {}",
                    s.width,
                    s.height,
                    s.steps,
                    s.frame_count(),
                    if s.options.fourth_order {
                        "4th-order"
                    } else {
                        "9-point"
                    },
                    self.app.engine_name()
                )
            })
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.app.status).color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(info).color(Color32::WHITE));
                if self.app.dirty {
                    ui.label(RichText::new("●").color(Color32::WHITE));
                }
            });
        });
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        let mut open = self.app.view.show_about;
        egui::Window::new("About WaveDude Next").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.heading("WaveDude Next");
            ui.label("A 2D wave-equation simulator.");
            ui.label("Rust port of the program by Alexander Graef, the successor of Wave Dude 2D by Jeroen Vleggaar (Huygens Optics).");
            ui.label("Licensed under the GNU General Public License, version 3 or later.");
            ui.add_space(4.0);
            ui.label(RichText::new(format!("Engine: {}", self.app.engine_name())).weak());
        });
        self.app.view.show_about = open;
    }

    // ------------------------------------------------------------ form
    fn form(&mut self, ui: &mut egui::Ui) {
        let sel = self.app.sel;
        ui.label(RichText::new(props::title(&self.app.project, sel)).strong());
        ui.add_space(2.0);
        let fields = props::fields(&self.app.project, sel);
        let mut edits: Vec<(String, String)> = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut section = "";
                let mut grid_open = false;
                for (n, f) in fields.iter().enumerate() {
                    if f.section != section {
                        section = f.section;
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(crate::i18n::tr(section).to_uppercase())
                                .small()
                                .weak(),
                        );
                        grid_open = false;
                    }
                    let _ = grid_open;
                    let current = props::get(&self.app.project, sel, &f.key);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [130.0, 20.0],
                            egui::Label::new(crate::i18n::tr(&f.label)).truncate(),
                        );
                        let id = ui.scope_id().with((sel.id(), &f.key, n));
                        match &f.kind {
                            Kind::Text => {
                                if let Some(v) = text_field(ui, id, &current) {
                                    edits.push((f.key.clone(), v));
                                }
                            }
                            Kind::Number => {
                                if let Some(v) = number_field(ui, id, &current) {
                                    edits.push((f.key.clone(), v));
                                }
                            }
                            Kind::Bool => {
                                let mut b = current == "true";
                                if ui.checkbox(&mut b, "").changed() {
                                    edits.push((
                                        f.key.clone(),
                                        if b { "true" } else { "false" }.into(),
                                    ));
                                }
                            }
                            Kind::Choice(options) => {
                                let mut chosen = None;
                                egui::ComboBox::from_id_salt(id)
                                    .selected_text(&current)
                                    .width(150.0)
                                    .show_ui(ui, |ui| {
                                        for o in options {
                                            if ui.selectable_label(*o == current, o).clicked() {
                                                chosen = Some(o.clone());
                                            }
                                        }
                                    });
                                if let Some(c) = chosen {
                                    edits.push((f.key.clone(), c));
                                }
                            }
                            Kind::Action => {
                                if ui.button("Apply").clicked() {
                                    edits.push((f.key.clone(), String::new()));
                                }
                            }
                            Kind::Info => {
                                ui.label(RichText::new(current).weak());
                            }
                        }
                    });
                }
            });
        for (k, v) in edits {
            self.app.edit(sel, &k, &v);
        }
    }

    fn log_window(&mut self, ctx: &egui::Context) {
        let mut open = self.app.show_log;
        egui::Window::new("Messages")
            .open(&mut open)
            .default_size([520.0, 260.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for l in &self.app.log {
                            ui.label(RichText::new(l).small());
                        }
                    });
            });
        self.app.show_log = open;
    }
}

// ---------------------------------------------------------------- form widgets

/// A text field that commits when it loses focus; returns the new text then.
fn text_field(ui: &mut egui::Ui, id: egui::Id, current: &str) -> Option<String> {
    let edit_id = id.with("edit");
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let mut buf: String = if focused {
        ui.data_mut(|d| d.get_temp(id))
            .unwrap_or_else(|| current.to_string())
    } else {
        current.to_string()
    };
    let r = ui.add(
        egui::TextEdit::singleline(&mut buf)
            .id(edit_id)
            .desired_width(f32::INFINITY),
    );
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, buf.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if buf != current {
            return Some(buf);
        }
    }
    None
}

/// A number the user can drag or type; returns its text on a change.
fn number_field(ui: &mut egui::Ui, id: egui::Id, current: &str) -> Option<String> {
    let Ok(mut v) = current.trim().replace(',', ".").parse::<f64>() else {
        return text_field(ui, id, current);
    };
    let whole = !current.contains('.');
    let speed = (v.abs() * 0.005).max(if whole { 0.25 } else { 0.01 });
    let r = ui.add(egui::DragValue::new(&mut v).speed(speed).max_decimals(6));
    r.changed().then(|| fmt_num(v))
}

// ---------------------------------------------------------------- graph drawing

/// What a probe's graph box draws: points on a fixed horizontal axis (steps for a series, pixels along the line for a
/// profile), so the curve keeps its place while new samples arrive instead of being squeezed into the box.
struct Graph {
    pts: Vec<(f32, f32)>,
    x0: f32,
    x1: f32,
}

fn graph_values(
    p: &Probe,
    t: Option<&ProbeTrace>,
    position: usize,
    every: usize,
    total_steps: usize,
) -> (Graph, String) {
    let empty = || Graph {
        pts: vec![],
        x0: 0.0,
        x1: 1.0,
    };
    let Some(t) = t else {
        return (empty(), "no data".into());
    };
    if t.shows_profile {
        let k = position.min(t.profiles.len().saturating_sub(1));
        let v = t.profiles.get(k).cloned().unwrap_or_default();
        let n = v.len();
        return (
            Graph {
                pts: v
                    .into_iter()
                    .enumerate()
                    .map(|(i, y)| (i as f32, y))
                    .collect(),
                x0: 0.0,
                x1: (n.max(2) - 1) as f32,
            },
            "profile".into(),
        );
    }
    if t.series.is_empty() {
        return (empty(), "no data".into());
    }
    // series[i] is the state after step i + 1, and frame `position` shows the state after step position * every + 1
    let end = (position * every).min(t.series.len() - 1);
    let window = p.window.max(2) as usize;
    let (x0, x1, start) = if p.scale_mode == ScaleMode::Running && p.window > 0 {
        let x0 = (end + 1).saturating_sub(window);
        (x0, x0 + window - 1, x0)
    } else {
        (0, total_steps.max(end + 1).max(2) - 1, 0)
    };
    let slice = &t.series[start..=end];
    // at most about 800 points: the minimum and maximum of buckets fixed to absolute step numbers, so the picture of
    // old samples does not shimmer as the end moves
    let stride = (slice.len() / 400).max(1);
    let mut pts = Vec::with_capacity(slice.len().min(1000));
    if stride == 1 {
        pts.extend(
            slice
                .iter()
                .enumerate()
                .map(|(i, &v)| ((start + i) as f32, v)),
        );
    } else {
        let mut i = 0;
        while i < slice.len() {
            let bucket_end = ((start + i) / stride + 1) * stride - start;
            let chunk = &slice[i..bucket_end.min(slice.len())];
            let (mut lo, mut hi) = (0, 0);
            for (k, &v) in chunk.iter().enumerate() {
                if v < chunk[lo] {
                    lo = k;
                }
                if v > chunk[hi] {
                    hi = k;
                }
            }
            let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            pts.push(((start + i + a) as f32, chunk[a]));
            if b != a {
                pts.push(((start + i + b) as f32, chunk[b]));
            }
            i += chunk.len();
        }
    }
    (
        Graph {
            pts,
            x0: x0 as f32,
            x1: x1 as f32,
        },
        format!("step {}", end + 1),
    )
}

fn draw_graph(ui: &egui::Ui, rect: Rect, p: &Probe, g: &Graph) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, GRAPH_BG);
    if g.pts.len() < 2 {
        return;
    }
    let (lo, hi) = if p.auto_scale_y || p.y_max <= p.y_min {
        let m = g.pts.iter().fold(0.0f32, |a, v| a.max(v.1.abs()));
        let m = if m <= 0.0 { 1.0 } else { m };
        if p.measurement == Measurement::Amplitude && p.layer == ProbeLayer::Field {
            (-m, m)
        } else {
            (0.0, m)
        }
    } else {
        (p.y_min as f32, p.y_max as f32)
    };
    let log = p.y_scale == ValueScale::Logarithmic;
    let span = (g.x1 - g.x0).max(1.0);
    let pts: Vec<Pos2> = g
        .pts
        .iter()
        .map(|&(x, v)| {
            let t = if log {
                ((v.max(1e-12) / hi.max(1e-12)).log10() / 6.0 + 1.0).clamp(0.0, 1.0)
            } else if hi > lo {
                ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            Pos2::new(
                rect.left() + rect.width() * (x - g.x0) / span,
                rect.bottom() - rect.height() * t,
            )
        })
        .collect();
    if lo < 0.0 && hi > 0.0 {
        let y = rect.bottom() - rect.height() * (-lo / (hi - lo));
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, Color32::from_gray(0x40)),
        );
    }
    painter.add(egui::Shape::line(pts, Stroke::new(1.2, GRAPH_LINE)));
    painter.text(
        rect.left_top() + Vec2::new(3.0, 2.0),
        egui::Align2::LEFT_TOP,
        format!("{:.3e}", hi),
        egui::FontId::monospace(9.0),
        Color32::GRAY,
    );
    painter.text(
        rect.left_bottom() + Vec2::new(3.0, -2.0),
        egui::Align2::LEFT_BOTTOM,
        format!("{:.3e}", lo),
        egui::FontId::monospace(9.0),
        Color32::GRAY,
    );
}
