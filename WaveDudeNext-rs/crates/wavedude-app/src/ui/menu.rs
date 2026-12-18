//! The menu bar: File, Edit, View, Simulation, Help, with the original's entries, icons and shortcuts.

use eframe::egui;
use wavedude_core::model::{Part, PartKind};
use wavedude_core::runs::PreviewQuality;

use super::widgets::{menu_item, sub_menu};
use super::Shell;
use crate::app::Pane;
use crate::icons as ic;
use crate::props::Sel;
use crate::theme::{self, Theme};

impl Shell {
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(crate::i18n::tr("File"), |ui| self.file_menu(ui));
            ui.menu_button(crate::i18n::tr("Edit"), |ui| self.edit_menu(ui));
            ui.menu_button(crate::i18n::tr("View"), |ui| self.view_menu(ui));
            ui.menu_button(crate::i18n::tr("Simulation"), |ui| self.simulation_menu(ui));
            ui.menu_button(crate::i18n::tr("Help"), |ui| self.help_menu(ui));
        });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if menu_item(ui, Some(&ic::NEW), "New Project", "⌘N", true, None).clicked() {
            self.app.new_project();
            ui.close();
        }
        if menu_item(ui, Some(&ic::OPEN), "Open Project...", "⌘O", true, None).clicked() {
            ui.close();
            self.open();
        }
        let recent = self.app.view.recent.clone();
        sub_menu(ui, Some(&ic::RECENT), "Recent Projects", |ui| {
            if recent.is_empty() {
                menu_item(ui, None, "(none)", "", false, None);
            }
            for p in recent {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if menu_item(ui, None, &name, "", true, None)
                    .on_hover_text(p.display().to_string())
                    .clicked()
                {
                    self.app.open_path(&p, false);
                    ui.close();
                }
            }
        });
        sub_menu(ui, Some(&ic::EXAMPLES), "Examples", |ui| {
            egui::ScrollArea::vertical()
                .max_height(480.0)
                .show(ui, |ui| {
                    for i in 0..self.app.examples.len() {
                        let (name, path) = self.app.examples[i].clone();
                        if menu_item(ui, None, &name, "", true, None).clicked() {
                            self.app.open_path(&path, true);
                            ui.close();
                        }
                    }
                });
        });
        ui.separator();
        if menu_item(ui, Some(&ic::SAVE), "Save", "⌘S", true, None).clicked() {
            ui.close();
            self.save();
        }
        if menu_item(ui, Some(&ic::SAVE_AS), "Save As...", "⇧⌘S", true, None).clicked() {
            ui.close();
            self.save_as();
        }
        ui.separator();
        sub_menu(ui, Some(&ic::EXPORT), "Export", |ui| {
            let items: [(&str, &str, (bool, bool, bool)); 5] = [
                ("Export field...", "⇧⌘E", (true, false, false)),
                ("Export intensity...", "⇧⌘I", (false, true, false)),
                ("Export both...", "⇧⌘B", (true, true, false)),
                ("Export field frame...", "⇧⌘F", (true, false, true)),
                ("Export intensity frame...", "⇧⌘G", (false, true, true)),
            ];
            for (text, key, (f, i, s)) in items {
                if menu_item(ui, Some(&ic::EXPORT), text, key, true, None).clicked() {
                    ui.close();
                    self.export(f, i, s);
                }
            }
            ui.separator();
            if menu_item(
                ui,
                Some(&ic::EXPORT),
                "Export probe data (CSV)",
                "",
                true,
                None,
            )
            .clicked()
            {
                ui.close();
                self.app.export_probe_csv();
            }
            if menu_item(
                ui,
                Some(&ic::MENU_STOP),
                "Cancel export",
                "",
                self.app.export_progress.lock().unwrap().is_some(),
                None,
            )
            .clicked()
            {
                self.app
                    .export_cancel
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                ui.close();
            }
        });
        let last = self.app.view.last_export;
        if menu_item(
            ui,
            Some(&ic::EXPORT_LAST),
            "Export last",
            "⌘E",
            last.is_some(),
            None,
        )
        .clicked()
        {
            ui.close();
            if let Some((f, i, s)) = last {
                self.export(f, i, s);
            }
        }
        ui.separator();
        if menu_item(
            ui,
            Some(&ic::CLOSE_PROJECT),
            "Close Project",
            "",
            true,
            None,
        )
        .clicked()
        {
            self.app.new_project();
            ui.close();
        }
        if menu_item(ui, Some(&ic::EXIT), "Exit", "", true, None).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn export(&mut self, field: bool, intensity: bool, still: bool) {
        self.app.view.last_export = Some((field, intensity, still));
        self.app.export_sequence(field, intensity, still);
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let (can_undo, can_redo) = (self.app.can_undo(), self.app.can_redo());
        if menu_item(ui, Some(&ic::UNDO), "Undo", "⌘Z", can_undo, None).clicked() {
            self.app.undo();
            ui.close();
        }
        if menu_item(ui, Some(&ic::REDO), "Redo", "⇧⌘Z", can_redo, None).clicked() {
            self.app.redo();
            ui.close();
        }
        ui.separator();
        let item = self.app.sel.is_item();
        if menu_item(ui, Some(&ic::CUT), "Cut", "⌘X", item, None).clicked() {
            self.app.cut_selected();
            ui.close();
        }
        if menu_item(ui, Some(&ic::COPY), "Copy", "⌘C", item, None).clicked() {
            self.app.copy_selected();
            ui.close();
        }
        if menu_item(
            ui,
            Some(&ic::PASTE),
            "Paste",
            "⌘V",
            self.app.view.clip.is_some(),
            None,
        )
        .clicked()
        {
            self.app.paste();
            ui.close();
        }
        if menu_item(
            ui,
            Some(&ic::DUPLICATE),
            "Duplicate",
            "⌘D",
            self.app.sel.is_item(),
            None,
        )
        .clicked()
        {
            self.app.duplicate_selected();
            ui.close();
        }
        if menu_item(ui, None, "Group", "⌘G", self.app.can_group(), None).clicked() {
            self.app.group_selected();
            ui.close();
        }
        if menu_item(ui, None, "Ungroup", "⇧⌘G", self.app.can_ungroup(), None).clicked() {
            self.app.ungroup_selected();
            ui.close();
        }
        if menu_item(
            ui,
            Some(&ic::DELETE),
            "Delete",
            "Del",
            self.app.sel.is_item(),
            None,
        )
        .clicked()
        {
            self.app.remove_selected();
            ui.close();
        }
        ui.separator();
        let absorber = matches!(self.app.sel, Sel::Part(i) if self.app.project.parts.get(i).is_some_and(|p| p.kind == PartKind::Absorber));
        if menu_item(ui, None, "Attach to waveguide end", "", absorber, None).clicked() {
            self.app.attach_selected_absorber();
            ui.close();
        }
        let part = matches!(self.app.sel, Sel::Part(_));
        if menu_item(ui, None, "Rotate 90° clockwise", "", part, None).clicked() {
            self.app.transform_part(Part::rotate_90);
            ui.close();
        }
        if menu_item(ui, None, "Flip horizontally", "", part, None).clicked() {
            self.app.transform_part(Part::flip_horizontal);
            ui.close();
        }
        if menu_item(ui, None, "Flip vertically", "", part, None).clicked() {
            self.app.transform_part(Part::flip_vertical);
            ui.close();
        }
        ui.separator();
        menu_item(ui, Some(&ic::SELECT_ALL), "Select all", "⌘A", false, None);
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        if menu_item(ui, None, "Design view", "D", true, Some(self.app.design.on)).clicked() {
            self.app.set_design(!self.app.design.on);
            ui.close();
        }
        sub_menu(ui, Some(&ic::PANES), "Panes", |ui| {
            let v = &mut self.app.view;
            for (text, flag) in [
                ("Project", &mut v.show_project),
                ("Properties", &mut v.show_properties),
                ("Messages", &mut self.app.show_log),
            ] {
                if menu_item(ui, None, text, "", true, Some(*flag)).clicked() {
                    *flag = !*flag;
                }
            }
        });
        sub_menu(ui, Some(&ic::ZOOM), "Pictures", |ui| {
            let solo = self.app.view.solo;
            for (text, shown) in [
                ("Both pictures", None),
                ("Field only", Some(0)),
                ("Intensity only", Some(1)),
            ] {
                if menu_item(ui, None, text, "", true, Some(solo == shown)).clicked() {
                    self.app.set_solo(shown);
                    ui.close();
                }
            }
            ui.separator();
            if menu_item(ui, None, "Zoom in", "⌘+", true, None).clicked() {
                self.app.zoom_by(1.5);
                ui.close();
            }
            if menu_item(ui, None, "Zoom out", "⌘-", self.app.zoomed(), None).clicked() {
                self.app.zoom_by(1.0 / 1.5);
                ui.close();
            }
            if menu_item(ui, None, "Fit the pictures", "⌘0", self.app.zoomed(), None).clicked() {
                self.app.zoom_fit();
                ui.close();
            }
        });
        sub_menu(ui, Some(&ic::THEME), "Theme", |ui| {
            for (text, t) in [("Dark", Theme::Dark), ("Light", Theme::Light)] {
                if menu_item(ui, None, text, "", true, Some(self.app.view.theme == t)).clicked() {
                    self.app.view.theme = t;
                    theme::apply(ui.ctx(), t);
                    ui.close();
                }
            }
        });
        sub_menu(ui, Some(&ic::ZOOM), "UI zoom", |ui| {
            let cur = ui.ctx().zoom_factor();
            for z in [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0] {
                if menu_item(
                    ui,
                    None,
                    &format!("{}%", (z * 100.0) as i32),
                    "",
                    true,
                    Some((cur - z).abs() < 0.01),
                )
                .clicked()
                {
                    ui.ctx().set_zoom_factor(z);
                    ui.close();
                }
            }
        });
        sub_menu(ui, Some(&ic::LANGUAGE), "Language", |ui| {
            for l in crate::i18n::Lang::ALL {
                if menu_item(
                    ui,
                    None,
                    l.name(),
                    "",
                    true,
                    Some(crate::i18n::current() == l),
                )
                .clicked()
                {
                    crate::i18n::set(l);
                    ui.close();
                }
            }
        });
        ui.separator();
        let q = self.app.quality;
        let auto = self.app.quality_auto;
        sub_menu(
            ui,
            Some(&ic::PREVIEW_RESOLUTION),
            "Preview resolution",
            |ui| {
                for (text, r) in [("Full", 1), ("Half", 2), ("Quarter", 4)] {
                    if menu_item(
                        ui,
                        None,
                        text,
                        "",
                        true,
                        Some(!auto && q.resolution_divisor == r),
                    )
                    .clicked()
                    {
                        self.set_quality(PreviewQuality {
                            resolution_divisor: r,
                            ..q
                        });
                        ui.close();
                    }
                }
            },
        );
        sub_menu(ui, Some(&ic::PREVIEW_FRAMES), "Preview frames", |ui| {
            for (text, f) in [
                ("Full", 1),
                ("Half (every second frame)", 2),
                ("Quarter (every fourth frame)", 4),
            ] {
                if menu_item(
                    ui,
                    None,
                    text,
                    "",
                    true,
                    Some(!auto && q.frame_divisor == f),
                )
                .clicked()
                {
                    self.set_quality(PreviewQuality {
                        frame_divisor: f,
                        ..q
                    });
                    ui.close();
                }
            }
        });
        sub_menu(ui, Some(&ic::PREVIEW_SAMPLES), "Preview samples", |ui| {
            // The pictures are always the 8-bit palette index here.
            menu_item(ui, None, "16-bit float", "", false, Some(false));
            menu_item(ui, None, "8-bit palette index", "", true, Some(true));
        });
        if menu_item(ui, None, "Automatic preview quality", "", true, Some(auto)).clicked() {
            self.app.quality_auto = !auto;
            self.app.new_spec();
        }
        ui.separator();
        let d = self.app.project.display.clone();
        for (label, key, on) in [
            (
                "Handles in the preview",
                "HandlesInPreview",
                d.handles_in_preview,
            ),
            (
                "Labels in the preview",
                "LabelsInPreview",
                d.labels_in_preview,
            ),
            ("Field picture", "FPreview", d.field.preview),
            ("Intensity picture", "IPreview", d.intensity.preview),
        ] {
            if menu_item(ui, None, label, "", true, Some(on)).clicked() {
                self.app
                    .edit(Sel::Display, key, if on { "false" } else { "true" });
            }
        }
    }

    fn set_quality(&mut self, q: PreviewQuality) {
        self.app.quality_auto = false;
        self.app.quality = q;
        self.app.scratch = None;
        self.app.new_spec();
    }

    fn simulation_menu(&mut self, ui: &mut egui::Ui) {
        let active = self
            .app
            .run
            .as_ref()
            .map(|r| r.is_active())
            .unwrap_or(false);
        let paused = self
            .app
            .run
            .as_ref()
            .map(|r| r.state() == wavedude_core::runs::RunState::Paused)
            .unwrap_or(false);
        if menu_item(ui, Some(&ic::MENU_RUN), "Run", "F5", true, None).clicked() {
            self.request_run();
            ui.close();
        }
        let (pause_text, pause_icon) = if paused {
            ("Resume", &ic::MENU_RUN)
        } else {
            ("Pause", &ic::MENU_PAUSE)
        };
        if menu_item(
            ui,
            Some(pause_icon),
            pause_text,
            "F6",
            active || paused,
            None,
        )
        .clicked()
        {
            self.app.toggle_pause();
            ui.close();
        }
        if menu_item(
            ui,
            Some(&ic::MENU_STOP),
            "Stop",
            "⇧F5",
            active || paused,
            None,
        )
        .clicked()
        {
            self.app.stop_run();
            ui.close();
        }
        let (play_text, play_icon) = if self.app.playing {
            ("Pause playback", &ic::PAUSE)
        } else {
            ("Play", &ic::PLAY)
        };
        if menu_item(ui, Some(play_icon), play_text, "F7", true, None).clicked() {
            self.toggle_playback();
            ui.close();
        }
        ui.separator();
        if menu_item(
            ui,
            None,
            "Use the GPU",
            "",
            self.app.has_gpu(),
            Some(self.app.use_gpu),
        )
        .clicked()
        {
            let v = !self.app.use_gpu;
            self.app.set_use_gpu(v);
        }
        if menu_item(
            ui,
            None,
            "Re-run automatically after edits",
            "",
            true,
            Some(self.app.auto_rerun),
        )
        .clicked()
        {
            self.app.auto_rerun = !self.app.auto_rerun;
        }
        if menu_item(
            ui,
            None,
            "Warn when a run does not fit in RAM",
            "",
            true,
            Some(self.app.view.warn_ram),
        )
        .clicked()
        {
            self.app.view.warn_ram = !self.app.view.warn_ram;
        }
        sub_menu(ui, Some(&ic::FRAME_MEMORY), "RAM cache size", |ui| {
            for gb in [1usize, 2, 4, 8, 16, 32] {
                let bytes = gb << 30;
                if menu_item(
                    ui,
                    None,
                    &format!("{gb} GB"),
                    "",
                    true,
                    Some(self.app.view.ram_budget == bytes),
                )
                .clicked()
                {
                    self.app.view.ram_budget = bytes;
                    self.app.new_spec();
                    ui.close();
                }
            }
        });
    }

    fn help_menu(&mut self, ui: &mut egui::Ui) {
        if menu_item(ui, Some(&ic::ABOUT), "About WaveDude Next", "", true, None).clicked() {
            self.app.view.show_about = true;
            ui.close();
        }
        if menu_item(ui, Some(&ic::MANUAL), "Manual", "F1", true, None).clicked() {
            self.app.view.show_manual = true;
            ui.close();
        }
    }

    pub(super) fn active_pane(&mut self, p: Pane) {
        self.app.view.active = p;
    }
}
