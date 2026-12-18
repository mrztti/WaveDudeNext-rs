//! Application state and logic: the project, the run, scratch frames, playback and undo.
//! Nothing here draws; `ui` shows this state and calls its methods.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wavedude_core::engine::{EngineBuilder, Frame, ScenePixels};
use wavedude_core::export::{self, ExportOptions};
use wavedude_core::model::project::copy_name;
use wavedude_core::model::*;
use wavedude_core::probes::ProbeTrace;
use wavedude_core::rendering::ColorLut;
use wavedude_core::runs::*;
use wavedude_gpu::GpuContext;

use crate::design::{Design, Editing};
use crate::props::{self, Sel};

/// Length in cells of the arrow that shows and turns a laser's direction.
pub const LASER_ARROW: f64 = 40.0;

#[derive(Clone, Copy, Debug)]
pub enum DragWhat {
    Source(usize),
    Part(usize),
    ProbeA(usize),
    ProbeB(usize),
    /// The arrow tip that turns a laser.
    LaserAim(usize),
    /// A vertex of a part's shape: the part, the vertex's role and its index.
    Vertex(usize, crate::vertices::Role, usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Drag {
    pub what: DragWhat,
    pub mouse: (f32, f32),
    pub start: (i32, i32),
    /// Where the dragged point lay on the canvas when the drag began (a vertex is not on whole pixels).
    pub start_f: (f64, f64),
    pub moved: bool,
}

type ScratchSlot = Arc<Mutex<Option<(u64, ScratchResult)>>>;

/// Budget for the frames a preview run keeps in memory.
const STORE_BUDGET: usize = 2 << 30;
/// Edits of one field within this time are one undo step.
const UNDO_GROUP: Duration = Duration::from_millis(700);

/// A copied item.
#[derive(Clone)]
pub enum Clip {
    Source(Source),
    Part(Part),
    Probe(Probe),
}

/// The panes of the window that can be shown or hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Project,
    Properties,
    Preview,
}

/// The magnification of one picture, which eases towards its target so that zooming glides.
#[derive(Clone, Copy)]
pub struct PaneZoom {
    /// The magnification shown now, 1 being the picture fitted to its cell.
    pub level: f32,
    /// The magnification being eased towards.
    pub target: f32,
    /// Offset of the picture in its cell, in screen pixels (zero or negative).
    pub pan: eframe::egui::Vec2,
    /// While zooming: the point of the cell the zoom is about, and the canvas pixel that stays under it.
    pub anchor: Option<(eframe::egui::Vec2, eframe::egui::Vec2)>,
}

impl Default for PaneZoom {
    fn default() -> Self {
        Self {
            level: 1.0,
            target: 1.0,
            pan: eframe::egui::Vec2::ZERO,
            anchor: None,
        }
    }
}

/// A zoom asked for outside the pictures.
#[derive(Clone, Copy)]
pub enum ZoomCmd {
    /// Magnify by a factor about the middle of each picture.
    Step(f32),
    /// Back to the whole picture.
    Fit,
}

/// How the window looks: not part of the project, never undone.
pub struct View {
    pub theme: crate::theme::Theme,
    pub show_project: bool,
    pub show_properties: bool,
    /// The pane that was last clicked in: its header is drawn in the accent colour.
    pub active: Pane,
    /// Field above intensity (the original's default) rather than side by side.
    pub stacked: bool,
    /// Follow the newest frame while a run is in progress.
    pub live: bool,
    pub recent: Vec<PathBuf>,
    /// The last run export (field, intensity, still), for "Export last".
    pub last_export: Option<(bool, bool, bool)>,
    pub show_about: bool,
    pub show_manual: bool,
    pub clip: Option<Clip>,
    /// Bytes the frames of a preview run may take in memory.
    pub ram_budget: usize,
    pub warn_ram: bool,
    /// A run that does not fit, waiting for the user's answer.
    pub ram_question: bool,
    /// The rows of the project tree whose folder is folded away.
    pub folded: std::collections::HashSet<&'static str>,
    /// One picture alone in the whole pane (0 field, 1 intensity), or both.
    pub solo: Option<usize>,
    /// Magnification of each picture (0 field, 1 intensity), each on its own.
    pub zoom: [PaneZoom; 2],
    /// A zoom asked for by a button, key or menu, taken up by the preview at its next frame.
    pub zoom_cmd: Option<ZoomCmd>,
}

impl Default for View {
    fn default() -> Self {
        View {
            theme: crate::theme::Theme::Dark,
            show_project: true,
            show_properties: true,
            active: Pane::Project,
            stacked: true,
            live: true,
            recent: Vec::new(),
            last_export: None,
            show_about: false,
            show_manual: false,
            clip: None,
            ram_budget: STORE_BUDGET,
            warn_ram: true,
            ram_question: false,
            folded: Default::default(),
            solo: None,
            zoom: [PaneZoom::default(); 2],
            zoom_cmd: None,
        }
    }
}

pub struct WaveApp {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub sel: Sel,
    pub quality: PreviewQuality,
    /// Choose the preview quality from the memory budget instead of using `quality` as it is.
    pub quality_auto: bool,
    pub auto_rerun: bool,
    pub pixels: Arc<ScenePixels>,
    pub outline: Arc<Vec<u8>>,
    pub outline_reduced: Arc<Vec<u8>>,
    pub spec: Option<Arc<RunSpec>>,
    pub run: Option<SimulationRun>,
    pub run_stale: bool,
    pub luts: [Option<Arc<ColorLut>>; 2],
    pub position: usize,
    pub playing: bool,
    pub last_tick: Instant,
    play_accum: f64,
    pub speed: f64,
    pub looping: bool,
    // engines
    gpu: Option<Arc<GpuContext>>,
    pub use_gpu: bool,
    builder: EngineBuilder,
    // scratch frames
    scratch_gen: u64,
    scratch_cancel: Arc<AtomicBool>,
    scratch_slot: ScratchSlot,
    pub scratch: Option<(usize, Arc<Frame>)>,
    pub scratch_traces: Vec<ProbeTrace>,
    pub computing: bool,
    /// Bumped by every new spec, scene or look: part of the keys that tell the GPU what to upload again.
    pub version: u64,
    pub looks_version: u64,
    pub drag: Option<Drag>,
    /// Items selected besides `sel` (Ctrl/Cmd or Shift click); valid only while `sel` equals `multi_anchor`.
    pub multi: Vec<ItemRef>,
    multi_anchor: Sel,
    /// Items the running drag moves together, and the shift applied to them so far.
    drag_set: Vec<ItemRef>,
    drag_applied: (i32, i32),
    pub scale: f32,
    pub status: String,
    pub log: Vec<String>,
    undo: Vec<String>,
    redo: Vec<String>,
    last_edit: Option<(Sel, String, Instant)>,
    pub examples: Vec<(String, PathBuf)>,
    pub export_progress: Arc<Mutex<Option<(usize, usize, bool)>>>,
    pub export_cancel: Arc<AtomicBool>,
    pub show_log: bool,
    pub view: View,
    pub ctx: eframe::egui::Context,
    pub design: Design,
    /// The blocks saved in the application data folder: name and file text.
    pub library: Vec<(String, String)>,
    /// The settings as last written, to write them again only when they change.
    pub settings_written: String,
    /// Blocks opened for editing, the innermost last.
    pub editing: Vec<Editing>,
    /// Bumped whenever the form must re-read the project (undo, drags, structural edits).
    pub form_version: u64,
    /// A preparation (scene, outline, run spec) asked for and not started: whether the scene is composed again.
    prepare_wanted: Option<bool>,
    prepare_busy: Arc<AtomicBool>,
    prepare_slot: Arc<Mutex<Option<Result<Prepared, String>>>>,
}

/// The original program's examples and the port's own, in the order of their numbers.
fn find_examples() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut v: Vec<(String, PathBuf)> = ["../../../Examples", "../../examples"]
        .iter()
        .filter_map(|dir| std::fs::read_dir(root.join(dir)).ok())
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "wdproj"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().replace('_', " "), p))
        .collect();
    v.sort();
    v
}

