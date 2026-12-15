//! Application state and logic: the project, the run, scratch frames, playback, undo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::*;
use smallvec::SmallVec;

use wavedude_core::engine::scene::ScenePixels;
use wavedude_core::export::{self, ExportOptions};
use wavedude_core::model::*;
use wavedude_core::probes::ProbeTrace;
use wavedude_core::rendering::ColorLut;
use wavedude_core::runs::*;

use crate::props::{self, Sel};

#[derive(Clone, Copy, Debug)]
pub enum DragWhat {
    Source(usize),
    Part(usize),
    ProbeA(usize),
    ProbeB(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub what: DragWhat,
    pub mouse: (f32, f32),
    pub start: (i32, i32),
}

pub struct FieldInput {
    pub state: Entity<InputState>,
    pub _sub: Subscription,
}

type ScratchSlot = Arc<Mutex<Option<(u64, ScratchResult)>>>;

pub struct WaveApp {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub sel: Sel,
    pub quality: PreviewQuality,
    pub auto_rerun: bool,
    pub pixels: Arc<ScenePixels>,
    pub outline: Arc<Vec<u8>>,
    pub spec: Option<Arc<RunSpec>>,
    pub run: Option<SimulationRun>,
    pub run_stale: bool,
    pub luts: [Option<ColorLut>; 2],
    pub position: usize,
    pub playing: bool,
    pub last_tick: Instant,
    pub play_accum: f64,
    pub speed: f64,
    pub looping: bool,
    // scratch frames
    scratch_gen: u64,
    scratch_cancel: Arc<AtomicBool>,
    scratch_slot: ScratchSlot,
    pub scratch: Option<(usize, Arc<Frame>)>,
    pub scratch_traces: Vec<ProbeTrace>,
    pub computing: bool,
    // pictures
    pub images: [Option<Arc<RenderImage>>; 2],
    pub to_drop: Vec<Arc<RenderImage>>,
    shown_key: [u64; 2],
    pub version: u64,
    pub looks_version: u64,
    // ui
    pub open_menu: Option<usize>,
    pub inputs: HashMap<String, FieldInput>,
    pub inputs_for: Option<(Sel, u64)>,
    pub form_version: u64,
    pub slider: Entity<SliderState>,
    pub _slider_sub: Subscription,
    pub drag: Option<Drag>,
    pub scale: f32,
    pub status: String,
    pub log: Vec<String>,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub examples: Vec<(String, PathBuf)>,
    pub export_progress: Arc<Mutex<Option<(usize, usize, bool)>>>,
    pub export_cancel: Arc<AtomicBool>,
    pub show_log: bool,
    pub focus: FocusHandle,
    pub focused_once: bool,
}

fn find_examples() -> Vec<(String, PathBuf)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Examples");
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map(|x| x == "wdproj").unwrap_or(false))
                .map(|p| (p.file_stem().unwrap().to_string_lossy().replace('_', " "), p))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

