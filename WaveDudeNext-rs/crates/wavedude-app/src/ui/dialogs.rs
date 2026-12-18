//! The memory warning, and the manual window.

use eframe::egui::{self, Align, Color32, FontId, RichText};

use super::Shell;
use crate::i18n::tr;
use crate::theme::Palette;

const MANUAL: &str = include_str!("../../assets/MANUAL.md");

fn gb(bytes: usize) -> String {
    format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
}

impl Shell {
    /// Starts a run, after asking when its frames do not fit the RAM cache and the warning is on.
    pub(super) fn request_run(&mut self) {
        if self.app.view.warn_ram && self.app.store_need() > self.app.view.ram_budget {
            self.app.view.ram_question = true;
        } else {
            self.app.start_run();
        }
    }

    pub(super) fn memory_warning(&mut self, ctx: &egui::Context) {
        if !self.app.view.ram_question {
            return;
        }
        let (need, budget) = (self.app.store_need(), self.app.view.ram_budget);
        let mut answer = None;
        let mut never = false;
        egui::Window::new(tr("Warn when a run does not fit in RAM")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("The run needs {} for its frames, and the RAM cache is {}.", gb(need), gb(budget)));
            ui.label("The frames beyond the cache are not kept: scrubbing back to them computes them again.");
            ui.add_space(6.0);
            ui.checkbox(&mut never, "Do not warn me again");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Run anyway").clicked() {
                    answer = Some(0);
                }
                if ui.button("Automatic preview quality").clicked() {
                    answer = Some(1);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(2);
                }
            });
        });
        let Some(a) = answer else { return };
        self.app.view.ram_question = false;
        if never {
            self.app.view.warn_ram = false;
        }
        match a {
            0 => self.app.start_run(),
            1 => {
                self.app.quality_auto = true;
                self.app.new_spec();
                self.app.start_run();
            }
            _ => self.app.say("Run cancelled: it does not fit in RAM"),
        }
    }

    pub(super) fn manual_window(&mut self, ctx: &egui::Context) {
        if !self.app.view.show_manual {
            return;
        }
        let p = Palette::get(ctx);
        let mut open = true;
        let mut jump: Option<usize> = None;
        let lines: Vec<&str> = MANUAL.lines().collect();
        egui::Window::new(tr("Manual"))
            .open(&mut open)
            .default_size([900.0, 640.0])
            .show(ctx, |ui| {
                egui::Panel::left("manual-contents")
                    .resizable(true)
                    .default_size(230.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (n, l) in lines.iter().enumerate() {
                                let level = l.chars().take_while(|c| *c == '#').count();
                                if (2..=3).contains(&level) && l.chars().nth(level) == Some(' ') {
                                    ui.horizontal(|ui| {
                                        ui.add_space((level - 2) as f32 * 14.0);
                                        if ui.link(l[level + 1..].trim()).clicked() {
                                            jump = Some(n);
                                        }
                                    });
                                }
                            }
                        });
                    });
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            ui.set_max_width(ui.available_width());
                            let mut in_code = false;
                            for (n, raw) in lines.iter().enumerate() {
                                let l = raw.trim_end();
                                if l.starts_with("```") {
                                    in_code = !in_code;
                                    continue;
                                }
                                let r = if in_code {
                                    ui.label(RichText::new(l).monospace())
                                } else if l.trim().is_empty() {
                                    ui.add_space(4.0);
                                    continue;
                                } else if l.starts_with('!') || l.starts_with("<") {
                                    continue; // figures are not drawn here
                                } else if let Some(h) = l.strip_prefix("#### ") {
                                    ui.label(RichText::new(strip(h)).strong())
                                } else if let Some(h) = l.strip_prefix("### ") {
                                    ui.label(
                                        RichText::new(strip(h))
                                            .font(FontId::proportional(15.0))
                                            .strong()
                                            .color(p.accent),
                                    )
                                } else if let Some(h) = l.strip_prefix("## ") {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(strip(h))
                                            .font(FontId::proportional(18.0))
                                            .strong()
                                            .color(p.accent),
                                    )
                                } else if let Some(h) = l.strip_prefix("# ") {
                                    ui.label(
                                        RichText::new(strip(h))
                                            .font(FontId::proportional(22.0))
                                            .strong(),
                                    )
                                } else if l.trim_start().starts_with("- ")
                                    || l.trim_start().starts_with("* ")
                                {
                                    let indent = l.len() - l.trim_start().len();
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add_space(8.0 + indent as f32 * 4.0);
                                        ui.label(format!(
                                            "•  {}",
                                            strip(l.trim_start()[2..].trim())
                                        ));
                                    })
                                    .response
                                } else {
                                    ui.add(egui::Label::new(strip(l)).wrap())
                                };
                                if jump == Some(n) {
                                    r.scroll_to_me(Some(Align::TOP));
                                }
                            }
                        });
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.app.view.show_manual = false;
        }
        let _ = Color32::WHITE;
    }
}

/// Markdown emphasis, code ticks and link syntax reduced to the plain words.
fn strip(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            '*' | '`' => {}
            '[' => {
                // [text](target) → text
                if let Some(close) = b[i..].iter().position(|&c| c == ']') {
                    if b.get(i + close + 1) == Some(&'(') {
                        if let Some(end) = b[i + close..].iter().position(|&c| c == ')') {
                            out.extend(&b[i + 1..i + close]);
                            i += close + end + 1;
                            continue;
                        }
                    }
                }
                out.push('[');
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

impl Shell {
    /// The transport keys and the clipboard events, which only apply while no text box has the keyboard.
    pub(super) fn extra_keys(&mut self, ctx: &egui::Context) {
        use egui::{Event, Key, Modifiers};
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (mut cut, mut copy, mut paste) = (false, false, false);
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    Event::Cut => cut = true,
                    Event::Copy => copy = true,
                    Event::Paste(_) => paste = true,
                    _ => {}
                }
            }
        });
        if cut {
            self.app.cut_selected();
        } else if copy {
            self.app.copy_selected();
        } else if paste {
            self.app.paste();
        }
        // the design view has keys of its own
        if self.app.design.on {
            return;
        }
        let n = self.app.frame_count();
        let pos = self.app.position;
        let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let cmd = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if cmd(Key::Equals) || cmd(Key::Plus) {
            self.app.zoom_by(1.5);
        }
        if cmd(Key::Minus) {
            self.app.zoom_by(1.0 / 1.5);
        }
        if cmd(Key::Num0) {
            self.app.zoom_fit();
        }
        if key(Key::Comma) && pos > 0 {
            self.app.playing = false;
            self.app.set_position(pos - 1);
        }
        if key(Key::Period) && pos + 1 < n {
            self.app.playing = false;
            self.app.set_position(pos + 1);
        }
        if key(Key::I) {
            self.app
                .edit(crate::props::Sel::Display, "ExportFrom", &pos.to_string());
        }
        if key(Key::O) {
            self.app
                .edit(crate::props::Sel::Display, "ExportTo", &pos.to_string());
        }
        if key(Key::X) {
            self.app.edit(crate::props::Sel::Display, "ExportFrom", "0");
            self.app.edit(crate::props::Sel::Display, "ExportTo", "0");
        }
        if key(Key::L) {
            self.app.looping = !self.app.looping;
        }
        if key(Key::F) {
            self.app.view.live = !self.app.view.live;
        }
        if key(Key::F1) {
            self.app.view.show_manual = !self.app.view.show_manual;
        }
    }
}