impl WaveApp {
    pub fn new(ctx: eframe::egui::Context, gpu: Option<Arc<GpuContext>>) -> Self {
        let use_gpu = gpu.is_some();
        let builder = match &gpu {
            Some(g) => wavedude_gpu::gpu_builder(g.clone()),
            None => cpu_builder(),
        };
        let mut me = WaveApp {
            project: Project::starter(),
            path: None,
            dirty: false,
            sel: Sel::Project,
            quality: PreviewQuality::default(),
            quality_auto: true,
            auto_rerun: false,
            pixels: Arc::new(ScenePixels::blank(1, 1, 255)),
            outline: Arc::new(vec![]),
            outline_reduced: Arc::new(vec![]),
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
            gpu,
            use_gpu,
            builder,
            scratch_gen: 0,
            scratch_cancel: Arc::new(AtomicBool::new(false)),
            scratch_slot: Arc::new(Mutex::new(None)),
            scratch: None,
            scratch_traces: vec![],
            computing: false,
            version: 1,
            looks_version: 1,
            drag: None,
            multi: Vec::new(),
            multi_anchor: Sel::Project,
            drag_set: Vec::new(),
            drag_applied: (0, 0),
            scale: 1.0,
            status: "Ready".into(),
            log: vec![],
            undo: vec![],
            redo: vec![],
            last_edit: None,
            examples: find_examples(),
            export_progress: Arc::new(Mutex::new(None)),
            export_cancel: Arc::new(AtomicBool::new(false)),
            show_log: false,
            view: View::default(),
            ctx,
            design: Design::default(),
            library: Vec::new(),
            settings_written: String::new(),
            editing: Vec::new(),
            form_version: 0,
            prepare_wanted: None,
            prepare_busy: Arc::new(AtomicBool::new(false)),
            prepare_slot: Arc::new(Mutex::new(None)),
        };
        let engine = me.engine_name();
        me.say(format!("Engine: {}", engine));
        me.project.simulation.steps = 1200;
        me.project.normalize();
        me.rebuild();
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

    pub fn engine_name(&self) -> String {
        match (&self.gpu, self.use_gpu) {
            (Some(g), true) => g.describe(),
            _ => format!(
                "CPU ({} threads)",
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(1)
            ),
        }
    }

    pub fn has_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    pub fn set_use_gpu(&mut self, on: bool) {
        let on = on && self.gpu.is_some();
        if on == self.use_gpu {
            return;
        }
        self.use_gpu = on;
        self.builder = match (&self.gpu, on) {
            (Some(g), true) => wavedude_gpu::gpu_builder(g.clone()),
            _ => cpu_builder(),
        };
        let name = self.engine_name();
        self.say(format!("Engine: {}", name));
        self.scratch = None;
        self.new_spec();
    }

    // ------------------------------------------------------------ project plumbing
    pub fn frame_count(&self) -> usize {
        self.spec
            .as_ref()
            .map(|s| s.frame_count())
            .unwrap_or(1)
            .max(1)
    }

    fn lut_for(&self, layer: usize) -> Option<Arc<ColorLut>> {
        let l = if layer == 0 {
            &self.project.display.field
        } else {
            &self.project.display.intensity
        };
        let scheme = self.project.find_scheme(&l.color_scheme)?;
        Some(Arc::new(ColorLut::new(&scheme, l.black_level)))
    }

    pub fn refresh_luts(&mut self) {
        self.luts = [self.lut_for(0), self.lut_for(1)];
        self.looks_version += 1;
    }

    /// Asks for the scene to be composed again and a new run spec made from it (parts, scene and solver edits).
    /// The work is done on a thread of its own and the answer picked up by `tick`: nothing here waits for it, so
    /// editing never freezes the window, and edits that come meanwhile are one more preparation, not one each.
    pub fn rebuild(&mut self) {
        self.project.normalize();
        self.refresh_luts();
        self.request_prepare(true);
    }

    /// Asks for a new run spec from the scene as it is (sources, probes, solver and quality changes).
    pub fn new_spec(&mut self) {
        self.project.normalize();
        self.request_prepare(false);
    }

    /// Stops the run, the frame being computed and playback.
    pub fn stop_work(&mut self) {
        if let Some(r) = &self.run {
            r.stop();
        }
        self.run_stale = true;
        self.scratch_cancel.store(true, Ordering::Relaxed);
        self.scratch_gen += 1;
        self.computing = false;
        self.playing = false;
    }

    fn request_prepare(&mut self, recompose: bool) {
        // nothing of the old project is worth finishing
        self.stop_work();
        self.prepare_wanted = Some(self.prepare_wanted.unwrap_or(false) || recompose);
        self.ctx.request_repaint();
    }

    /// Whether a preparation is waiting or under way.
    pub fn preparing(&self) -> bool {
        !self.design.on && (self.prepare_wanted.is_some() || self.prepare_busy.load(Ordering::Relaxed))
    }

    /// Starts the wanted preparation when none is under way, and takes in a finished one.
    fn pump_prepare(&mut self) {
        let done = self.prepare_slot.lock().unwrap().take();
        match done {
            Some(Ok(p)) => self.apply_prepared(p),
            Some(Err(e)) => self.say(format!("Scene error: {}", e)),
            None => {}
        }
        if self.prepare_busy.load(Ordering::Relaxed) {
            return;
        }
        // the design view computes nothing; what was asked for waits until it is left
        if self.design.on {
            return;
        }
        let Some(recompose) = self.prepare_wanted.take() else {
            return;
        };
        self.prepare_busy.store(true, Ordering::Relaxed);
        let (project, pixels, outline) = (
            self.project.clone(),
            self.pixels.clone(),
            self.outline.clone(),
        );
        let (quality, auto, budget) = (self.quality, self.quality_auto, self.view.ram_budget);
        let (slot, busy, ctx) = (
            self.prepare_slot.clone(),
            self.prepare_busy.clone(),
            self.ctx.clone(),
        );
        std::thread::spawn(move || {
            let result = (|| -> Result<Prepared, String> {
                let t0 = Instant::now();
                let mut marks: Vec<(&str, u128)> = Vec::new();
                let (pixels, outline) = if recompose {
                    let px = compose_scene(&project)?;
                    marks.push(("compose", t0.elapsed().as_millis()));
                    let o = export::scene_outline(&px);
                    marks.push(("outline", t0.elapsed().as_millis()));
                    (Arc::new(px), Arc::new(o))
                } else {
                    (pixels, outline)
                };
                let quality = if auto {
                    pick_quality(&project.flattened(), &pixels, budget)
                } else {
                    quality
                };
                marks.push(("quality", t0.elapsed().as_millis()));
                let spec = Arc::new(RunSpec::create(&project, &pixels, quality));
                marks.push(("spec", t0.elapsed().as_millis()));
                let outline_reduced =
                    Arc::new(if outline.is_empty() || quality.resolution_divisor <= 1 {
                        outline.as_ref().clone()
                    } else {
                        export::reduce_outline(
                            &outline,
                            spec.width,
                            quality.resolution_divisor,
                            spec.out_width,
                            spec.out_height,
                        )
                    });
                marks.push(("reduced", t0.elapsed().as_millis()));
                if std::env::var_os("WAVEDUDE_PACE").is_some() {
                    eprintln!("prepare (cumulative ms): {:?}", marks);
                }
                Ok(Prepared {
                    pixels,
                    outline,
                    spec,
                    outline_reduced,
                })
            })();
            *slot.lock().unwrap() = Some(result);
            busy.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }

    fn apply_prepared(&mut self, p: Prepared) {
        self.pixels = p.pixels;
        self.outline = p.outline;
        self.outline_reduced = p.outline_reduced;
        self.spec = Some(p.spec);
        if let Some(r) = self.run.take() {
            r.stop();
        }
        self.run_stale = true;
        // an edit sends the timeline back to the start: only the first frame is computed, which shows the objects
        self.position = 0;
        self.version += 1;
        self.position = self.position.min(self.frame_count() - 1);
        // while edits keep coming, or a handle is held, only the last preparation is worth a run or a frame
        if self.prepare_wanted.is_some() || self.drag.is_some() {
            return;
        }
        if self.auto_rerun {
            self.start_run();
        }
        self.request_scratch();
    }

    pub fn start_run(&mut self) {
        if let Some(spec) = &self.spec {
            if let Some(r) = self.run.take() {
                r.stop();
            }
            self.run = Some(SimulationRun::start_with(
                (**spec).clone(),
                self.builder.clone(),
            ));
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
        let Some(spec) = self.spec.clone() else {
            return;
        };
        self.scratch_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.scratch_cancel = cancel.clone();
        self.scratch_gen += 1;
        let gen = self.scratch_gen;
        let k = self.position;
        let slot = self.scratch_slot.clone();
        let builder = self.builder.clone();
        let ctx = self.ctx.clone();
        self.computing = true;
        std::thread::spawn(move || {
            if let Some(r) = scratch_frame_with(&spec, k, &cancel, &builder) {
                *slot.lock().unwrap() = Some((gen, r));
                ctx.request_repaint();
            }
        });
    }

    pub fn set_position(&mut self, k: usize) {
        let k = k.min(self.frame_count() - 1);
        self.position = k;
        if self.frame_available(k).is_none() {
            self.request_scratch();
        }
    }

    /// The stored frame for timeline frame k, from the run or the scratch frame.
    pub fn frame_available(&self, k: usize) -> Option<Arc<Frame>> {
        if let (Some(run), Some(spec)) = (&self.run, &self.spec) {
            let d = spec.quality.frame_divisor.max(1);
            if k % d == 0 {
                if let Some(f) = run.frame(k) {
                    return Some(f);
                }
            }
        }
        match &self.scratch {
            Some((sk, f)) if *sk == k => Some(f.clone()),
            _ => None,
        }
    }

    /// The timeline frame the picture on screen really shows: with every second (or fourth) frame stored, a position
    /// between two stored frames shows the one before it, and the probes' graphs must read that same moment.
    pub fn shown_position(&self) -> usize {
        if matches!(&self.scratch, Some((sk, _)) if *sk == self.position) {
            return self.position;
        }
        match &self.spec {
            Some(spec) if self.run.is_some() => {
                let d = spec.quality.frame_divisor.max(1);
                self.position / d * d
            }
            _ => self.position,
        }
    }

    pub fn frame_for_display(&self) -> Option<Arc<Frame>> {
        if let Some(f) = self.frame_available(self.position) {
            return Some(f);
        }
        if let (Some(run), Some(_)) = (&self.run, &self.spec) {
            let mut j = self.position;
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
                let need =
                    self.shown_position() * self.project.simulation.visualize_every.max(1) as usize;
                if t.iter().all(|x| x.series.len() > need || x.shows_profile) {
                    return t;
                }
            }
        }
        self.scratch_traces.clone()
    }

    /// How far the run has stepped, 0 to 1, while one is in progress.
    pub fn progress(&self) -> Option<f32> {
        let (run, spec) = (self.run.as_ref()?, self.spec.as_ref()?);
        run.is_active()
            .then(|| (run.step() as f32 / spec.steps.max(1) as f32).clamp(0.0, 1.0))
    }

    /// Shows one picture alone in the whole pane (0 field, 1 intensity), or both again with `None`. A picture that
    /// is switched off is switched on.
    pub fn set_solo(&mut self, layer: Option<usize>) {
        self.view.solo = layer;
        match layer {
            Some(0) if !self.project.display.field.preview => {
                self.edit(Sel::Display, "FPreview", "true")
            }
            Some(1) if !self.project.display.intensity.preview => {
                self.edit(Sel::Display, "IPreview", "true")
            }
            _ => {}
        }
    }

    /// Magnifies the pictures by `factor` (1 is the picture fitted to its cell); the preview keeps the picture in view.
    pub fn zoom_by(&mut self, factor: f32) {
        self.view.zoom_cmd = Some(ZoomCmd::Step(factor));
    }

    /// Back to the whole pictures.
    pub fn zoom_fit(&mut self) {
        self.view.zoom_cmd = Some(ZoomCmd::Fit);
    }

    /// Whether any picture is magnified.
    pub fn zoomed(&self) -> bool {
        self.view.zoom.iter().any(|z| z.target > 1.001)
    }

    /// Whether a run, a scratch frame or playback is going on.
    pub fn is_busy(&self) -> bool {
        self.playing
            || self.computing
            || self.preparing()
            || self.run.as_ref().map(|r| r.is_active()).unwrap_or(false)
    }

    // ------------------------------------------------------------ timer
    /// Called once per UI pass: collects scratch results, advances playback, schedules repaints.
    pub fn tick(&mut self) {
        self.pump_prepare();
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        let mut busy = false;
        if let Some((gen, res)) = self.scratch_slot.lock().unwrap().take() {
            if gen == self.scratch_gen {
                let k = res.frame.step / self.project.simulation.visualize_every.max(1) as usize;
                self.scratch = Some((k, Arc::new(res.frame)));
                self.scratch_traces = res.traces;
                self.computing = false;
            }
        }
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
                let held = self.run.as_ref().map(|r| r.is_active()).unwrap_or(false)
                    && self.frame_available(k).is_none();
                if !held {
                    self.position = k;
                    if self.frame_available(k).is_none() {
                        self.request_scratch();
                    }
                }
            }
            busy = true;
        }
        if self.run.as_ref().map(|r| r.is_active()).unwrap_or(false)
            || self.computing
            || self.preparing()
        {
            busy = true;
        }
        if let Some((done, total, finished)) = *self.export_progress.lock().unwrap() {
            self.status = if finished {
                format!("Export finished ({} files)", done)
            } else {
                format!("Exporting {}/{}", done, total)
            };
            busy = !finished;
        }
        if busy {
            self.ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    // ------------------------------------------------------------ pictures
    /// Colour table, plane key and outline of a layer for the GPU picture, or None when nothing can be drawn yet.
    pub fn picture_inputs(&self, layer: usize) -> Option<(Arc<Frame>, Arc<ColorLut>, u64, u64)> {
        let frame = self.frame_for_display()?;
        let lut = self.luts[layer].clone()?;
        let key = (Arc::as_ptr(&frame) as usize as u64)
            ^ (frame.step as u64).rotate_left(40)
            ^ self.version.rotate_left(20)
            ^ layer as u64;
        Some((frame, lut, key, self.looks_version))
    }

    // ------------------------------------------------------------ clipboard
    /// Copies the selected source, part or probe into the application's clipboard.
    pub fn copy_selected(&mut self) -> bool {
        let clip = match self.sel {
            Sel::Source(i) => self.project.sources.get(i).cloned().map(Clip::Source),
            Sel::Part(i) => self.project.parts.get(i).cloned().map(Clip::Part),
            Sel::Probe(i) => self.project.probes.get(i).cloned().map(Clip::Probe),
            _ => None,
        };
        let ok = clip.is_some();
        if ok {
            self.view.clip = clip;
            self.say("Copied");
        }
        ok
    }

    pub fn cut_selected(&mut self) {
        if self.copy_selected() {
            self.remove_selected();
        }
    }

    /// Pastes the clipboard behind the current item of its kind (or at the end), under a fresh name.
    pub fn paste(&mut self) {
        self.multi.clear();
        let Some(clip) = self.view.clip.clone() else {
            return;
        };
        self.snapshot();
        match clip {
            Clip::Source(mut s) => {
                s.name = copy_name(
                    &s.name,
                    self.project.sources.iter().map(|x| x.name.as_str()),
                );
                let at = match self.sel {
                    Sel::Source(i) => i + 1,
                    _ => self.project.sources.len(),
                }
                .min(self.project.sources.len());
                self.project.sources.insert(at, s);
                self.sel = Sel::Source(at);
                self.new_spec();
            }
            Clip::Part(mut s) => {
                s.name = copy_name(&s.name, self.project.parts.iter().map(|x| x.name.as_str()));
                let at = match self.sel {
                    Sel::Part(i) => i + 1,
                    _ => self.project.parts.len(),
                }
                .min(self.project.parts.len());
                self.project.parts.insert(at, s);
                self.sel = Sel::Part(at);
                self.rebuild();
            }
            Clip::Probe(mut s) => {
                s.name = copy_name(&s.name, self.project.probes.iter().map(|x| x.name.as_str()));
                let at = match self.sel {
                    Sel::Probe(i) => i + 1,
                    _ => self.project.probes.len(),
                }
                .min(self.project.probes.len());
                self.project.probes.insert(at, s);
                self.sel = Sel::Probe(at);
                self.new_spec();
            }
        }
        self.form_version += 1;
    }

    // ------------------------------------------------------------ memory
    /// Bytes the frames of a run at the current preview quality take.
    pub fn store_need(&self) -> usize {
        let p = &self.project;
        let layers = 1 + usize::from(
            p.display.intensity.preview
                || p.probes
                    .iter()
                    .any(|x| x.active && x.layer == ProbeLayer::Intensity),
        );
        let every = p.simulation.visualize_every.max(1) as usize;
        let frames = (p.simulation.steps.max(1) as usize + every - 1) / every;
        let q = if self.quality_auto {
            pick_quality(p, &self.pixels, self.view.ram_budget)
        } else {
            self.quality
        };
        (frames / q.frame_divisor.max(1)).max(1)
            * layers
            * (self.pixels.width / q.resolution_divisor.max(1)).max(1)
            * (self.pixels.height / q.resolution_divisor.max(1)).max(1)
    }

    // ------------------------------------------------------------ brightness
    /// Fits the brightness of a layer to the frame shown: the 99.5th percentile of |field| or √intensity goes to the
    /// palette's top. The frames hold palette indices, so a saturated frame (more than 0.5 % clipped) can only be
    /// told to be too bright, and its brightness is halved; repeating the command converges.
    pub fn auto_brightness(&mut self, layer: usize) {
        let Some(frame) = self.frame_for_display() else {
            return;
        };
        let (plane, key, current) = if layer == 0 {
            (
                Some(&frame.field),
                "FBrightness",
                self.project.display.field.brightness,
            )
        } else {
            (
                frame.intensity.as_ref(),
                "IBrightness",
                self.project.display.intensity.brightness,
            )
        };
        let Some(plane) = plane else { return };
        let mut hist = [0usize; 256];
        for &v in plane.iter() {
            let level = if layer == 0 {
                (i32::from(v) - 127).unsigned_abs() as usize * 2
            } else {
                usize::from(v)
            };
            hist[level.min(254)] += 1;
        }
        let total: usize = hist.iter().sum();
        if total == 0 {
            return;
        }
        let top = 254usize;
        let clipped = hist[top];
        let new = if clipped * 200 > total {
            current / 2.0
        } else {
            let (mut acc, mut cut) = (0usize, top);
            for (l, &n) in hist.iter().enumerate() {
                acc += n;
                if acc * 1000 >= total * 995 {
                    cut = l;
                    break;
                }
            }
            if cut == 0 {
                self.say("The frame shown is empty: nothing to fit");
                return;
            }
            current * top as f64 / cut as f64
        };
        self.edit(
            Sel::Display,
            key,
            &wavedude_core::model::part::fmt_num(new.clamp(1e-6, 1e6)),
        );
        self.say(format!(
            "Brightness set to {}",
            wavedude_core::model::part::fmt_num(new)
        ));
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
        self.last_edit = None;
    }

    pub fn undo(&mut self) {
        let Some(prev) = self.undo.pop() else { return };
        self.redo.push(self.project.save_string());
        self.restore(&prev);
    }

    pub fn redo(&mut self) {
        let Some(next) = self.redo.pop() else { return };
        self.undo.push(self.project.save_string());
        self.restore(&next);
    }

    pub fn push_undo(&mut self, before: String) {
        self.undo.push(before);
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_edit = None;
        self.dirty = true;
    }

    /// Sets the undo history aside (a block being edited has its own).
    pub fn take_history(&mut self) -> (Vec<String>, Vec<String>) {
        self.last_edit = None;
        (std::mem::take(&mut self.undo), std::mem::take(&mut self.redo))
    }

    pub fn put_history(&mut self, undo: Vec<String>, redo: Vec<String>) {
        (self.undo, self.redo, self.last_edit) = (undo, redo, None);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn restore(&mut self, text: &str) {
        self.multi.clear();
        match Project::load_str(text) {
            Ok(p) => {
                self.project = p;
                self.clamp_selection();
                self.prune_picks();
                self.dirty = true;
                self.form_version += 1;
                self.last_edit = None;
                self.rebuild();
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
            Sel::Instance(i) => i < p.instances.len(),
            Sel::Wire(i) => i < p.wires.len(),
            Sel::Block(i) => i < p.components.len(),
            _ => true,
        };
        if !ok {
            self.sel = Sel::Project;
        }
    }

    // ------------------------------------------------------------ editing
    /// Applies a form value; consecutive edits of one field are one undo step.
    pub fn edit(&mut self, sel: Sel, key: &str, value: &str) {
        let before = self.project.save_string();
        let mut p = self.project.clone();
        if !props::set(&mut p, sel, key, value) {
            return;
        }
        // a grouped item that is placed by its fields takes its group along
        if let Some(r) = sel.item_ref() {
            let anchor = |p: &Project| match r {
                ItemRef::Source(i) => p.sources.get(i).map(|s| (s.x, s.y)),
                ItemRef::Part(i) => p.parts.get(i).map(|s| (s.x, s.y)),
                ItemRef::Probe(i) => p.probes.get(i).map(|s| (s.ax, s.ay)),
            };
            if let (Some(a), Some(b)) = (anchor(&self.project), anchor(&p)) {
                let mates: Vec<ItemRef> = p
                    .group_members(p.group_of(r))
                    .into_iter()
                    .filter(|&m| m != r)
                    .collect();
                if (a != b) && !mates.is_empty() {
                    p.shift_items(&mates, b.0 - a.0, b.1 - a.1);
                }
            }
        }
        let grouped = matches!(&self.last_edit, Some((s, k, t)) if *s == sel && k == key && t.elapsed() < UNDO_GROUP);
        if !grouped {
            self.undo.push(before);
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
        }
        // wires and instances refer to parts and blocks by name
        if key == "Name" {
            match sel {
                Sel::Part(i) => {
                    let (old, new) = (self.project.parts[i].name.clone(), p.parts[i].name.clone());
                    p.rename_in_wires(&old, &new);
                }
                Sel::Instance(i) => {
                    let (old, new) = (self.project.instances[i].name.clone(), p.instances[i].name.clone());
                    p.rename_in_wires(&old, &new);
                }
                _ => {}
            }
        }
        self.redo.clear();
        self.last_edit = Some((sel, key.to_string(), Instant::now()));
        self.project = p;
        self.dirty = true;
        self.form_version += 1;
        self.after_edit(sel, key);
    }

    fn after_edit(&mut self, sel: Sel, key: &str) {
        let rename = key == "Name";
        match sel {
            Sel::Display => {
                if key.ends_with("Scheme")
                    || key.ends_with("BlackLevel")
                    || key.ends_with("Brightness")
                    || key.ends_with("Overlay")
                    || key.ends_with("OverlayGain")
                    || key.ends_with("Preview")
                {
                    if key.ends_with("Brightness") || key.ends_with("Preview") {
                        self.new_spec();
                    }
                    self.refresh_luts();
                    return;
                }
                if key.starts_with("Export")
                    || key.contains("InExport")
                    || key.contains("InPreview")
                    || key == "Fps"
                    || key == "Quality"
                {
                    return;
                }
                self.rebuild();
            }
            Sel::Scheme(_) => self.refresh_luts(),
            Sel::Probe(_) | Sel::Source(_) if !rename => self.new_spec(),
            Sel::Probe(_) | Sel::Source(_) => {}
            Sel::Project if key == "Description" => {}
            _ => self.rebuild(),
        }
    }

    fn centre(&self) -> (i32, i32) {
        (self.project.scene.width / 2, self.project.scene.height / 2)
    }

    pub fn add_source(&mut self) {
        self.snapshot();
        let (x, y) = self.centre();
        let i = self.project.add_source(x, y);
        self.sel = Sel::Source(i);
        self.form_version += 1;
        self.new_spec();
    }

    pub fn add_laser(&mut self) {
        self.snapshot();
        let (x, y) = self.centre();
        let i = self.project.add_laser(x, y);
        self.sel = Sel::Source(i);
        self.form_version += 1;
        self.new_spec();
    }

    /// Snaps the selected absorber onto the nearest end of a fibre or of a ring's bus.
    pub fn attach_selected_absorber(&mut self) {
        let Sel::Part(i) = self.sel else { return };
        self.snapshot();
        if self.project.attach_absorber(i, None) {
            self.form_version += 1;
            self.rebuild();
        } else {
            self.say("There is no fibre or ring to attach to");
        }
    }

    pub fn add_part(&mut self, kind: PartKind) {
        self.snapshot();
        let (x, y) = self.centre();
        let i = self.project.add_part(kind, x, y);
        // an absorber added while a waveguide is selected goes straight onto its far end
        if let Sel::Part(host) = self.sel {
            if kind == PartKind::Absorber {
                self.project.attach_absorber(i, Some(host));
            }
        }
        self.sel = Sel::Part(i);
        self.form_version += 1;
        self.rebuild();
    }

    pub fn add_probe(&mut self, detector: Detector) {
        self.snapshot();
        let (x, y) = self.centre();
        let i = self.project.add_probe(x, y, detector);
        self.sel = Sel::Probe(i);
        self.form_version += 1;
        self.new_spec();
    }

    pub fn add_scheme(&mut self) {
        self.snapshot();
        let names: Vec<String> = self
            .project
            .color_schemes
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let name = next_name("Scheme", names.iter().map(|s| s.as_str()));
        let mut s = wavedude_core::rendering::scheme::shipped_by_name("Default field")
            .unwrap_or_else(|| wavedude_core::rendering::scheme::ColorScheme::new(&name, vec![]));
        s.name = name;
        self.project.color_schemes.push(s);
        self.sel = Sel::Scheme(self.project.color_schemes.len() - 1);
        self.form_version += 1;
    }

    // ------------------------------------------------------------ selection and groups
    /// The selected items: the current one plus those added with Ctrl/Cmd or Shift.
    pub fn selection_items(&self) -> Vec<ItemRef> {
        let mut v: Vec<ItemRef> = self.sel.item_ref().into_iter().collect();
        if self.sel == self.multi_anchor {
            for &r in &self.multi {
                if !v.contains(&r) {
                    v.push(r);
                }
            }
        }
        v
    }

    /// Everything shown as selected: the selection and every member of the groups it touches.
    pub fn highlight_set(&self) -> Vec<ItemRef> {
        self.project.expand_groups(&self.selection_items())
    }

    /// Adds the item to the selection, or takes it out when it is already in (Ctrl/Cmd or Shift click).
    pub fn toggle_selected(&mut self, s: Sel) {
        let Some(r) = s.item_ref() else {
            self.sel = s;
            return;
        };
        let mut items = self.selection_items();
        if let Some(at) = items.iter().position(|&x| x == r) {
            items.remove(at);
        } else {
            items.push(r);
        }
        match items.split_first() {
            None => {
                self.sel = Sel::Project;
                self.multi.clear();
            }
            Some((&first, rest)) => {
                // the current item stays current while it is still selected
                let keep = self
                    .sel
                    .item_ref()
                    .filter(|c| items.contains(c))
                    .unwrap_or(first);
                self.sel = Sel::from_ref(keep);
                self.multi = items.iter().copied().filter(|&x| x != keep).collect();
                let _ = rest;
            }
        }
        self.multi_anchor = self.sel;
        self.form_version += 1;
    }

    /// Joins the selected items into one group: from then on they move and duplicate together.
    pub fn group_selected(&mut self) {
        let items = self.selection_items();
        if self.project.expand_groups(&items).len() < 2 {
            self.say("Select two or more items (Ctrl/Cmd or Shift click) to group them");
            return;
        }
        self.snapshot();
        if let Some(g) = self.project.group_items(&items) {
            let n = self.project.group_members(g).len();
            self.say(format!("Grouped {} items", n));
        }
        self.form_version += 1;
    }

    /// Dissolves the group of the selected items.
    pub fn ungroup_selected(&mut self) {
        let items = self.selection_items();
        if !self.can_ungroup() {
            return;
        }
        self.snapshot();
        let n = self.project.ungroup_items(&items);
        self.say(format!("Ungrouped {} items", n));
        self.form_version += 1;
    }

    pub fn can_group(&self) -> bool {
        self.project.expand_groups(&self.selection_items()).len() >= 2
    }

    pub fn can_ungroup(&self) -> bool {
        self.selection_items()
            .iter()
            .any(|&r| self.project.group_of(r) != 0)
    }

    pub fn duplicate_selected(&mut self) {
        let items = self.selection_items();
        let whole = self.project.expand_groups(&items);
        if whole.len() > 1 {
            // several items or a group: copies of all of them, each group copied as a group of its own
            self.snapshot();
            let new = self.project.duplicate_items(&items);
            if let Some((&first, _)) = new.split_first() {
                self.sel = Sel::from_ref(first);
                self.multi = new.iter().copied().skip(1).collect();
                self.multi_anchor = self.sel;
            }
            self.say(format!("Duplicated {} items", new.len()));
            self.form_version += 1;
            self.rebuild();
            return;
        }
        self.multi.clear();
        self.snapshot();
        match self.sel {
            Sel::Source(i) => {
                if let Some(n) = self.project.duplicate_source(i) {
                    self.sel = Sel::Source(n);
                }
                self.new_spec();
            }
            Sel::Part(i) => {
                if let Some(n) = self.project.duplicate_part(i) {
                    self.sel = Sel::Part(n);
                }
                self.rebuild();
            }
            Sel::Probe(i) => {
                if let Some(n) = self.project.duplicate_probe(i) {
                    self.sel = Sel::Probe(n);
                }
                self.new_spec();
            }
            _ => {}
        }
        self.form_version += 1;
    }

    /// Turns or mirrors the selected optical part about its own position (one undo step).
    pub fn transform_part(&mut self, f: fn(&mut Part)) {
        let Sel::Part(i) = self.sel else { return };
        if i >= self.project.parts.len() {
            return;
        }
        self.snapshot();
        f(&mut self.project.parts[i]);
        self.form_version += 1;
        self.rebuild();
    }

    pub fn remove_selected(&mut self) {
        self.multi.clear();
        match self.sel {
            Sel::Source(i) if i < self.project.sources.len() => {
                self.snapshot();
                self.project.sources.remove(i);
                self.sel = Sel::after_removal(Sel::Source, i, self.project.sources.len());
                self.new_spec();
            }
            Sel::Part(i) if i < self.project.parts.len() => {
                self.snapshot();
                self.project.parts.remove(i);
                self.project.prune_wires();
                self.sel = Sel::after_removal(Sel::Part, i, self.project.parts.len());
                self.rebuild();
            }
            Sel::Probe(i) if i < self.project.probes.len() => {
                self.snapshot();
                self.project.probes.remove(i);
                self.sel = Sel::after_removal(Sel::Probe, i, self.project.probes.len());
                self.new_spec();
            }
            Sel::Instance(i) if i < self.project.instances.len() => {
                self.snapshot();
                self.project.instances.remove(i);
                self.project.prune_wires();
                self.sel = Sel::after_removal(Sel::Instance, i, self.project.instances.len());
                self.rebuild();
            }
            Sel::Wire(i) if i < self.project.wires.len() => {
                self.snapshot();
                self.project.wires.remove(i);
                self.sel = Sel::after_removal(Sel::Wire, i, self.project.wires.len());
                self.rebuild();
            }
            Sel::Block(i) if i < self.project.components.len() => {
                let before = self.project.save_string();
                if self.project.remove_component(i) {
                    self.push_undo(before);
                    self.sel = Sel::Project;
                } else {
                    self.say("This block is in use; remove its instances first");
                }
            }
            Sel::Scheme(i) if i < self.project.color_schemes.len() => {
                self.snapshot();
                self.project.color_schemes.remove(i);
                self.sel = Sel::Project;
                self.refresh_luts();
            }
            _ => {}
        }
        self.form_version += 1;
    }

    /// Moves the selected item one place up (-1) or down (+1) in its list.
    pub fn move_selected(&mut self, d: i32) {
        self.multi.clear();
        fn mv<T>(v: &mut [T], i: usize, d: i32) -> Option<usize> {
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
                self.new_spec();
            }
            Sel::Part(i) => {
                if let Some(j) = mv(&mut self.project.parts, i, d) {
                    self.sel = Sel::Part(j);
                }
                self.rebuild();
            }
            Sel::Probe(i) => {
                if let Some(j) = mv(&mut self.project.probes, i, d) {
                    self.sel = Sel::Probe(j);
                }
                self.new_spec();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ handle dragging
    pub fn begin_drag(&mut self, what: DragWhat, mouse: (f32, f32)) {
        // Ctrl/Cmd or Shift on a handle edits the selection instead of starting a drag.
        let mods = self.ctx.input(|i| i.modifiers);
        let target = match what {
            DragWhat::Source(i) => Some(Sel::Source(i)),
            DragWhat::Part(i) => Some(Sel::Part(i)),
            DragWhat::ProbeA(i) => Some(Sel::Probe(i)),
            _ => None,
        };
        if (mods.command || mods.shift) && target.is_some() {
            self.toggle_selected(target.unwrap());
            self.drag = None;
            return;
        }
        // a handle of something selected, or of a group, takes the whole selection and its groups along
        let grabbed = target.and_then(Sel::item_ref);
        let selected = self.selection_items();
        self.drag_set = match grabbed {
            Some(r) if selected.contains(&r) => self.project.expand_groups(&selected),
            Some(r) => self.project.expand_groups(&[r]),
            None => Vec::new(),
        };
        self.drag_applied = (0, 0);
        let p = &self.project;
        let (start, sel) = match what {
            DragWhat::Source(i) => (p.sources.get(i).map(|s| (s.x, s.y)), Sel::Source(i)),
            DragWhat::Part(i) => (p.parts.get(i).map(|s| (s.x, s.y)), Sel::Part(i)),
            DragWhat::ProbeA(i) => (p.probes.get(i).map(|s| (s.ax, s.ay)), Sel::Probe(i)),
            DragWhat::ProbeB(i) => (p.probes.get(i).map(|s| (s.bx, s.by)), Sel::Probe(i)),
            DragWhat::LaserAim(i) => (p.sources.get(i).map(|s| (s.x, s.y)), Sel::Source(i)),
            DragWhat::Vertex(i, role, k) => {
                let at = p
                    .parts
                    .get(i)
                    .and_then(|part| crate::vertices::world_of(part, role, k));
                (
                    at.map(|(x, y)| (x.round() as i32, y.round() as i32)),
                    Sel::Part(i),
                )
            }
        };
        let start_f = match what {
            DragWhat::LaserAim(i) => p.sources.get(i).and_then(|s| s.laser.as_ref().map(|l| {
                let (dx, dy) = l.direction();
                (f64::from(s.x) + dx * LASER_ARROW, f64::from(s.y) + dy * LASER_ARROW)
            })),
            DragWhat::Vertex(i, role, k) => p
                .parts
                .get(i)
                .and_then(|part| crate::vertices::world_of(part, role, k)),
            _ => None,
        };
        let kept = grabbed.is_some_and(|r| selected.contains(&r));
        self.sel = sel;
        if kept {
            self.multi = selected
                .iter()
                .copied()
                .filter(|r| Some(*r) != sel.item_ref())
                .collect();
        } else {
            self.multi.clear();
        }
        self.multi_anchor = sel;
        if let Some(start) = start {
            self.snapshot();
            let start_f = start_f.unwrap_or((f64::from(start.0), f64::from(start.1)));
            self.drag = Some(Drag {
                what,
                mouse,
                start,
                start_f,
                moved: false,
            });
        }
    }

    pub fn drag_to(&mut self, mouse: (f32, f32)) {
        let Some(mut d) = self.drag else { return };
        let s = self.scale.max(0.01);
        let dx = ((mouse.0 - d.mouse.0) / s).round() as i32;
        let dy = ((mouse.1 - d.mouse.1) / s).round() as i32;
        if self.drag_set.len() > 1
            && matches!(
                d.what,
                DragWhat::Source(_) | DragWhat::Part(_) | DragWhat::ProbeA(_)
            )
        {
            // the whole formation moves by one shift, limited so that none of it leaves the canvas
            let set = self.drag_set.clone();
            let (ax, ay) =
                self.project
                    .shift_items(&set, dx - self.drag_applied.0, dy - self.drag_applied.1);
            self.drag_applied = (self.drag_applied.0 + ax, self.drag_applied.1 + ay);
            d.moved |= self.drag_applied != (0, 0);
            self.drag = Some(d);
            self.form_version += 1;
            if d.moved && set.iter().any(|r| matches!(r, ItemRef::Part(_))) {
                self.rebuild();
            }
            return;
        }
        let (w, h) = (self.project.scene.width, self.project.scene.height);
        let (nx, ny) = (
            (d.start.0 + dx).clamp(0, w - 1),
            (d.start.1 + dy).clamp(0, h - 1),
        );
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
            DragWhat::LaserAim(i) => {
                let u = d.start_f.0 + f64::from(mouse.0 - d.mouse.0) / f64::from(s);
                let v = d.start_f.1 + f64::from(mouse.1 - d.mouse.1) / f64::from(s);
                if let Some(src) = self.project.sources.get_mut(i) {
                    let (x, y) = (f64::from(src.x), f64::from(src.y));
                    if let Some(l) = &mut src.laser {
                        l.angle = (v - y).atan2(u - x).to_degrees().round();
                    }
                }
                d.moved |= mouse != d.mouse;
            }
            DragWhat::Vertex(i, role, k) => {
                let target = (
                    d.start_f.0 + f64::from(mouse.0 - d.mouse.0) / f64::from(s),
                    d.start_f.1 + f64::from(mouse.1 - d.mouse.1) / f64::from(s),
                );
                if let Some(part) = self.project.parts.get_mut(i) {
                    crate::vertices::drag(part, role, k, target);
                }
                d.moved |= mouse != d.mouse;
            }
        }
        d.moved |= !matches!(d.what, DragWhat::LaserAim(_)) && (nx, ny) != d.start;
        let part_changed = matches!(d.what, DragWhat::Part(_) | DragWhat::Vertex(..)) && d.moved;
        self.drag = Some(d);
        self.form_version += 1;
        if part_changed {
            self.rebuild();
        }
    }

    pub fn end_drag(&mut self) {
        if self.drag.take().is_some_and(|d| d.moved) {
            self.form_version += 1;
            if self.drag_set.len() > 1 {
                if self.drag_set.iter().any(|r| matches!(r, ItemRef::Part(_))) {
                    self.rebuild();
                } else {
                    self.new_spec();
                }
                self.drag_set.clear();
                return;
            }
            match self.sel {
                Sel::Part(_) => self.rebuild(),
                _ => self.new_spec(),
            }
        }
    }

    // ------------------------------------------------------------ files
    pub fn new_project(&mut self) {
        self.load_project(Project::starter(), None);
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.editing.clear();
        self.design.picks.clear();
        self.multi.clear();
        self.project = p;
        self.path = path;
        self.dirty = false;
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.sel = Sel::Project;
        self.position = 0;
        self.scratch = None;
        self.form_version += 1;
        self.rebuild();
    }

    pub fn open_path(&mut self, path: &Path, as_example: bool) {
        match Project::load(path) {
            Ok(p) => {
                self.say(format!("Opened {}", path.display()));
                if !as_example {
                    self.remember(path);
                }
                self.load_project(
                    p,
                    if as_example {
                        None
                    } else {
                        Some(path.to_path_buf())
                    },
                );
            }
            Err(e) => self.say(format!("Could not open {}: {}", path.display(), e)),
        }
    }

    fn remember(&mut self, path: &Path) {
        self.view.recent.retain(|p| p != path);
        self.view.recent.insert(0, path.to_path_buf());
        self.view.recent.truncate(10);
    }

    pub fn save_to(&mut self, path: PathBuf) {
        // a block open for editing is written back first
        while !self.editing.is_empty() {
            self.finish_block();
        }
        match self.project.save(&path) {
            Ok(()) => {
                self.say(format!("Saved {}", path.display()));
                self.remember(&path);
                self.path = Some(path);
                self.dirty = false;
            }
            Err(e) => self.say(format!("Save failed: {}", e)),
        }
    }

    // ------------------------------------------------------------ export
    fn export_dir(&self) -> (PathBuf, String) {
        let base = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "export".into());
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| home().join("WaveDudeNext"));
        (dir.join(format!("{}_frames", base)), base)
    }

    pub fn export_sequence(&mut self, field: bool, intensity: bool, still: bool) {
        let (folder, base_name) = self.export_dir();
        let p = self.project.clone();
        let from = if still {
            self.position
        } else {
            p.display.export_from.max(0) as usize
        };
        let to = if still {
            self.position
        } else {
            p.display.export_to.max(0) as usize
        };
        let opts = ExportOptions {
            field,
            intensity,
            from_frame: from,
            to_frame: if still { to.max(1) } else { to },
            outline: true,
            folder: folder.clone(),
            base_name,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.export_cancel = cancel.clone();
        let progress = self.export_progress.clone();
        *progress.lock().unwrap() = Some((0, 1, false));
        self.say(format!("Exporting to {}", folder.display()));
        let builder = self.builder.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let pr = progress.clone();
            let c2 = ctx.clone();
            let r = export::export_png_sequence_with(
                &p,
                &opts,
                &move |d, t| {
                    *pr.lock().unwrap() = Some((d, t, false));
                    c2.request_repaint();
                },
                &cancel,
                &builder,
            );
            *progress.lock().unwrap() = Some(match r {
                Ok(n) => (n, n, true),
                Err(_) => (0, 0, true),
            });
            ctx.request_repaint();
        });
    }

    pub fn export_probe_csv(&mut self) {
        let Sel::Probe(i) = self.sel else { return };
        let name = self
            .project
            .probes
            .get(i)
            .map(|p| p.name.clone())
            .unwrap_or_default();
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
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Sel {
    /// The selection after item `i` of a list that now has `len` items was removed.
    pub fn after_removal(make: fn(usize) -> Sel, i: usize, len: usize) -> Sel {
        if len == 0 {
            Sel::Project
        } else {
            make(i.min(len - 1))
        }
    }
}

/// The preview quality that fits the frames of a run into `budget` bytes of memory.
fn pick_quality(p: &Project, pixels: &ScenePixels, budget: usize) -> PreviewQuality {
    let layers = 1 + usize::from(
        p.display.intensity.preview
            || p.probes
                .iter()
                .any(|x| x.active && x.layer == ProbeLayer::Intensity),
    );
    let every = p.simulation.visualize_every.max(1) as usize;
    let frames = (p.simulation.steps.max(1) as usize + every - 1) / every;
    PreviewQuality::fitting(frames, pixels.width, pixels.height, layers, budget)
}

/// What a preparation thread hands back.
struct Prepared {
    pixels: Arc<ScenePixels>,
    outline: Arc<Vec<u8>>,
    outline_reduced: Arc<Vec<u8>>,
    spec: Arc<RunSpec>,
}
