//! Runs: scene composition, the run specification, the frame store and the stepping loop.

use crate::engine::*;
use crate::model::*;
use crate::paint::{paint_parts, WaveContext};
use crate::probes::{ProbeCollector, ProbeTrace};
use crate::rendering::{field_index, intensity_index};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

// ---------------------------------------------------------------- scene composition

/// Decodes a PNG into BGRA scene pixels.
pub fn decode_png(bytes: &[u8]) -> Result<ScenePixels, String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let mut bgra = vec![255u8; w * h * 4];
    let src = &buf[..info.buffer_size()];
    let ch = info.color_type.samples();
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let step = if wide { 2 } else { 1 };
    for i in 0..w * h {
        let px = |c: usize| src[(i * ch + c) * step];
        let (r, g, b, a) = match info.color_type {
            png::ColorType::Grayscale => (px(0), px(0), px(0), 255),
            png::ColorType::GrayscaleAlpha => (px(0), px(0), px(0), px(1)),
            png::ColorType::Rgb => (px(0), px(1), px(2), 255),
            png::ColorType::Rgba => (px(0), px(1), px(2), px(3)),
            png::ColorType::Indexed => (px(0), px(0), px(0), 255),
        };
        bgra[i * 4..i * 4 + 4].copy_from_slice(&[b, g, r, a]);
    }
    Ok(ScenePixels { width: w, height: h, bgra })
}

/// The scene the engine sees: the image (or a blank canvas) with the enabled parts painted in.
pub fn compose_scene(p: &Project) -> Result<ScenePixels, String> {
    let ctx = WaveContext { wave_speed: p.simulation.wave_speed, source_frequency_scale: p.simulation.source_frequency_scale };
    let bytes = if p.scene.mode == SceneMode::Image {
        if !p.scene.image_data.is_empty() {
            Some(p.scene.image_data.clone())
        } else if !p.scene.image_path.is_empty() {
            std::fs::read(&p.scene.image_path).ok()
        } else {
            None
        }
    } else {
        None
    };
    let mut pixels = match bytes {
        Some(b) => decode_png(&b)?,
        None => {
            let red = (p.scene.refractive_index * 100.0).round().clamp(0.0, 255.0) as u8;
            ScenePixels::blank(p.scene.width as usize, p.scene.height as usize, red)
        }
    };
    paint_parts(&mut pixels, p.scene.refractive_index, &p.parts, &ctx);
    Ok(pixels)
}

// ---------------------------------------------------------------- quality and spec

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewQuality {
    /// 1, 2 or 4: the stored frames have this many times fewer pixels per side.
    pub resolution_divisor: usize,
    /// 1, 2 or 4: only every n-th frame is stored.
    pub frame_divisor: usize,
}

impl Default for PreviewQuality {
    fn default() -> Self {
        PreviewQuality { resolution_divisor: 1, frame_divisor: 1 }
    }
}

impl PreviewQuality {
    /// The mildest quality whose frames fit `budget` bytes.
    pub fn fitting(frames: usize, w: usize, h: usize, layers: usize, budget: usize) -> PreviewQuality {
        for (r, f) in [(1, 1), (1, 2), (2, 1), (2, 2), (2, 4), (4, 2), (4, 4)] {
            let q = PreviewQuality { resolution_divisor: r, frame_divisor: f };
            let n = (frames + f - 1) / f;
            if n * layers * (w / r).max(1) * (h / r).max(1) <= budget {
                return q;
            }
        }
        PreviewQuality { resolution_divisor: 4, frame_divisor: 4 }
    }
}

#[derive(Clone)]
pub struct RunSpec {
    pub width: usize,
    pub height: usize,
    pub out_width: usize,
    pub out_height: usize,
    pub steps: usize,
    pub every: usize,
    pub quality: PreviewQuality,
    pub scene: SceneData,
    pub emitters: Vec<Emitter>,
    pub options: EngineOptions,
    pub probes: Vec<Probe>,
    pub seed: i32,
    pub field_brightness: f64,
    pub intensity_brightness: f64,
    pub track_intensity: bool,
}

