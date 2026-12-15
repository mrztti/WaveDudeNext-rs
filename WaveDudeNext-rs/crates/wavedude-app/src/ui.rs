//! The view: menu bar, project tree, pictures with handles, timeline, graphs, form, status bar.

use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::Slider;
use gpui_kit::*;

use wavedude_core::model::*;
use wavedude_core::probes::ProbeTrace;

use crate::app::{DragWhat, FieldInput, WaveApp};
use crate::props::{self, Kind, Sel};

// ------------------------------------------------------------------ palette
const BG: u32 = 0x1e1e1e;
const PANE: u32 = 0x252526;
const BAR: u32 = 0x2d2d30;
const BORDER: u32 = 0x3f3f46;
const TEXT: u32 = 0xdcdcdc;
const DIM: u32 = 0x9a9aa0;
const ACCENT: u32 = 0x007acc;
const SEL: u32 = 0x094771;
const HANDLE: u32 = 0xd0d0d0;
const HANDLE_SEL: u32 = 0xffd400;

const MENU_H: f32 = 28.0;
const TIMELINE_H: f32 = 46.0;
const STATUS_H: f32 = 24.0;
const LEFT_W: f32 = 270.0;
const RIGHT_W: f32 = 340.0;
const GRAPH_H: f32 = 190.0;

#[derive(Clone, Debug)]
pub enum Act {
    New,
    Open,
    Save,
    Quit,
    Example(usize),
    Undo,
    Redo,
    Duplicate,
    Remove,
    ToggleEnabled,
    Up,
    Down,
    Run,
    Stop,
    Pause,
    PlayPause,
    AutoRerun,
    Quality(usize, usize),
    ExportField,
    ExportIntensity,
    ExportBoth,
    ExportStill,
    ExportCsv,
    CancelExport,
    ToggleLog,
    AddSource,
    AddPart(PartKind),
    AddProbe(Detector),
    AddScheme,
    Handles,
    Labels,
    FieldPic,
    IntensityPic,
}

fn menus(app: &WaveApp) -> Vec<(&'static str, Vec<(String, Act)>)> {
    let q = app.quality;
    let tick = |b: bool| if b { "✓ " } else { "   " };
    let mut file = vec![("New project".to_string(), Act::New), ("Open…".into(), Act::Open), ("Save".into(), Act::Save)];
    for (i, (n, _)) in app.examples.iter().enumerate() {
        file.push((format!("Example: {}", n), Act::Example(i)));
    }
    file.push(("Quit".into(), Act::Quit));
    let edit = vec![
        ("Undo".to_string(), Act::Undo),
        ("Redo".into(), Act::Redo),
        ("Duplicate".into(), Act::Duplicate),
        ("Delete".into(), Act::Remove),
        ("Enable / disable".into(), Act::ToggleEnabled),
        ("Move up".into(), Act::Up),
        ("Move down".into(), Act::Down),
    ];
    let add: Vec<(String, Act)> = std::iter::once(("Source".to_string(), Act::AddSource))
        .chain(std::iter::once(("Probe: standard".to_string(), Act::AddProbe(Detector::Standard))))
        .chain(std::iter::once(("Probe: counting detector".to_string(), Act::AddProbe(Detector::Counting))))
        .chain(std::iter::once(("Probe: imaging detector".to_string(), Act::AddProbe(Detector::Imaging))))
        .chain(std::iter::once(("Colour scheme".to_string(), Act::AddScheme)))
        .chain(wavedude_core::model::part::ALL_KINDS.iter().map(|k| (format!("Part: {}", k.stem()), Act::AddPart(*k))))
        .collect();
    let sim = vec![
        ("Run (F5)".to_string(), Act::Run),
        ("Pause / resume".into(), Act::Pause),
        ("Stop".into(), Act::Stop),
        ("Play / pause playback (Space)".into(), Act::PlayPause),
        (format!("{}Re-run automatically after edits", tick(app.auto_rerun)), Act::AutoRerun),
        ("Export field frames (PNG)".into(), Act::ExportField),
        ("Export intensity frames (PNG)".into(), Act::ExportIntensity),
        ("Export both (PNG)".into(), Act::ExportBoth),
        ("Export current frame (PNG)".into(), Act::ExportStill),
        ("Export probe data (CSV)".into(), Act::ExportCsv),
        ("Cancel export".into(), Act::CancelExport),
    ];
    let mut view = vec![
        (format!("{}Field picture", tick(app.project.display.field.preview)), Act::FieldPic),
        (format!("{}Intensity picture", tick(app.project.display.intensity.preview)), Act::IntensityPic),
        (format!("{}Handles in the preview", tick(app.project.display.handles_in_preview)), Act::Handles),
        (format!("{}Labels in the preview", tick(app.project.display.labels_in_preview)), Act::Labels),
        (format!("{}Message log", tick(app.show_log)), Act::ToggleLog),
    ];
    for (r, f) in [(1, 1), (2, 1), (4, 1), (1, 2), (2, 2), (4, 4)] {
        let on = q.resolution_divisor == r && q.frame_divisor == f;
        view.push((format!("{}Preview: 1/{} resolution, every {} frame", tick(on), r, f), Act::Quality(r, f)));
    }
    vec![("File", file), ("Edit", edit), ("Add", add), ("Simulation", sim), ("View", view)]
}

