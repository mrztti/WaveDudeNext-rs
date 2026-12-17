//! The Project pane: its toolbar (Source, Probe, Part, move and remove buttons) and the tree of the project.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Ui, Vec2};
use wavedude_core::model::part::PartKind;
use wavedude_core::model::Detector;

use super::widgets::{icon_button, menu_item, pane_header, sub_menu, text_icon_button};
use super::Shell;
use crate::app::Pane;
use crate::icons::{self as ic, Icon};
use crate::props::Sel;
use crate::theme::Palette;

const ROW: f32 = 23.0;
const INDENT: f32 = 16.0;

impl Shell {
    /// The whole pane: header, toolbar, tree. Returns true when its close button was pressed.
    pub(super) fn project_pane(&mut self, ui: &mut Ui) -> bool {
        let active = self.app.view.active == Pane::Project;
        let closed = pane_header(ui, "Project", active);
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.active_pane(Pane::Project);
        }
        self.project_toolbar(ui);
        self.tree(ui);
        closed
    }

    fn project_toolbar(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        egui::Frame::new().fill(p.tool).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
            ui.horizontal(|ui| {
                if text_icon_button(
                    ui,
                    &ic::SOURCE,
                    true,
                    "Source",
                    "Add a source (appended at the end)",
                    false,
                )
                .clicked()
                {
                    self.app.add_source();
                }
                if text_icon_button(ui, &ic::LASER, true, "Laser", "Add a directional laser source", false).clicked() {
                    self.app.add_laser();
                }
                let probe = text_icon_button(ui, &ic::PROBE, true, "Probe", "Add a probe", true);
                egui::Popup::menu(&probe).show(|ui| self.probe_menu(ui));
                let part =
                    text_icon_button(ui, &ic::PART, true, "Part", "Add an optical part", true);
                egui::Popup::menu(&part).show(|ui| self.part_menu(ui));
                ui.add_space(6.0);
                let item = self.app.sel.is_item();
                if icon_button(ui, &ic::MOVE_UP, "Move the item up", item, false).clicked() {
                    self.app.move_selected(-1);
                }
                if icon_button(ui, &ic::MOVE_DOWN, "Move the item down", item, false).clicked() {
                    self.app.move_selected(1);
                }
                if icon_button(ui, &ic::REMOVE, "Remove the item (Del)", item, false).clicked() {
                    self.app.remove_selected();
                }
            });
        });
    }

    fn probe_menu(&mut self, ui: &mut Ui) {
        if menu_item(ui, Some(&ic::PROBE), "Standard probe", "", true, None).clicked() {
            self.app.add_probe(Detector::Standard);
            ui.close();
        }
        sub_menu(ui, Some(&ic::COUNTING_DETECTOR), "Probabilistic", |ui| {
            if menu_item(
                ui,
                Some(&ic::COUNTING_DETECTOR),
                "Counting detector",
                "",
                true,
                None,
            )
            .clicked()
            {
                self.app.add_probe(Detector::Counting);
                ui.close();
            }
            if menu_item(
                ui,
                Some(&ic::IMAGING_DETECTOR),
                "Imaging detector",
                "",
                true,
                None,
            )
            .clicked()
            {
                self.app.add_probe(Detector::Imaging);
                ui.close();
            }
        });
    }

    fn part_menu(&mut self, ui: &mut Ui) {
        use PartKind::*;
        let entry = |this: &mut Shell, ui: &mut Ui, k: PartKind| {
            if menu_item(ui, Some(&ic::for_part(k)), k.stem(), "", true, None).clicked() {
                this.app.add_part(k);
                ui.close();
            }
        };
        for k in [
            Lens,
            FresnelLens,
            GrinLens,
            Polygon,
            Rectangle,
            Ellipse,
            Triangle,
            Outline,
            Fiber,
            BraggReflector,
            ZonePlate,
            Diffuser,
            InterferenceFilter,
            Absorber,
            KerrRing,
        ] {
            entry(self, ui, k);
        }
        sub_menu(
            ui,
            Some(&ic::DIFFRACTION_GRATINGS),
            "Diffraction gratings",
            |ui| {
                for k in [SimpleGrating, FacettedGrating] {
                    entry(self, ui, k);
                }
            },
        );
        sub_menu(ui, Some(&ic::META_SURFACES), "Meta surfaces", |ui| {
            for k in [MetaLens, MetaPrism, MetaAxicon] {
                entry(self, ui, k);
            }
        });
        sub_menu(ui, Some(&ic::OPTICAL_LOGIC), "Optical logic", |ui| {
            for k in [XorGate, AndGate, OrGate] {
                entry(self, ui, k);
            }
        });
    }

    fn tree(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui.ctx());
        let focused = self.app.view.active == Pane::Project;
        egui::Frame::new().fill(p.tree).show(ui, |ui| {
            ui.set_min_size(Vec2::new(ui.available_width(), ui.available_height()));
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    let mut pick = None;
                    let mut toggles: Vec<(Sel, bool)> = Vec::new();
                    let mut folds: Vec<&'static str> = Vec::new();
                    let mut adds: Vec<&'static str> = Vec::new();
                    let sel = self.app.sel;
                    let hl = self.app.highlight_set();
                    let v = &self.app.view;
                    let pr = &self.app.project;

                    let mut row = |ui: &mut Ui,
                                   depth: usize,
                                   icon: Icon,
                                   label: &str,
                                   target: Option<Sel>,
                                   check: Option<bool>,
                                   dim: bool| {
                        let (rect, r) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), ROW),
                            Sense::click(),
                        );
                        let selected = target.is_some() && target == Some(sel);
                        let mate = !selected && target.and_then(Sel::item_ref).is_some_and(|r| hl.contains(&r));
                        if selected {
                            ui.painter().rect_filled(
                                rect,
                                0.0,
                                if focused {
                                    p.tree_selected
                                } else {
                                    p.tree_selected_inactive
                                },
                            );
                        } else if mate {
                            ui.painter().rect_filled(rect, 0.0, p.tree_selected_inactive);
                        } else if r.hovered() {
                            ui.painter().rect_filled(rect, 0.0, p.tree_hover);
                        }
                        let fg = if mate {
                            p.tree_selected_inactive_fg
                        } else if selected {
                            if focused {
                                egui::Color32::WHITE
                            } else {
                                p.tree_selected_inactive_fg
                            }
                        } else if dim {
                            p.gray
                        } else {
                            p.text
                        };
                        let mut x = rect.left() + 4.0 + depth as f32 * INDENT + INDENT;
                        if let Some(on) = check {
                            let b = Rect::from_min_size(
                                Pos2::new(x, rect.center().y - 6.5),
                                Vec2::splat(13.0),
                            );
                            let cr = ui.interact(
                                b,
                                ui.scope_id()
                                    .with(("check", label, depth, rect.min.y as i32)),
                                Sense::click(),
                            );
                            ui.painter().rect_filled(b, 0.0, p.check);
                            ui.painter().rect_stroke(
                                b,
                                0.0,
                                egui::Stroke::new(1.0, p.check_border),
                                egui::StrokeKind::Inside,
                            );
                            if on {
                                ic::CHECK.paint(ui, b, p.text);
                            }
                            if cr.clicked() {
                                if let Some(t) = target {
                                    toggles.push((t, !on));
                                }
                            }
                            x += 13.0 + 5.0;
                        }
                        let ir = Rect::from_min_size(
                            Pos2::new(x, rect.center().y - 8.0),
                            Vec2::splat(16.0),
                        );
                        icon.paint(ui, ir, fg);
                        ui.painter().text(
                            Pos2::new(ir.right() + 5.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.5),
                            fg,
                        );
                        let group = target.and_then(Sel::item_ref).map_or(0, |r| pr.group_of(r));
                        if group != 0 {
                            ui.painter().text(
                                Pos2::new(rect.right() - 10.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                format!("G{group}"),
                                FontId::proportional(10.5),
                                fg,
                            );
                        }
                        if r.clicked() {
                            pick = target;
                        }
                        r
                    };

                    let folder = |ui: &mut Ui,
                                  key: &'static str,
                                  icon: Icon,
                                  label: &str,
                                  adds: &mut Vec<&'static str>,
                                  folds: &mut Vec<&'static str>| {
                        let folded = v.folded.contains(key);
                        let (rect, r) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), ROW),
                            Sense::click(),
                        );
                        if r.hovered() {
                            ui.painter().rect_filled(rect, 0.0, p.tree_hover);
                        }
                        let chev = Rect::from_center_size(
                            Pos2::new(rect.left() + 4.0 + INDENT + 6.0, rect.center().y),
                            Vec2::splat(12.0),
                        );
                        (if folded {
                            &ic::CHEVRON_RIGHT
                        } else {
                            &ic::CHEVRON_DOWN
                        })
                        .paint(ui, chev, p.gray);
                        let ir = Rect::from_min_size(
                            Pos2::new(chev.right() + 4.0, rect.center().y - 8.0),
                            Vec2::splat(16.0),
                        );
                        icon.paint(ui, ir, p.text);
                        ui.painter().text(
                            Pos2::new(ir.right() + 5.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.5),
                            p.text,
                        );
                        let plus = Rect::from_center_size(
                            Pos2::new(rect.right() - 14.0, rect.center().y),
                            Vec2::splat(20.0),
                        );
                        let pr =
                            ui.interact(plus, ui.scope_id().with(("plus", key)), Sense::click());
                        if pr.hovered() {
                            ui.painter().rect_filled(plus, 0.0, p.button_hover);
                        }
                        ic::PLUS.paint(ui, plus, p.text);
                        let pr = pr.on_hover_text("Add");
                        if pr.clicked() {
                            adds.push(key);
                        } else if r.clicked() {
                            folds.push(key);
                        }
                    };

                    row(
                        ui,
                        0,
                        ic::PROJECT.clone(),
                        &crate::i18n::tr("Project"),
                        Some(Sel::Project),
                        None,
                        false,
                    );
                    row(
                        ui,
                        1,
                        ic::SCENE.clone(),
                        &crate::i18n::tr("Scene"),
                        Some(Sel::Scene),
                        None,
                        false,
                    );
                    row(
                        ui,
                        1,
                        ic::SIMULATION.clone(),
                        &crate::i18n::tr("Simulation"),
                        Some(Sel::Simulation),
                        None,
                        false,
                    );
                    row(
                        ui,
                        1,
                        ic::DISPLAY.clone(),
                        &crate::i18n::tr("Display"),
                        Some(Sel::Display),
                        None,
                        false,
                    );

                    folder(
                        ui,
                        "Sources",
                        ic::SOURCE.clone(),
                        &crate::i18n::tr("Sources"),
                        &mut adds,
                        &mut folds,
                    );
                    if !v.folded.contains("Sources") {
                        for (i, s) in pr.sources.iter().enumerate() {
                            row(
                                ui,
                                2,
                                if s.laser.is_some() { ic::LASER.clone() } else { ic::SOURCE.clone() },
                                &s.name,
                                Some(Sel::Source(i)),
                                Some(s.enabled),
                                !s.enabled,
                            );
                        }
                    }
                    folder(
                        ui,
                        "Parts",
                        ic::PART.clone(),
                        &crate::i18n::tr("Parts"),
                        &mut adds,
                        &mut folds,
                    );
                    if !v.folded.contains("Parts") {
                        for (i, s) in pr.parts.iter().enumerate() {
                            row(
                                ui,
                                2,
                                ic::for_part(s.kind),
                                &s.name,
                                Some(Sel::Part(i)),
                                Some(s.enabled),
                                !s.enabled,
                            );
                        }
                    }
                    folder(
                        ui,
                        "Probes",
                        ic::PROBE.clone(),
                        &crate::i18n::tr("Probes"),
                        &mut adds,
                        &mut folds,
                    );
                    if !v.folded.contains("Probes") {
                        for (i, s) in pr.probes.iter().enumerate() {
                            let icon = match s.detector {
                                Detector::Standard => ic::PROBE.clone(),
                                Detector::Counting => ic::COUNTING_DETECTOR.clone(),
                                Detector::Imaging => ic::IMAGING_DETECTOR.clone(),
                            };
                            row(
                                ui,
                                2,
                                icon,
                                &s.name,
                                Some(Sel::Probe(i)),
                                Some(s.active),
                                !s.active,
                            );
                        }
                    }
                    folder(
                        ui,
                        "Schemes",
                        ic::COLOR_SCHEMES.clone(),
                        &crate::i18n::tr("Colour schemes"),
                        &mut adds,
                        &mut folds,
                    );
                    if !v.folded.contains("Schemes") {
                        for (i, s) in pr.color_schemes.iter().enumerate() {
                            row(
                                ui,
                                2,
                                ic::COLOR_SCHEMES.clone(),
                                &s.name,
                                Some(Sel::Scheme(i)),
                                None,
                                false,
                            );
                        }
                    }

                    if let Some(s) = pick {
                        let m = ui.input(|i| i.modifiers);
                        if (m.command || m.shift) && s.is_item() {
                            self.app.toggle_selected(s);
                        } else {
                            self.app.sel = s;
                        }
                        self.app.view.active = Pane::Project;
                    }
                    for (t, on) in toggles {
                        let key = if matches!(t, Sel::Probe(_)) {
                            "Active"
                        } else {
                            "Enabled"
                        };
                        self.app.edit(t, key, if on { "true" } else { "false" });
                    }
                    for k in folds {
                        if !self.app.view.folded.remove(k) {
                            self.app.view.folded.insert(k);
                        }
                    }
                    for k in adds {
                        match k {
                            "Sources" => self.app.add_source(),
                            "Probes" => self.app.add_probe(Detector::Standard),
                            "Schemes" => self.app.add_scheme(),
                            _ => self.app.add_part(PartKind::Rectangle),
                        }
                    }
                });
        });
    }
}