impl RunSpec {
    pub fn create(p: &Project, pixels: &ScenePixels, quality: PreviewQuality) -> RunSpec {
        let mut scene = SceneData::new(
            pixels,
            &SceneSettings { rim: p.scene.rim(), damping_edge: p.scene.damping_edge, edges: p.scene.edges },
        );
        scene.image_scale = p.scene.image_source_scale;
        if !p.scene.image_sources {
            scene.clear_image_sources();
        }
        let track = p.display.intensity.preview
            || p.probes.iter().any(|pr| pr.active && (pr.layer == ProbeLayer::Intensity || pr.measurement != Measurement::Amplitude));
        let d = quality.resolution_divisor.max(1);
        RunSpec {
            width: pixels.width,
            height: pixels.height,
            out_width: (pixels.width / d).max(1),
            out_height: (pixels.height / d).max(1),
            steps: p.simulation.steps as usize,
            every: p.simulation.visualize_every as usize,
            quality,
            scene,
            emitters: emitters_from_project(p),
            options: EngineOptions {
                fourth_order: p.simulation.fourth_order_laplacian,
                time_decay: p.simulation.time_decay,
                intensity_scale: p.simulation.intensity_scale,
                source_frequency_scale: p.simulation.source_frequency_scale,
            },
            probes: p.probes.clone(),
            seed: p.seed,
            field_brightness: p.display.field.brightness,
            intensity_brightness: p.display.intensity.brightness,
            track_intensity: track,
        }
    }

    /// Number of timeline frames (frame k is the state after step k × every).
    pub fn frame_count(&self) -> usize {
        (self.steps + self.every - 1) / self.every
    }
    /// Number of frames kept in the store.
    pub fn stored_frames(&self) -> usize {
        let f = self.quality.frame_divisor.max(1);
        (self.frame_count() + f - 1) / f
    }
    pub fn layers(&self) -> usize {
        if self.track_intensity {
            2
        } else {
            1
        }
    }
    pub fn store_bytes(&self) -> usize {
        self.stored_frames() * self.layers() * self.out_width * self.out_height
    }
    pub fn build_engine(&self) -> WaveSimulator {
        WaveSimulator::new(self.scene.clone(), self.options, self.emitters.clone())
    }
}

// ---------------------------------------------------------------- frames

/// One captured frame: palette indices of the field and (when tracked) the intensity.
#[derive(Clone, Debug)]
pub struct Frame {
    pub step: usize,
    pub field: Vec<u8>,
    pub intensity: Option<Vec<u8>>,
}

/// Captures the engine's state at the store's resolution.
pub fn capture(spec: &RunSpec, sim: &WaveSimulator, step: usize) -> Frame {
    let (w, h) = (spec.width, spec.height);
    let (ow, oh) = (spec.out_width, spec.out_height);
    let d = spec.quality.resolution_divisor.max(1);
    let mut f = vec![0.0f32; w * h];
    sim.copy_field(&mut f);
    let mut field = vec![0u8; ow * oh];
    let fb = spec.field_brightness;
    reduce(&f, w, d, ow, &mut field, |v| field_index(v, fb));
    let intensity = if spec.track_intensity {
        let mut i = vec![0.0f32; w * h];
        sim.copy_intensity(&mut i);
        let mut out = vec![0u8; ow * oh];
        let ib = spec.intensity_brightness;
        reduce(&i, w, d, ow, &mut out, |v| intensity_index(v, ib));
        Some(out)
    } else {
        None
    };
    Frame { step, field, intensity }
}

fn reduce(src: &[f32], w: usize, d: usize, ow: usize, out: &mut [u8], index: impl Fn(f32) -> u8 + Sync) {
    out.par_chunks_mut(ow).enumerate().for_each(|(oy, row)| {
        for (ox, o) in row.iter_mut().enumerate() {
            let v = if d == 1 {
                src[oy * w + ox]
            } else {
                let mut s = 0.0;
                for dy in 0..d {
                    let base = (oy * d + dy) * w + ox * d;
                    for dx in 0..d {
                        s += src[base + dx];
                    }
                }
                s / (d * d) as f32
            };
            *o = index(v);
        }
    });
}

// ---------------------------------------------------------------- the run

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Paused,
    Completed,
    Stopped,
}

struct Shared {
    spec: RunSpec,
    frames: Mutex<Vec<Arc<Frame>>>,
    traces: Mutex<Vec<ProbeTrace>>,
    step: AtomicU64,
    state: Mutex<RunState>,
    pause: AtomicBool,
    stop: AtomicBool,
}