fn pxf(v: f32) -> Pixels {
    px(v)
}

impl WaveApp {
    pub fn run_act(&mut self, a: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.open_menu = None;
        match a {
            Act::New => self.new_project(cx),
            Act::Open => {
                let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(paths))) = rx.await {
                        if let Some(p) = paths.first() {
                            let p = p.clone();
                            let _ = this.update(cx, |t, cx| t.open_path(&p, false, cx));
                        }
                    }
                })
                .detach();
            }
            Act::Save => self.save(cx),
            Act::Quit => cx.quit(),
            Act::Example(i) => {
                if let Some((_, p)) = self.examples.get(i).cloned() {
                    self.open_path(&p, true, cx);
                }
            }
            Act::Undo => self.undo(cx),
            Act::Redo => self.redo(cx),
            Act::Duplicate => self.duplicate_selected(cx),
            Act::Remove => self.remove_selected(cx),
            Act::ToggleEnabled => self.toggle_enabled(cx),
            Act::Up => self.move_selected(-1, cx),
            Act::Down => self.move_selected(1, cx),
            Act::Run => {
                self.start_run();
            }
            Act::Stop => self.stop_run(),
            Act::Pause => self.toggle_pause(),
            Act::PlayPause => {
                self.playing = !self.playing;
                if self.playing {
                    if self.run.as_ref().map(|r| !r.is_active() && self.run_stale).unwrap_or(true) {
                        self.start_run();
                    }
                    if self.position + 1 >= self.frame_count() {
                        self.position = 0;
                    }
                }
            }
            Act::AutoRerun => self.auto_rerun = !self.auto_rerun,
            Act::Quality(r, f) => {
                self.quality = wavedude_core::runs::PreviewQuality { resolution_divisor: r, frame_divisor: f };
                self.scratch = None;
                self.new_spec(cx);
            }
            Act::ExportField => self.export_sequence(true, false, false, cx),
            Act::ExportIntensity => self.export_sequence(false, true, false, cx),
            Act::ExportBoth => self.export_sequence(true, true, false, cx),
            Act::ExportStill => self.export_sequence(true, true, true, cx),
            Act::ExportCsv => self.export_probe_csv(cx),
            Act::CancelExport => self.export_cancel.store(true, std::sync::atomic::Ordering::Relaxed),
            Act::ToggleLog => self.show_log = !self.show_log,
            Act::AddSource => self.add_source(cx),
            Act::AddPart(k) => self.add_part(k, cx),
            Act::AddProbe(d) => self.add_probe(d, cx),
            Act::AddScheme => self.add_scheme(cx),
            Act::Handles => {
                let v = self.project.display.handles_in_preview;
                self.edit(Sel::Display, "HandlesInPreview", if v { "false" } else { "true" }, cx);
            }
            Act::Labels => {
                let v = self.project.display.labels_in_preview;
                self.edit(Sel::Display, "LabelsInPreview", if v { "false" } else { "true" }, cx);
            }
            Act::FieldPic => {
                let v = self.project.display.field.preview;
                self.edit(Sel::Display, "FPreview", if v { "false" } else { "true" }, cx);
            }
            Act::IntensityPic => {
                let v = self.project.display.intensity.preview;
                self.edit(Sel::Display, "IPreview", if v { "false" } else { "true" }, cx);
            }
        }
        let _ = window;
        cx.notify();
    }

    // ------------------------------------------------------------ form inputs
    fn ensure_input(&mut self, key: &str, sel: Sel, field_key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(i) = self.inputs.get(key) {
            return i.state.clone();
        }
        let state = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
        let fk = field_key.to_string();
        let sub = cx.subscribe_in(&state, window, move |this: &mut Self, st: &Entity<InputState>, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } | InputEvent::Blur => {
                let v = st.read(cx).value().to_string();
                this.edit(sel, &fk, &v, cx);
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    let cur = props::get(&this.project, sel, &fk);
                    st.update(cx, |s, cx| s.set_value(cur, window, cx));
                }
            }
            _ => {}
        });
        self.inputs.insert(key.to_string(), FieldInput { state: state.clone(), _sub: sub });
        state
    }

    fn resync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ver = (self.sel, self.form_version);
        if self.inputs_for == Some(ver) {
            return;
        }
        self.inputs_for = Some(ver);
        let sel = self.sel;
        for f in props::fields(&self.project, sel) {
            if !matches!(f.kind, Kind::Text | Kind::Number) {
                continue;
            }
            let key = format!("{}:{}", sel.id(), f.key);
            if let Some(i) = self.inputs.get(&key) {
                let st = i.state.clone();
                if !st.read(cx).focus_handle(cx).is_focused(window) {
                    let v = props::get(&self.project, sel, &f.key);
                    st.update(cx, |s, cx| s.set_value(v, window, cx));
                }
            }
        }
    }

    fn sync_slider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let max = (self.frame_count().saturating_sub(1)).max(1) as f32;
        let pos = self.position as f32;
        self.slider.update(cx, |s, cx| {
            if (s.max_value() - max).abs() > 0.5 {
                s.set_max(max, window, cx);
            }
            if (s.value().start() - pos).abs() > 0.5 {
                s.set_value(pos, window, cx);
            }
        });
    }

    // ------------------------------------------------------------ pieces
    fn menu_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let menus = menus(self);
        let mut bar = div().flex().flex_row().h(pxf(MENU_H)).w_full().bg(rgb(BAR)).border_b_1().border_color(rgb(BORDER)).items_center();
        for (i, (name, _)) in menus.iter().enumerate() {
            let open = self.open_menu == Some(i);
            bar = bar.child(
                div()
                    .id(("menu", i))
                    .px_3()
                    .h_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .bg(if open { rgb(SEL) } else { rgb(BAR) })
                    .hover(|s| s.bg(rgb(SEL)))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_menu = if this.open_menu == Some(i) { None } else { Some(i) };
                        cx.notify();
                    })),
            );
        }
        bar.child(div().flex_1()).child(
            div().px_3().text_color(rgb(DIM)).child(format!(
                "{}{}",
                self.path.as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Unsaved project".into()),
                if self.dirty { " *" } else { "" }
            )),
        )
    }

    fn menu_dropdown(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let i = self.open_menu?;
        let menus = menus(self);
        let (_, items) = menus.into_iter().nth(i)?;
        // left offsets by header index (approximate widths)
        let left = [0.0, 48.0, 96.0, 142.0, 214.0][i.min(4)];
        let mut list = div()
            .id("menu-list")
            .absolute()
            .top(pxf(MENU_H))
            .left(pxf(left))
            .min_w(pxf(260.0))
            .max_h(pxf(620.0))
            .overflow_y_scroll()
            .bg(rgb(BAR))
            .border_1()
            .border_color(rgb(BORDER))
            .py_1()
            .flex()
            .flex_col();
        for (n, (label, act)) in items.into_iter().enumerate() {
            list = list.child(
                div()
                    .id(("mi", n))
                    .px_3()
                    .py(pxf(3.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(SEL)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| this.run_act(act.clone(), window, cx))),
            );
        }
        Some(list)
    }

    fn tree_row(&self, id: String, label: String, sel: Sel, indent: f32, dim: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.sel == sel;
        div()
            .id(SharedString::from(id))
            .pl(pxf(8.0 + indent))
            .h(pxf(22.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(if selected { rgb(SEL) } else { rgb(PANE) })
            .text_color(if dim { rgb(DIM) } else { rgb(TEXT) })
            .hover(|s| s.bg(rgb(0x2a2d2e)))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.sel = sel;
                this.form_version += 1;
                cx.notify();
            }))
    }

    fn header(label: &str) -> Div {
        div().pl(pxf(8.0)).pt(pxf(8.0)).pb(pxf(2.0)).text_color(rgb(DIM)).text_size(pxf(11.0)).child(label.to_uppercase())
    }

    fn tree(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div().id("tree").flex().flex_col().w(pxf(LEFT_W)).h_full().bg(rgb(PANE)).border_r_1().border_color(rgb(BORDER)).overflow_y_scroll();
        col = col
            .child(self.tree_row("t-proj".into(), "Project".into(), Sel::Project, 0.0, false, cx))
            .child(self.tree_row("t-scene".into(), "Scene".into(), Sel::Scene, 14.0, false, cx))
            .child(self.tree_row("t-sim".into(), "Simulation".into(), Sel::Simulation, 14.0, false, cx))
            .child(self.tree_row("t-disp".into(), "Display".into(), Sel::Display, 14.0, false, cx));
        col = col.child(Self::header("Colour schemes"));
        for (i, s) in self.project.color_schemes.iter().enumerate().map(|(i, s)| (i, s.name.clone())).collect::<Vec<_>>() {
            col = col.child(self.tree_row(format!("t-sc{}", i), s, Sel::Scheme(i), 14.0, false, cx));
        }
        col = col.child(Self::header("Sources"));
        for (i, (n, en)) in self.project.sources.iter().enumerate().map(|(i, s)| (i, (s.name.clone(), s.enabled))).collect::<Vec<_>>() {
            col = col.child(self.tree_row(format!("t-so{}", i), n, Sel::Source(i), 14.0, !en, cx));
        }
        col = col.child(Self::header("Optical parts"));
        for (i, (n, en)) in self.project.parts.iter().enumerate().map(|(i, s)| (i, (s.name.clone(), s.enabled))).collect::<Vec<_>>() {
            col = col.child(self.tree_row(format!("t-pa{}", i), n, Sel::Part(i), 14.0, !en, cx));
        }
        col = col.child(Self::header("Probes"));
        for (i, (n, en)) in self.project.probes.iter().enumerate().map(|(i, s)| (i, (s.name.clone(), s.active))).collect::<Vec<_>>() {
            col = col.child(self.tree_row(format!("t-pr{}", i), n, Sel::Probe(i), 14.0, !en, cx));
        }
        let btn = |id: &'static str, label: &'static str, act: Act, cx: &mut Context<Self>| {
            Button::new(id).label(label).ghost().on_click(cx.listener(move |this, _, window, cx| this.run_act(act.clone(), window, cx)))
        };
        let toolbar = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_1()
            .p_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(btn("a-src", "+ Source", Act::AddSource, cx))
            .child(btn("a-prb", "+ Probe", Act::AddProbe(Detector::Standard), cx))
            .child(btn("a-lens", "+ Lens", Act::AddPart(PartKind::Lens), cx))
            .child(btn("a-rect", "+ Rect", Act::AddPart(PartKind::Rectangle), cx))
            .child(btn("a-dup", "Duplicate", Act::Duplicate, cx))
            .child(btn("a-del", "Delete", Act::Remove, cx));
        div().flex().flex_col().w(pxf(LEFT_W)).h_full().child(toolbar).child(col)
    }

    fn form(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.resync_inputs(window, cx);
        let sel = self.sel;
        let title = props::title(&self.project, sel);
        let fields = props::fields(&self.project, sel);
        let mut col = div().id("form").flex().flex_col().w(pxf(RIGHT_W)).h_full().bg(rgb(PANE)).border_l_1().border_color(rgb(BORDER)).overflow_y_scroll().p_2().gap_1();
        col = col.child(div().text_size(pxf(14.0)).pb_1().child(title));
        if let Sel::Part(i) = sel {
            if let Some(p) = self.project.parts.get(i) {
                col = col.child(div().text_color(rgb(DIM)).pb_1().child(format!("Kind: {}", p.kind.stem())));
            }
        }
        let mut section = "";
        for f in fields {
            if f.section != section {
                section = f.section;
                col = col.child(Self::header(section).pl(pxf(0.0)));
            }
            let value = props::get(&self.project, sel, &f.key);
            let key = f.key.clone();
            let row = div().flex().flex_row().items_center().gap_2().min_h(pxf(26.0));
            let label = div().w(pxf(130.0)).flex_shrink_0().text_color(rgb(DIM)).text_size(pxf(11.5)).child(f.label.clone());
            let id = format!("{}:{}", sel.id(), f.key);
            let control: AnyElement = match f.kind {
                Kind::Text | Kind::Number => {
                    let st = self.ensure_input(&id, sel, &f.key, &value, window, cx);
                    div().flex_1().child(Input::new(&st)).into_any_element()
                }
                Kind::Bool => {
                    let on = value == "true";
                    div()
                        .flex_1()
                        .child(Checkbox::new(SharedString::from(id.clone())).checked(on).on_click(cx.listener(move |this, v: &bool, _, cx| {
                            this.edit(sel, &key, if *v { "true" } else { "false" }, cx);
                        })))
                        .into_any_element()
                }
                Kind::Choice(opts) => {
                    let idx = opts.iter().position(|o| o.eq_ignore_ascii_case(&value)).unwrap_or(0);
                    let next = opts[(idx + 1) % opts.len()].clone();
                    div()
                        .flex_1()
                        .child(
                            Button::new(SharedString::from(id.clone())).label(value.clone()).on_click(cx.listener(move |this, _, _, cx| {
                                this.edit(sel, &key, &next, cx);
                            })),
                        )
                        .into_any_element()
                }
                Kind::Action => {
                    let k = key.clone();
                    div()
                        .flex_1()
                        .child(Button::new(SharedString::from(id.clone())).label("Do").on_click(cx.listener(move |this, _, window, cx| {
                            if k == "Csv" {
                                this.run_act(Act::ExportCsv, window, cx);
                            } else {
                                this.edit(sel, &k, "1", cx);
                            }
                        })))
                        .into_any_element()
                }
                Kind::Info => div().flex_1().child(value.clone()).into_any_element(),
            };
            col = col.child(row.child(label).child(control));
        }
        col
    }

    fn picture_size(&self, vw: f32, vh: f32) -> (f32, f32, f32, bool) {
        let cw = (vw - LEFT_W - RIGHT_W - 16.0).max(100.0);
        let ch = (vh - MENU_H - TIMELINE_H - STATUS_H - GRAPH_H - 70.0).max(100.0);
        let (w, h) = (self.project.scene.width as f32, self.project.scene.height as f32);
        let n = self.project.display.field.preview as usize + self.project.display.intensity.preview as usize;
        if n < 2 {
            let s = (cw / w).min(ch / h);
            return (w * s, h * s, s, false);
        }
        let side = ((cw / 2.0 - 8.0) / w).min(ch / h);
        let stack = (cw / w).min((ch / 2.0 - 30.0) / h);
        if side >= stack {
            (w * side, h * side, side, false)
        } else {
            (w * stack, h * stack, stack, true)
        }
    }

    fn handle(&self, id: String, x: f32, y: f32, selected: bool, round: bool, what: DragWhat, label: Option<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.scale;
        let size = 11.0;
        let color = if selected { rgb(HANDLE_SEL) } else { rgb(HANDLE) };
        let mut d = div()
            .id(SharedString::from(id))
            .absolute()
            .left(pxf(x * s - size / 2.0))
            .top(pxf(y * s - size / 2.0))
            .w(pxf(size))
            .h(pxf(size))
            .border_2()
            .border_color(color)
            .bg(rgba(0x00000066))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.begin_drag(what, (f32::from(ev.position.x), f32::from(ev.position.y)), cx);
                    cx.stop_propagation();
                }),
            );
        if round {
            d = d.rounded_full();
        }
        if let Some(l) = label {
            d = d.child(div().absolute().left(pxf(size + 2.0)).top(pxf(-3.0)).text_size(pxf(11.0)).text_color(color).whitespace_nowrap().child(l));
        }
        d
    }

    fn picture_pane(&mut self, layer: usize, w: f32, h: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let img = self.picture(layer);
        let title = if layer == 0 { "Field" } else { "Intensity" };
        let mut holder = div().relative().w(pxf(w)).h(pxf(h)).bg(rgb(0x000000)).border_1().border_color(rgb(BORDER));
        match img {
            Some(i) => holder = holder.child(img_el(i, w, h)),
            None => holder = holder.child(div().p_4().text_color(rgb(DIM)).child("computing…")),
        }
        let d = &self.project.display;
        if d.handles_in_preview || true {
            let show_handles = d.handles_in_preview;
            let labels = d.labels_in_preview;
            if let Some(r) = &self.run {
                let _ = r;
            }
            for (i, s) in self.project.sources.iter().enumerate() {
                let selected = self.sel == Sel::Source(i);
                if show_handles || selected {
                    let lab = if labels || selected { Some(s.name.clone()) } else { None };
                    holder = holder.child(self.handle(format!("h{}-so{}", layer, i), s.x as f32, s.y as f32, selected, true, DragWhat::Source(i), lab, cx));
                }
            }
            for (i, p) in self.project.parts.iter().enumerate() {
                let selected = self.sel == Sel::Part(i);
                if show_handles || selected {
                    let lab = if labels || selected { Some(p.name.clone()) } else { None };
                    holder = holder.child(self.handle(format!("h{}-pa{}", layer, i), p.x as f32, p.y as f32, selected, false, DragWhat::Part(i), lab, cx));
                }
            }
            for (i, p) in self.project.probes.iter().enumerate() {
                let on_layer = (p.layer == ProbeLayer::Field) == (layer == 0);
                let selected = self.sel == Sel::Probe(i);
                if !on_layer || !(show_handles || selected) {
                    continue;
                }
                let lab = if labels || selected { Some(p.name.clone()) } else { None };
                holder = holder.child(self.handle(format!("h{}-pa{}", layer, i), p.ax as f32, p.ay as f32, selected, true, DragWhat::ProbeA(i), lab, cx));
                if p.kind == ProbeKind::Line {
                    let (a, b) = ((p.ax as f32, p.ay as f32), (p.bx as f32, p.by as f32));
                    let s = self.scale;
                    let color = if selected { HANDLE_SEL } else { HANDLE };
                    holder = holder.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let mut pb = PathBuilder::stroke(px(1.5));
                                pb.move_to(point(bounds.origin.x + px(a.0 * s), bounds.origin.y + px(a.1 * s)));
                                pb.line_to(point(bounds.origin.x + px(b.0 * s), bounds.origin.y + px(b.1 * s)));
                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, rgb(color));
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    );
                    holder = holder.child(self.handle(format!("h{}-pb{}", layer, i), p.bx as f32, p.by as f32, selected, true, DragWhat::ProbeB(i), None, cx));
                }
            }
        }
        div().flex().flex_col().gap_1().child(div().text_color(rgb(DIM)).text_size(pxf(11.0)).child(title)).child(holder)
    }

    fn graphs(&self) -> impl IntoElement {
        let traces = self.traces();
        let every = self.project.simulation.visualize_every.max(1) as usize;
        let mut row = div().id("graphs").flex().flex_row().gap_2().p_2().h(pxf(GRAPH_H)).w_full().bg(rgb(PANE)).border_t_1().border_color(rgb(BORDER)).overflow_x_scroll();
        for (i, p) in self.project.probes.iter().enumerate() {
            if !p.active {
                continue;
            }
            let t = traces.iter().find(|t| t.name == p.name).cloned();
            let (values, label) = graph_values(p, t.as_ref(), self.position, every);
            let (lo, hi) = if p.auto_scale_y || p.y_max <= p.y_min {
                let m = values.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                let m = if m <= 0.0 { 1.0 } else { m };
                if p.measurement == Measurement::Amplitude && p.layer == ProbeLayer::Field { (-m, m) } else { (0.0, m) }
            } else {
                (p.y_min as f32, p.y_max as f32)
            };
            let log = p.y_scale == ValueScale::Logarithmic;
            let selected = self.sel == Sel::Probe(i);
            let graph = canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    window.paint_quad(fill(b, rgb(0x141414)));
                    let n = values.len();
                    if n < 2 {
                        return;
                    }
                    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                    let mut pb = PathBuilder::stroke(px(1.2));
                    for (k, v) in values.iter().enumerate() {
                        let v = *v;
                        let t = if log {
                            let top = hi.max(1e-12);
                            let dec = 6.0f32;
                            ((v.max(1e-12) / top).log10() / dec + 1.0).clamp(0.0, 1.0)
                        } else if hi > lo {
                            ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let pt = point(b.origin.x + px(w * k as f32 / (n - 1) as f32), b.origin.y + px(h * (1.0 - t)));
                        if k == 0 {
                            pb.move_to(pt);
                        } else {
                            pb.line_to(pt);
                        }
                    }
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, rgb(0x4ec9b0));
                    }
                },
            )
            .w_full()
            .h(pxf(GRAPH_H - 52.0));
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .w(pxf(300.0))
                    .flex_shrink_0()
                    .p_1()
                    .border_1()
                    .border_color(if selected { rgb(HANDLE_SEL) } else { rgb(BORDER) })
                    .child(div().text_size(pxf(11.0)).child(format!("{}  {}", p.name, label)))
                    .child(graph),
            );
        }
        row
    }

    fn timeline(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.frame_count();
        let (state, step) = match &self.run {
            Some(r) => (format!("{:?}", r.state()), r.step()),
            None => ("No run".into(), 0),
        };
        let btn = |id: &'static str, label: String, act: Act, cx: &mut Context<Self>| {
            Button::new(id).label(label).on_click(cx.listener(move |this, _, window, cx| this.run_act(act.clone(), window, cx)))
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .h(pxf(TIMELINE_H))
            .w_full()
            .bg(rgb(BAR))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(btn("b-run", "Run".into(), Act::Run, cx))
            .child(btn("b-pause", "Pause".into(), Act::Pause, cx))
            .child(btn("b-stop", "Stop".into(), Act::Stop, cx))
            .child(btn("b-play", if self.playing { "⏸ Playing".into() } else { "▶ Play".to_string() }, Act::PlayPause, cx))
            .child(div().flex_1().child(Slider::new(&self.slider)))
            .child(div().w(pxf(150.0)).child(format!("frame {} / {}", self.position, n - 1)))
            .child(div().w(pxf(190.0)).text_color(rgb(DIM)).child(format!("{} · step {}{}", state, step, if self.computing { " · computing" } else { "" })))
    }

    fn status_bar(&self) -> impl IntoElement {
        let spec = self.spec.as_ref();
        let info = spec
            .map(|s| format!("{}×{} px · {} steps · {} frames · {}", s.width, s.height, s.steps, s.frame_count(), if s.options.fourth_order { "4th-order" } else { "9-point" }))
            .unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .px_2()
            .h(pxf(STATUS_H))
            .w_full()
            .bg(rgb(ACCENT))
            .text_color(rgb(0xffffff))
            .text_size(pxf(11.5))
            .child(div().flex_1().child(self.status.clone()))
            .child(div().child(info))
    }

    fn log_overlay(&self) -> Option<impl IntoElement> {
        if !self.show_log {
            return None;
        }
        let mut col = div().id("log").absolute().bottom(pxf(STATUS_H)).right(pxf(0.0)).w(pxf(520.0)).h(pxf(260.0)).bg(rgb(BAR)).border_1().border_color(rgb(BORDER)).overflow_y_scroll().p_2().flex().flex_col();
        for l in self.log.iter().rev().take(200) {
            col = col.child(div().text_size(pxf(11.0)).child(l.clone()));
        }
        Some(col)
    }
}