impl WaveApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().min(0.0).max(1.0).step(1.0).default_value(0.0));
        let slider_sub = cx.subscribe_in(&slider, window, |this: &mut Self, _, ev: &gpui_kit::component::slider::SliderEvent, _w, cx| {
            if let gpui_kit::component::slider::SliderEvent::Change(v) = ev {
                let k = v.start().round().max(0.0) as usize;
                if k != this.position {
                    this.playing = false;
                    this.set_position(k, cx);
                }
            }
        });
        let examples = find_examples();
        let mut me = WaveApp {
            project: Project::starter(),
            path: None,
            dirty: false,
            sel: Sel::Project,
            quality: PreviewQuality { resolution_divisor: 2, frame_divisor: 1 },
            auto_rerun: true,
            pixels: Arc::new(ScenePixels::blank(1, 1, 255)),
            outline: Arc::new(vec![]),
            spec: None,
            run: None,
            run_stale: false,
            luts: [None, None],
            position: 0,
            playing: false,
            last_tick: Instant::now(),
            play_accum: 0.0,
            speed: 1.0,
            looping: true,
            scratch_gen: 0,
            scratch_cancel: Arc::new(AtomicBool::new(false)),
            scratch_slot: Arc::new(Mutex::new(None)),
            scratch: None,
            scratch_traces: vec![],
            computing: false,
            images: [None, None],
            to_drop: vec![],
            shown_key: [u64::MAX; 2],
            version: 1,
            looks_version: 1,
            open_menu: None,
            inputs: HashMap::new(),
            inputs_for: None,
            form_version: 0,
            slider,
            _slider_sub: slider_sub,
            drag: None,
            scale: 1.0,
            status: "Ready".into(),
            log: vec![],
            undo: vec![],
            redo: vec![],
            examples,
            export_progress: Arc::new(Mutex::new(None)),
            export_cancel: Arc::new(AtomicBool::new(false)),
            show_log: false,
            focus: cx.focus_handle(),
            focused_once: false,
        };
        // A smaller default canvas keeps the first start quick on the CPU engine.
        me.project.scene.width = 960;
        me.project.scene.height = 540;
        me.project.simulation.steps = 1200;
        me.project.sources[0].x = 480;
        me.project.sources[0].y = 270;
        me.project.normalize();
        me.rebuild(cx);
        // 30 Hz UI timer: polls the run, the scratch slot and advances playback.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(33)).await;
            if this.update(cx, |t, cx| t.tick(cx)).is_err() {
                break;
            }
        })
        .detach();
        me
    }

    // ------------------------------------------------------------ logging
    pub fn say(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.status = m.clone();
        self.log.push(m);
        if self.log.len() > 500 {
            self.log.remove(0);
        }
    }

    // ------------------------------------------------------------ project plumbing
    pub fn frame_count(&self) -> usize {
        self.spec.as_ref().map(|s| s.frame_count()).unwrap_or(1).max(1)
    }

    fn lut_for(&self, layer: usize) -> Option<ColorLut> {
        let l = if layer == 0 { &self.project.display.field } else { &self.project.display.intensity };
        let scheme = self.project.find_scheme(&l.color_scheme)?;
        Some(ColorLut::new(&scheme, l.black_level))
    }

    pub fn refresh_luts(&mut self) {
        self.luts = [self.lut_for(0), self.lut_for(1)];
        self.looks_version += 1;
    }

    /// Recompose the scene, make a new run spec, restart the run and ask for the scratch frame.
    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.project.normalize();
        match compose_scene(&self.project) {
            Ok(px) => {
                self.outline = Arc::new(export::scene_outline(&px));
                self.pixels = Arc::new(px);
            }
            Err(e) => {
                self.say(format!("Scene error: {}", e));
                return;
            }
        }
        self.refresh_luts();
        self.new_spec(cx);
    }

    /// A new spec from the current pixels (no repaint): sources, probes, solver changes.
    pub fn new_spec(&mut self, cx: &mut Context<Self>) {
        self.project.normalize();
        let spec = Arc::new(RunSpec::create(&self.project, &self.pixels, self.quality));
        self.spec = Some(spec.clone());
        if let Some(r) = self.run.take() {
            r.stop();
        }
        self.run_stale = true;
        self.version += 1;
        self.position = self.position.min(self.frame_count() - 1);
        if self.auto_rerun {
            self.start_run();
        }
        self.request_scratch();
        cx.notify();
    }

    pub fn start_run(&mut self) {
        if let Some(spec) = &self.spec {
            if let Some(r) = self.run.take() {
                r.stop();
            }
            self.run = Some(SimulationRun::start((**spec).clone()));
            self.run_stale = false;
            self.say("Run started");
        }
    }

    pub fn stop_run(&mut self) {
        if let Some(r) = &self.run {
            r.stop();
        }
        self.say("Run stopped");
    }

    pub fn toggle_pause(&mut self) {
        if let Some(r) = &self.run {
            match r.state() {
                RunState::Paused => r.resume(),
                RunState::Running => r.pause(),
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ scratch frames
    pub fn request_scratch(&mut self) {
        let Some(spec) = self.spec.clone() else { return };
        self.scratch_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.scratch_cancel = cancel.clone();
        self.scratch_gen += 1;
        let gen = self.scratch_gen;
        let k = self.position;
        let slot = self.scratch_slot.clone();
        self.computing = true;
        std::thread::spawn(move || {
            if let Some(r) = scratch_frame(&spec, k, &cancel) {
                *slot.lock().unwrap() = Some((gen, r));
            }
        });
    }

    pub fn set_position(&mut self, k: usize, cx: &mut Context<Self>) {
        let k = k.min(self.frame_count() - 1);
        self.position = k;
        if self.frame_available(k).is_none() {
            self.request_scratch();
        }
        cx.notify();
    }

    /// The stored frame for timeline frame k, from the run or the scratch frame.
    pub fn frame_available(&self, k: usize) -> Option<Arc<Frame>> {
        if let (Some(run), Some(spec)) = (&self.run, &self.spec) {
            let d = spec.quality.frame_divisor.max(1);
            if k % d == 0 {
                if let Some(f) = run.frame(k / d) {
                    return Some(f);
                }
            }
        }
        match &self.scratch {
            Some((sk, f)) if *sk == k => Some(f.clone()),
            _ => None,
        }
    }

    pub fn frame_for_display(&self) -> Option<Arc<Frame>> {
        if let Some(f) = self.frame_available(self.position) {
            return Some(f);
        }
        // nearest stored frame while waiting
        if let (Some(run), Some(spec)) = (&self.run, &self.spec) {
            let d = spec.quality.frame_divisor.max(1);
            let mut j = self.position / d;
            loop {
                if let Some(f) = run.frame(j) {
                    return Some(f);
                }
                if j == 0 {
                    break;
                }
                j -= 1;
            }
        }
        self.scratch.as_ref().map(|(_, f)| f.clone())
    }

    pub fn traces(&self) -> Vec<ProbeTrace> {
        if let Some(run) = &self.run {
            let t = run.traces();
            if !t.is_empty() && run.step() > 0 {
                let need = self.position * self.project.simulation.visualize_every.max(1) as usize;
                if t.iter().all(|x| x.series.len() > need || x.shows_profile) {
                    return t;
                }
            }
        }
        self.scratch_traces.clone()
    }

    // ------------------------------------------------------------ timer
    fn tick(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        let mut redraw = false;
        // scratch result
        if let Some((gen, res)) = self.scratch_slot.lock().unwrap().take() {
            if gen == self.scratch_gen {
                let k = res.frame.step / self.project.simulation.visualize_every.max(1) as usize;
                self.scratch = Some((k, Arc::new(res.frame)));
                self.scratch_traces = res.traces;
                self.computing = false;
                redraw = true;
            }
        }
        // playback
        if self.playing {
            let fps = self.project.display.video.fps.max(1) as f64;
            self.play_accum += dt * fps * self.speed;
            let adv = self.play_accum.floor() as usize;
            if adv > 0 {
                self.play_accum -= adv as f64;
                let n = self.frame_count();
                let mut k = self.position + adv;
                if k >= n {
                    if self.looping {
                        k %= n;
                    } else {
                        k = n - 1;
                        self.playing = false;
                    }
                }
                // hold at the newest stored frame while a run is catching up
                let held = self.run.as_ref().map(|r| r.is_active()).unwrap_or(false) && self.frame_available(k).is_none();
                if !held {
                    self.position = k;
                    if self.frame_available(k).is_none() {
                        self.request_scratch();
                    }
                }
                redraw = true;
            }
        }
        if self.run.as_ref().map(|r| r.is_active()).unwrap_or(false) {
            redraw = true;
        }
        if let Some((done, total, finished)) = *self.export_progress.lock().unwrap() {
            self.status = if finished { format!("Export finished ({} files)", done) } else { format!("Exporting {}/{}", done, total) };
            redraw = true;
        }
        if redraw {
            cx.notify();
        }
    }

    // ------------------------------------------------------------ pictures
    /// Builds (or reuses) the image of one layer; returns it for display.
    pub fn picture(&mut self, layer: usize) -> Option<Arc<RenderImage>> {
        let frame = self.frame_for_display()?;
        let spec = self.spec.clone()?;
        let key = (Arc::as_ptr(&frame) as usize as u64)
            .wrapping_mul(31)
            .wrapping_add(self.looks_version * 7 + layer as u64)
            .wrapping_add(self.version << 40);
        if self.shown_key[layer] == key {
            if let Some(i) = &self.images[layer] {
                return Some(i.clone());
            }
        }
        let plane: &[u8] = if layer == 0 { &frame.field } else { frame.intensity.as_ref()? };
        let lut = self.luts[layer].as_ref()?;
        let (w, h) = (spec.out_width, spec.out_height);
        if plane.len() != w * h {
            return None;
        }
        let mut bgra = vec![0u8; w * h * 4];
        lut.render_indexed(plane, &mut bgra);
        let l = if layer == 0 { &self.project.display.field } else { &self.project.display.intensity };
        if l.overlay && !self.outline.is_empty() {
            let d = spec.quality.resolution_divisor.max(1);
            let o = export::reduce_outline(&self.outline, spec.width, d, w, h);
            export::apply_outline(&mut bgra, &o, l.overlay_gain);
        }
        let buf = image::RgbaImage::from_raw(w as u32, h as u32, bgra)?;
        let img = Arc::new(RenderImage::new(SmallVec::from_elem(image::Frame::new(buf), 1)));
        if let Some(old) = self.images[layer].replace(img.clone()) {
            self.to_drop.push(old);
        }
        self.shown_key[layer] = key;
        Some(img)
    }

    // ------------------------------------------------------------ undo
    pub fn snapshot(&mut self) {
        let s = self.project.save_string();
        if self.undo.last() != Some(&s) {
            self.undo.push(s);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(prev) = self.undo.pop() else { return };
        self.redo.push(self.project.save_string());
        self.restore(&prev, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.redo.pop() else { return };
        self.undo.push(self.project.save_string());
        self.restore(&next, cx);
    }

    fn restore(&mut self, text: &str, cx: &mut Context<Self>) {
        match Project::load_str(text) {
            Ok(p) => {
                self.project = p;
                self.clamp_selection();
                self.dirty = true;
                self.form_version += 1;
                self.rebuild(cx);
            }
            Err(e) => self.say(format!("Undo failed: {}", e)),
        }
    }

    pub fn clamp_selection(&mut self) {
        let p = &self.project;
        let ok = match self.sel {
            Sel::Source(i) => i < p.sources.len(),
            Sel::Part(i) => i < p.parts.len(),
            Sel::Probe(i) => i < p.probes.len(),
            Sel::Scheme(i) => i < p.color_schemes.len(),
            _ => true,
        };
        if !ok {
            self.sel = Sel::Project;
        }
    }

    // ------------------------------------------------------------ editing
    /// Applies a form value. Returns true when something changed.
    pub fn edit(&mut self, sel: Sel, key: &str, value: &str, cx: &mut Context<Self>) {
        let before = self.project.save_string();
        let mut p = self.project.clone();
        if !props::set(&mut p, sel, key, value) {
            return;
        }
        self.undo.push(before);
        self.redo.clear();
        self.project = p;
        self.dirty = true;
        self.form_version += 1;
        self.after_edit(sel, key, cx);
    }

    fn after_edit(&mut self, sel: Sel, key: &str, cx: &mut Context<Self>) {
        let rename = key == "Name";
        let structural = key.starts_with("add:") || key.starts_with("del:");
        let _ = structural;
        match sel {
            Sel::Display => {
                if key.ends_with("Scheme") || key.ends_with("BlackLevel") || key.ends_with("Brightness") || key.ends_with("Overlay") || key.ends_with("OverlayGain") || key.ends_with("Preview") {
                    if key.ends_with("Brightness") {
                        self.new_spec(cx);
                    }
                    self.refresh_luts();
                    cx.notify();
                    return;
                }
                if key.starts_with("Export") || key.contains("InExport") || key.contains("InPreview") || key == "Fps" || key == "Quality" {
                    cx.notify();
                    return;
                }
                self.rebuild(cx);
            }
            Sel::Scheme(_) => {
                self.refresh_luts();
                cx.notify();
            }
            Sel::Probe(_) | Sel::Source(_) if !rename => self.new_spec(cx),
            Sel::Probe(_) | Sel::Source(_) => cx.notify(),
            Sel::Project if key == "Description" => cx.notify(),
            _ => self.rebuild(cx),
        }
    }

    pub fn add_source(&mut self, cx: &mut Context<Self>) {
        self.snapshot();
        let (cx0, cy0) = (self.project.scene.width / 2, self.project.scene.height / 2);
        let i = self.project.add_source(cx0, cy0);
        self.sel = Sel::Source(i);
        self.form_version += 1;
        self.new_spec(cx);
    }

    pub fn add_part(&mut self, kind: PartKind, cx: &mut Context<Self>) {
        self.snapshot();
        let (cx0, cy0) = (self.project.scene.width / 2, self.project.scene.height / 2);
        let i = self.project.add_part(kind, cx0, cy0);
        self.sel = Sel::Part(i);
        self.form_version += 1;
        self.rebuild(cx);
    }

    pub fn add_probe(&mut self, detector: Detector, cx: &mut Context<Self>) {
        self.snapshot();
        let (cx0, cy0) = (self.project.scene.width / 2, self.project.scene.height / 2);
        let i = self.project.add_probe(cx0, cy0, detector);
        self.sel = Sel::Probe(i);
        self.form_version += 1;
        self.new_spec(cx);
    }

    pub fn add_scheme(&mut self, cx: &mut Context<Self>) {
        self.snapshot();
        let names: Vec<String> = self.project.color_schemes.iter().map(|s| s.name.clone()).collect();
        let name = wavedude_core::model::next_name("Scheme", names.iter().map(|s| s.as_str()));
        let mut s = wavedude_core::rendering::scheme::shipped_by_name("Default field").unwrap_or_else(|| wavedude_core::rendering::scheme::ColorScheme::new(&name, vec![]));
        s.name = name;
        self.project.color_schemes.push(s);
        self.sel = Sel::Scheme(self.project.color_schemes.len() - 1);
        self.form_version += 1;
        cx.notify();
    }

    pub fn duplicate_selected(&mut self, cx: &mut Context<Self>) {
        self.snapshot();
        match self.sel {
            Sel::Source(i) => {
                if let Some(n) = self.project.duplicate_source(i) {
                    self.sel = Sel::Source(n);
                }
                self.new_spec(cx);
            }
            Sel::Part(i) => {
                if let Some(n) = self.project.duplicate_part(i) {
                    self.sel = Sel::Part(n);
                }
                self.rebuild(cx);
            }
            Sel::Probe(i) => {
                if let Some(n) = self.project.duplicate_probe(i) {
                    self.sel = Sel::Probe(n);
                }
                self.new_spec(cx);
            }
            _ => {}
        }
        self.form_version += 1;
    }

    pub fn remove_selected(&mut self, cx: &mut Context<Self>) {
        match self.sel {
            Sel::Source(i) if i < self.project.sources.len() => {
                self.snapshot();
                self.project.sources.remove(i);
                self.sel = Sel::Sources_after(i, self.project.sources.len());
                self.new_spec(cx);
            }
            Sel::Part(i) if i < self.project.parts.len() => {
                self.snapshot();
                self.project.parts.remove(i);
                self.sel = Sel::parts_after(i, self.project.parts.len());
                self.rebuild(cx);
            }
            Sel::Probe(i) if i < self.project.probes.len() => {
                self.snapshot();
                self.project.probes.remove(i);
                self.sel = Sel::probes_after(i, self.project.probes.len());
                self.new_spec(cx);
            }
            Sel::Scheme(i) if i < self.project.color_schemes.len() => {
                self.snapshot();
                self.project.color_schemes.remove(i);
                self.sel = Sel::Project;
                self.refresh_luts();
                cx.notify();
            }
            _ => {}
        }
        self.form_version += 1;
    }

    pub fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        let (sel, cur) = match self.sel {
            Sel::Source(i) => (self.sel, self.project.sources.get(i).map(|s| s.enabled)),
            Sel::Part(i) => (self.sel, self.project.parts.get(i).map(|s| s.enabled)),
            Sel::Probe(i) => (self.sel, self.project.probes.get(i).map(|s| s.active)),
            _ => return,
        };
        if let Some(c) = cur {
            let key = if matches!(sel, Sel::Probe(_)) { "Active" } else { "Enabled" };
            self.edit(sel, key, if c { "false" } else { "true" }, cx);
        }
    }

    /// Moves the selected item one place up (-1) or down (+1) in its list.
    pub fn move_selected(&mut self, d: i32, cx: &mut Context<Self>) {
        fn mv<T>(v: &mut Vec<T>, i: usize, d: i32) -> Option<usize> {
            let j = i as i32 + d;
            if j < 0 || j >= v.len() as i32 {
                return None;
            }
            v.swap(i, j as usize);
            Some(j as usize)
        }
        self.snapshot();
        match self.sel {
            Sel::Source(i) => {
                if let Some(j) = mv(&mut self.project.sources, i, d) {
                    self.sel = Sel::Source(j);
                }
                self.new_spec(cx);
            }
            Sel::Part(i) => {
                if let Some(j) = mv(&mut self.project.parts, i, d) {
                    self.sel = Sel::Part(j);
                }
                self.rebuild(cx);
            }
            Sel::Probe(i) => {
                if let Some(j) = mv(&mut self.project.probes, i, d) {
                    self.sel = Sel::Probe(j);
                }
                self.new_spec(cx);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ handle dragging
    pub fn begin_drag(&mut self, what: DragWhat, mouse: (f32, f32), cx: &mut Context<Self>) {
        let p = &self.project;
        let (start, sel) = match what {
            DragWhat::Source(i) => (p.sources.get(i).map(|s| (s.x, s.y)), Sel::Source(i)),
            DragWhat::Part(i) => (p.parts.get(i).map(|s| (s.x, s.y)), Sel::Part(i)),
            DragWhat::ProbeA(i) => (p.probes.get(i).map(|s| (s.ax, s.ay)), Sel::Probe(i)),
            DragWhat::ProbeB(i) => (p.probes.get(i).map(|s| (s.bx, s.by)), Sel::Probe(i)),
        };
        self.sel = sel;
        if let Some(start) = start {
            self.snapshot();
            self.drag = Some(Drag { what, mouse, start });
        }
        cx.notify();
    }

    pub fn drag_to(&mut self, mouse: (f32, f32), cx: &mut Context<Self>) {
        let Some(d) = self.drag else { return };
        let s = self.scale.max(0.01);
        let dx = ((mouse.0 - d.mouse.0) / s).round() as i32;
        let dy = ((mouse.1 - d.mouse.1) / s).round() as i32;
        let (nx, ny) = (d.start.0 + dx, d.start.1 + dy);
        let (w, h) = (self.project.scene.width, self.project.scene.height);
        let (nx, ny) = (nx.clamp(0, w - 1), ny.clamp(0, h - 1));
        match d.what {
            DragWhat::Source(i) => {
                if let Some(s) = self.project.sources.get_mut(i) {
                    s.x = nx;
                    s.y = ny;
                }
            }
            DragWhat::Part(i) => {
                if let Some(s) = self.project.parts.get_mut(i) {
                    s.x = nx;
                    s.y = ny;
                }
            }
            DragWhat::ProbeA(i) => {
                if let Some(s) = self.project.probes.get_mut(i) {
                    let (ox, oy) = (s.ax, s.ay);
                    let attached = s.box_x == ox && s.box_y == oy;
                    let (ddx, ddy) = (nx - ox, ny - oy);
                    s.ax = nx;
                    s.ay = ny;
                    if s.kind == ProbeKind::Line {
                        s.bx += ddx;
                        s.by += ddy;
                    }
                    if attached {
                        s.box_x = nx;
                        s.box_y = ny;
                    }
                }
            }
            DragWhat::ProbeB(i) => {
                if let Some(s) = self.project.probes.get_mut(i) {
                    s.bx = nx;
                    s.by = ny;
                }
            }
        }
        self.form_version += 1;
        cx.notify();
    }

    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            self.form_version += 1;
            match self.sel {
                Sel::Part(_) => self.rebuild(cx),
                _ => self.new_spec(cx),
            }
        }
    }

    // ------------------------------------------------------------ files
    pub fn new_project(&mut self, cx: &mut Context<Self>) {
        self.load_project(Project::starter(), None, cx);
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>, cx: &mut Context<Self>) {
        self.project = p;
        self.path = path;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        self.sel = Sel::Project;
        self.position = 0;
        self.scratch = None;
        self.form_version += 1;
        self.rebuild(cx);
    }

    pub fn open_path(&mut self, path: &Path, as_example: bool, cx: &mut Context<Self>) {
        match Project::load(path) {
            Ok(p) => {
                self.say(format!("Opened {}", path.display()));
                self.load_project(p, if as_example { None } else { Some(path.to_path_buf()) }, cx);
            }
            Err(e) => self.say(format!("Could not open {}: {}", path.display(), e)),
        }
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone().unwrap_or_else(|| {
            let dir = dirs_home().join("WaveDudeNext");
            let _ = std::fs::create_dir_all(&dir);
            dir.join("Project.wdproj")
        });
        match self.project.save(&path) {
            Ok(()) => {
                self.say(format!("Saved {}", path.display()));
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.say(format!("Save failed: {}", e)),
        }
        cx.notify();
    }

    // ------------------------------------------------------------ export
    fn export_dir(&self) -> (PathBuf, String) {
        let base = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "export".into());
        let dir = self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| dirs_home().join("WaveDudeNext"));
        (dir.join(format!("{}_frames", base)), base)
    }

    pub fn export_sequence(&mut self, field: bool, intensity: bool, still: bool, cx: &mut Context<Self>) {
        let (folder, base_name) = self.export_dir();
        let p = self.project.clone();
        let from = if still { self.position } else { p.display.export_from.max(0) as usize };
        let to = if still { self.position } else { p.display.export_to.max(0) as usize };
        let opts = ExportOptions { field, intensity, from_frame: from, to_frame: if still { to.max(1) } else { to }, outline: true, folder: folder.clone(), base_name };
        let cancel = Arc::new(AtomicBool::new(false));
        self.export_cancel = cancel.clone();
        let progress = self.export_progress.clone();
        *progress.lock().unwrap() = Some((0, 1, false));
        self.say(format!("Exporting to {}", folder.display()));
        std::thread::spawn(move || {
            let pr = progress.clone();
            let r = export::export_png_sequence(&p, &opts, &move |d, t| *pr.lock().unwrap() = Some((d, t, false)), &cancel);
            match r {
                Ok(n) => *progress.lock().unwrap() = Some((n, n, true)),
                Err(_) => *progress.lock().unwrap() = Some((0, 0, true)),
            }
        });
        cx.notify();
    }

    pub fn export_probe_csv(&mut self, cx: &mut Context<Self>) {
        let Sel::Probe(i) = self.sel else { return };
        let name = self.project.probes.get(i).map(|p| p.name.clone()).unwrap_or_default();
        let traces = self.traces();
        if let Some(t) = traces.iter().find(|t| t.name == name) {
            let (dir, base) = self.export_dir();
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(format!("{}_{}.csv", base, name.replace(' ', "_")));
            match std::fs::write(&file, export::probe_csv(t)) {
                Ok(()) => self.say(format!("Wrote {}", file.display())),
                Err(e) => self.say(format!("CSV failed: {}", e)),
            }
        } else {
            self.say("No data for this probe yet");
        }
        cx.notify();
    }
}

pub fn dirs_home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

impl Sel {
    #[allow(non_snake_case)]
    pub fn Sources_after(i: usize, len: usize) -> Sel {
        if len == 0 { Sel::Project } else { Sel::Source(i.min(len - 1)) }
    }
    pub fn parts_after(i: usize, len: usize) -> Sel {
        if len == 0 { Sel::Project } else { Sel::Part(i.min(len - 1)) }
    }
    pub fn probes_after(i: usize, len: usize) -> Sel {
        if len == 0 { Sel::Project } else { Sel::Probe(i.min(len - 1)) }
    }
}