/// A simulation running on its own thread. Frames and traces can be read while it runs.
pub struct SimulationRun {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl SimulationRun {
    pub fn start(spec: RunSpec) -> SimulationRun {
        let shared = Arc::new(Shared {
            spec,
            frames: Mutex::new(Vec::new()),
            traces: Mutex::new(Vec::new()),
            step: AtomicU64::new(0),
            state: Mutex::new(RunState::Running),
            pause: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        });
        let s = shared.clone();
        let handle = std::thread::Builder::new().name("wavedude-run".into()).spawn(move || run_loop(s)).ok();
        SimulationRun { shared, handle }
    }

    pub fn spec(&self) -> &RunSpec {
        &self.shared.spec
    }
    pub fn state(&self) -> RunState {
        *self.shared.state.lock().unwrap()
    }
    pub fn is_active(&self) -> bool {
        matches!(self.state(), RunState::Running | RunState::Paused)
    }
    pub fn step(&self) -> usize {
        self.shared.step.load(Ordering::Relaxed) as usize
    }
    pub fn pause(&self) {
        self.shared.pause.store(true, Ordering::SeqCst);
    }
    pub fn resume(&self) {
        self.shared.pause.store(false, Ordering::SeqCst);
    }
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
    /// Number of frames in the store so far.
    pub fn stored(&self) -> usize {
        self.shared.frames.lock().unwrap().len()
    }
    /// Frame `k` of the timeline (0-based), or the nearest stored one at or before it.
    pub fn frame(&self, k: usize) -> Option<Arc<Frame>> {
        let f = self.shared.spec.quality.frame_divisor.max(1);
        let frames = self.shared.frames.lock().unwrap();
        let i = (k / f).min(frames.len().checked_sub(1)?);
        frames.get(i).cloned()
    }
    pub fn traces(&self) -> Vec<ProbeTrace> {
        self.shared.traces.lock().unwrap().clone()
    }
    pub fn wait(&mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SimulationRun {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_loop(s: Arc<Shared>) {
    let spec = &s.spec;
    let mut sim = spec.build_engine();
    let mut collector = ProbeCollector::new(&spec.probes, spec.width, spec.height, spec.steps, spec.every, spec.seed);
    let stride = spec.every * spec.quality.frame_divisor.max(1);
    let mut last_publish = std::time::Instant::now();
    let mut stopped = false;
    for i in 0..spec.steps {
        while s.pause.load(Ordering::SeqCst) && !s.stop.load(Ordering::SeqCst) {
            *s.state.lock().unwrap() = RunState::Paused;
            *s.traces.lock().unwrap() = collector.traces();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if s.stop.load(Ordering::SeqCst) {
            stopped = true;
            break;
        }
        *s.state.lock().unwrap() = RunState::Running;
        sim.step();
        collector.sample(&sim, i as u64);
        if i % stride == 0 {
            let f = capture(spec, &sim, i);
            s.frames.lock().unwrap().push(Arc::new(f));
        }
        s.step.store(i as u64 + 1, Ordering::Relaxed);
        if last_publish.elapsed().as_millis() >= 100 {
            *s.traces.lock().unwrap() = collector.traces();
            last_publish = std::time::Instant::now();
        }
    }
    *s.traces.lock().unwrap() = collector.traces();
    *s.state.lock().unwrap() = if stopped { RunState::Stopped } else { RunState::Completed };
}

// ---------------------------------------------------------------- scratch frames

pub struct ScratchResult {
    pub frame: Frame,
    pub traces: Vec<ProbeTrace>,
}

/// Computes timeline frame `k` of the project as it is now, from step 0, probes sampled.
/// `cancel` is polled between steps; None is returned when it was set.
pub fn scratch_frame(spec: &RunSpec, k: usize, cancel: &AtomicBool) -> Option<ScratchResult> {
    let target = (k * spec.every).min(spec.steps.saturating_sub(1));
    let mut sim = spec.build_engine();
    let mut collector = ProbeCollector::new(&spec.probes, spec.width, spec.height, target + 1, spec.every, spec.seed);
    for i in 0..=target {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        sim.step();
        collector.sample(&sim, i as u64);
    }
    Some(ScratchResult { frame: capture(spec, &sim, target), traces: collector.into_traces() })
}