fn img_el(i: Arc<RenderImage>, w: f32, h: f32) -> impl IntoElement {
    img(ImageSource::Render(i)).w(pxf(w)).h(pxf(h)).object_fit(ObjectFit::Fill)
}

fn graph_values(p: &Probe, t: Option<&ProbeTrace>, position: usize, every: usize) -> (Vec<f32>, String) {
    let Some(t) = t else { return (vec![], "no data".into()) };
    if t.shows_profile {
        let k = position.min(t.profiles.len().saturating_sub(1));
        let v = t.profiles.get(k).cloned().unwrap_or_default();
        return (v, "profile".into());
    }
    let end = (position * every).min(t.series.len().saturating_sub(1));
    if t.series.is_empty() {
        return (vec![], "no data".into());
    }
    let start = if p.scale_mode == ScaleMode::Running && p.window > 0 { (end + 1).saturating_sub(p.window as usize) } else { 0 };
    // thin out very long series so the polyline stays cheap
    let slice = &t.series[start..=end];
    let stride = (slice.len() / 600).max(1);
    (slice.iter().step_by(stride).copied().collect(), format!("step {}", end))
}

impl Render for WaveApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused_once {
            self.focused_once = true;
            window.focus(&self.focus, cx);
        }
        for i in self.to_drop.drain(..) {
            let _ = window.drop_image(i);
        }
        let vs = window.viewport_size();
        let (vw, vh) = (f32::from(vs.width), f32::from(vs.height));
        self.sync_slider(window, cx);
        let (pw, ph, scale, stacked) = self.picture_size(vw, vh);
        self.scale = scale;
        let d = &self.project.display;
        let (show_f, show_i) = (d.field.preview, d.intensity.preview);

        let mut pics = div().flex().gap_2().p_2().items_start().justify_center();
        pics = if stacked { pics.flex_col() } else { pics.flex_row() };
        if show_f {
            pics = pics.child(self.picture_pane(0, pw, ph, cx));
        }
        if show_i {
            pics = pics.child(self.picture_pane(1, pw, ph, cx));
        }
        let centre = div().id("centre").flex().flex_col().flex_1().h_full().overflow_hidden().child(pics);

        let body = div().flex().flex_row().flex_1().min_h(pxf(0.0)).child(self.tree(cx)).child(centre).child(self.form(window, cx));

        let menu = self.menu_bar(cx);
        let dropdown = self.menu_dropdown(cx);
        let timeline = self.timeline(cx);
        let graphs = self.graphs();
        let status = self.status_bar();
        let log = self.log_overlay();

        let mut root = div()
            .id("root")
            .key_context("WaveApp")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(pxf(12.5))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.drag.is_some() {
                    this.drag_to((f32::from(ev.position.x), f32::from(ev.position.y)), cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.end_drag(cx)))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if !this.focus.is_focused(window) {
                    return;
                }
                let k = ev.keystroke.key.as_str();
                let m = ev.keystroke.modifiers;
                let act = match (k, (m.platform || m.control), m.shift) {
                    ("space", false, _) => Some(Act::PlayPause),
                    ("z", true, false) => Some(Act::Undo),
                    ("z", true, true) | ("y", true, _) => Some(Act::Redo),
                    ("s", true, _) => Some(Act::Save),
                    ("n", true, _) => Some(Act::New),
                    ("o", true, _) => Some(Act::Open),
                    ("f5", _, _) => Some(Act::Run),
                    ("delete", _, _) | ("backspace", _, _) => Some(Act::Remove),
                    ("left", _, _) => {
                        let p = this.position.saturating_sub(1);
                        this.playing = false;
                        this.set_position(p, cx);
                        None
                    }
                    ("right", _, _) => {
                        let p = this.position + 1;
                        this.playing = false;
                        this.set_position(p, cx);
                        None
                    }
                    ("end", _, _) => {
                        let p = this.frame_count() - 1;
                        this.set_position(p, cx);
                        None
                    }
                    ("home", _, _) => {
                        this.set_position(0, cx);
                        None
                    }
                    _ => None,
                };
                if let Some(a) = act {
                    this.run_act(a, window, cx);
                }
            }))
            .child(menu)
            .child(body)
            .child(timeline)
            .child(graphs)
            .child(status);
        if let Some(dd) = dropdown {
            root = root.child(dd);
        }
        if let Some(l) = log {
            root = root.child(l);
        }
        root
    }
}
