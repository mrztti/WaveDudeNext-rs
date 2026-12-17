use crate::context::GpuContext;
use crate::tables::SceneTables;
use bytemuck::{Pod, Zeroable};
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use wavedude_core::engine::*;
use wavedude_core::model::EdgeMode;
use wgpu::util::DeviceExt;

/// Steps queued on the host before they are encoded and submitted together.
const BATCH: usize = 64;
/// Upper bound of the probe history kept on the card between two readbacks.
const HISTORY_BYTES: u64 = 16 << 20;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    stride: u32,
    rows: u32,
    gw: u32,
    gh: u32,
    mult: f32,
    alpha: f32,
    beta: f32,
    opacity: f32,
    blend: f32,
    int_scale: f32,
    canvas_w: u32,
    canvas_h: u32,
    origin: u32,
    n_src_cells: u32,
    n_ring: u32,
    d_off: u32,
    n_probe: u32,
    hist_words: u32,
    pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Cap {
    divisor: u32,
    out_w: u32,
    out_h: u32,
    field_b: f32,
    int_b: f32,
    int_off: u32,
    pad: [u32; 2],
}

/// What the context caches per stencil and tracking choice.
pub(crate) struct Kernels {
    pub bgl: wgpu::BindGroupLayout,
    pub kerr_bgl: wgpu::BindGroupLayout,
    pub pipes: Arc<Pipelines>,
}

pub(crate) struct Pipelines {
    step_mid: wgpu::ComputePipeline,
    step_last: wgpu::ComputePipeline,
    kerr_mid: wgpu::ComputePipeline,
    kerr_last: wgpu::ComputePipeline,
    edges: wgpu::ComputePipeline,
    sources: wgpu::ComputePipeline,
    probe: wgpu::ComputePipeline,
    cap_field: wgpu::ComputePipeline,
    cap_intensity: wgpu::ComputePipeline,
    dump: wgpu::ComputePipeline,
}

/// The wave engine on a wgpu device. Sources are evaluated on the host in double precision (as the CPU engine
/// does) and blended in on the card; everything else, including captures and probe sampling, stays on the card.
pub struct GpuEngine {
    ctx: Arc<GpuContext>,
    scene_w: usize,
    scene_h: usize,
    open: bool,
    sub: u32,
    track: bool,
    params: Params,
    cap_buf: wgpu::Buffer,
    bgl: wgpu::BindGroupLayout,
    pipes: Arc<Pipelines>,
    // fixed buffers
    fields: [wgpu::Buffer; 2],
    s1: wgpu::Buffer,
    s2: wgpu::Buffer,
    buffers_static: Vec<wgpu::Buffer>,
    params_buf: wgpu::Buffer,
    drives: wgpu::Buffer,
    out: wgpu::Buffer,
    out_staging: wgpu::Buffer,
    staging_pool: Arc<Mutex<Vec<wgpu::Buffer>>>,
    out_words: u64,
    // probes
    probes: wgpu::Buffer,
    history: wgpu::Buffer,
    hist_staging: wgpu::Buffer,
    hist_stride: u64,
    hist_slots: usize,
    n_probe: usize,
    bgs: [wgpu::BindGroup; 2],
    /// Present for a nonlinear scene: its buffers' bind group and the index changes to clear on reset.
    kerr: Option<(wgpu::BindGroup, wgpu::Buffer)>,
    // host state
    driver: SourceDriver,
    n_cells: u32,
    cur: usize,
    step_no: u64,
    drive_stride: u64,
    drive_batch: Vec<f32>,
    pending: usize,
    pending_hist: Vec<u32>,
    hist_count: usize,
    host_field: Vec<f32>,
    host_intensity: Vec<f32>,
    host_steps: usize,
    alpha: f32,
}

fn storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn init(device: &wgpu::Device, label: &str, data: &[u8]) -> wgpu::Buffer {
    let mut padded = data.to_vec();
    if padded.len() < 16 {
        padded.resize(16, 0);
    }
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &padded,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

fn uniform(device: &wgpu::Device, label: &str, data: &[u8]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: data,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

fn whole(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: 0, size: None })
}

fn sized(b: &wgpu::Buffer, size: u64) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: 0, size: NonZeroU64::new(size) })
}

fn layout_entry(binding: u32, ty: wgpu::BufferBindingType, dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: dynamic, min_binding_size: None },
        count: None,
    }
}

impl GpuEngine {
    pub fn new(
        ctx: Arc<GpuContext>,
        scene: &SceneData,
        opts: EngineOptions,
        mut emitters: Vec<Emitter>,
        track: bool,
    ) -> Result<GpuEngine, String> {
        let device = &ctx.device;
        let (w, h) = (scene.width, scene.height);
        emitters.retain(|e| e.x < w && e.y < h);
        let sub = sub_steps(scene.max_c2(), opts.fourth_order);
        let tables = SceneTables::new(scene, sub)?;
        let driver = SourceDriver::new(scene, emitters.clone(), opts.source_frequency_scale);
        let table = SourceTable::build(scene, &emitters);
        let alpha = intensity_retention(opts.time_decay, lowest_source_level(driver.levels_used(), driver.emitters()));
        let limits = device.limits();
        let align = limits.min_storage_buffer_offset_alignment as u64;
        let (stride, rows) = (scene.stride, scene.rows);
        let n = (stride * rows) as u64 * 4;
        if n > limits.max_storage_buffer_binding_size as u64 {
            return Err("the grid is larger than a storage binding".into());
        }

        let fields = [storage(device, "u0", n), storage(device, "u1", n)];
        let s1 = storage(device, "s1", n);
        let s2 = storage(device, "s2", n);
        let c2_buf = init(device, "c2idx", bytemuck::cast_slice(&tables.c2_index));
        let d_buf = init(device, "didx", bytemuck::cast_slice(&tables.damp_index));
        let tab_buf = init(device, "tabs", bytemuck::cast_slice(&tables.tables));
        let cells_buf = init(device, "src_cells", bytemuck::cast_slice(&table.cells));
        let starts_buf = init(device, "src_starts", bytemuck::cast_slice(&table.starts));
        let entries_buf = init(device, "src_entries", bytemuck::cast_slice(&table.entries));

        let drive_len = driver.len();
        let drive_stride = ((drive_len * 4) as u64).next_multiple_of(align);
        let drives = storage(device, "drives", drive_stride * BATCH as u64);

        let ring = 2 * (stride) + 2 * (rows - 2);
        let params = Params {
            stride: stride as u32,
            rows: rows as u32,
            gw: (stride - 2) as u32,
            gh: (rows - 2) as u32,
            mult: sub_step_mult(sub),
            alpha,
            beta: 1.0 - alpha,
            opacity: SOURCE_OPACITY,
            blend: 1.0 - SOURCE_OPACITY,
            int_scale: opts.intensity_scale as f32,
            canvas_w: w as u32,
            canvas_h: h as u32,
            origin: scene.index(0, 0) as u32,
            n_src_cells: table.cells.len() as u32,
            n_ring: ring as u32,
            d_off: tables.damp_offset,
            n_probe: 0,
            hist_words: 0,
            pad: [0; 2],
        };
        let params_buf = uniform(device, "params", bytemuck::bytes_of(&params));
        let cap = Cap { divisor: 1, out_w: 0, out_h: 0, field_b: 1.0, int_b: 1.0, int_off: 0, pad: [0; 2] };
        let cap_buf = uniform(device, "cap", bytemuck::bytes_of(&cap));

        let plane_words = (w * h) as u64;
        let out_words = (plane_words * 2).max(16);
        let out = storage(device, "out", out_words * 4);
        let out_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("out_staging"),
            size: out_words * 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let kernels = ctx.kernels(opts.fourth_order, track, Self::build_kernels);
        let (bgl, pipes) = (kernels.bgl.clone(), kernels.pipes.clone());
        let kerr = (!scene.kerr.is_empty()).then(|| {
            let params: Vec<[f32; 2]> = scene.kerr.iter().map(|k| [k[0], kerr_retention(k[1], sub)]).collect();
            let params = init(device, "kerr", bytemuck::cast_slice(&params));
            let shift = storage(device, "index_shift", 2 * n);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("kerr"),
                layout: &kernels.kerr_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: whole(&params) },
                    wgpu::BindGroupEntry { binding: 1, resource: whole(&shift) },
                ],
            });
            (group, shift)
        });
        let buffers_static = vec![c2_buf, d_buf, tab_buf, cells_buf, starts_buf, entries_buf];

        let mut e = GpuEngine {
            ctx: ctx.clone(),
            scene_w: w,
            scene_h: h,
            open: scene.edges == EdgeMode::Open,
            sub,
            track,
            params,
            cap_buf,
            bgl,
            pipes,
            fields,
            s1,
            s2,
            buffers_static,
            params_buf,
            drives,
            out,
            out_staging,
            staging_pool: Arc::new(Mutex::new(Vec::new())),
            out_words,
            probes: init(device, "probes", &[]),
            history: storage(device, "history", align.max(16)),
            hist_staging: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hist_staging"),
                size: align.max(16),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            hist_stride: align.max(16),
            hist_slots: 1,
            n_probe: 0,
            bgs: [Self::dummy_bg(device), Self::dummy_bg(device)],
            kerr,
            driver,
            n_cells: table.cells.len() as u32,
            cur: 0,
            step_no: 0,
            drive_stride,
            drive_batch: vec![0.0; (drive_stride as usize / 4) * BATCH],
            pending: 0,
            pending_hist: Vec::with_capacity(BATCH),
            hist_count: 0,
            host_field: Vec::new(),
            host_intensity: Vec::new(),
            host_steps: 0,
            alpha,
        };
        e.rebuild_bind_groups();
        let _ = &e.alpha;
        Ok(e)
    }

    fn dummy_bg(device: &wgpu::Device) -> wgpu::BindGroup {
        let l = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[] });
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &l, entries: &[] })
    }

    /// The bind-group layout and the compiled pipelines for one stencil and tracking choice. Compiling them
    /// costs tens of milliseconds, so the context keeps them and every engine of that kind shares them.
    fn build_kernels(device: &wgpu::Device, fourth: bool, track: bool) -> Kernels {
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let rw = wgpu::BufferBindingType::Storage { read_only: false };
        let un = wgpu::BufferBindingType::Uniform;
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wave"),
            entries: &[
                layout_entry(0, un, false),
                layout_entry(1, rw, false),
                layout_entry(2, rw, false),
                layout_entry(3, rw, false),
                layout_entry(4, rw, false),
                layout_entry(5, ro, false),
                layout_entry(6, ro, false),
                layout_entry(7, ro, false),
                layout_entry(8, ro, false),
                layout_entry(9, ro, false),
                layout_entry(10, ro, false),
                layout_entry(11, ro, true),
                layout_entry(12, rw, true),
                layout_entry(13, ro, false),
                layout_entry(14, rw, false),
                layout_entry(15, un, false),
            ],
        });
        let kerr_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kerr"),
            entries: &[layout_entry(0, ro, false), layout_entry(1, rw, false)],
        });
        let pipes = Arc::new(Self::pipelines(device, &bgl, &kerr_bgl, fourth, track));
        Kernels { bgl, kerr_bgl, pipes }
    }

    fn pipelines(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, kerr_bgl: &wgpu::BindGroupLayout, fourth: bool, track: bool) -> Pipelines {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kernels"),
            source: wgpu::ShaderSource::Wgsl(include_str!("kernels.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wave"),
            bind_group_layouts: &[Some(bgl)],
            immediate_size: 0,
        });
        let kerr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wave_kerr"),
            bind_group_layouts: &[Some(bgl), Some(kerr_bgl)],
            immediate_size: 0,
        });
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        let make = |entry: &str, last: bool| {
            let constants = [
                ("FOURTH", b(fourth)),
                ("LAST", b(last)),
                ("TRACK", b(track)),
                ("CORNER", KERNEL_CORNER as f64),
                ("EDGE", KERNEL_EDGE as f64),
                ("NEAR", FOURTH_NEAR as f64),
                ("FAR", FOURTH_FAR as f64),
                ("CENTRE", FOURTH_CENTRE as f64),
                ("MUR", MUR_FACTOR as f64),
            ];
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(if entry.ends_with("_kerr") { &kerr_layout } else { &layout }),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                cache: None,
            })
        };
        Pipelines {
            step_mid: make("wave_step", false),
            step_last: make("wave_step", true),
            kerr_mid: make("wave_step_kerr", false),
            kerr_last: make("wave_step_kerr", true),
            edges: make("open_edges", false),
            sources: make("apply_sources", false),
            probe: make("probe_sample", false),
            cap_field: make("capture_field", false),
            cap_intensity: make("capture_intensity", false),
            dump: make("dump_planes", false),
        }
    }

    fn rebuild_bind_groups(&mut self) {
        let device = &self.ctx.device;
        let [c2, d, tabs, cells, starts, entries] = [0, 1, 2, 3, 4, 5].map(|i| &self.buffers_static[i]);
        let make = |u: &wgpu::Buffer, p: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("wave"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: whole(&self.params_buf) },
                    wgpu::BindGroupEntry { binding: 1, resource: whole(u) },
                    wgpu::BindGroupEntry { binding: 2, resource: whole(p) },
                    wgpu::BindGroupEntry { binding: 3, resource: whole(&self.s1) },
                    wgpu::BindGroupEntry { binding: 4, resource: whole(&self.s2) },
                    wgpu::BindGroupEntry { binding: 5, resource: whole(c2) },
                    wgpu::BindGroupEntry { binding: 6, resource: whole(d) },
                    wgpu::BindGroupEntry { binding: 7, resource: whole(tabs) },
                    wgpu::BindGroupEntry { binding: 8, resource: whole(cells) },
                    wgpu::BindGroupEntry { binding: 9, resource: whole(starts) },
                    wgpu::BindGroupEntry { binding: 10, resource: whole(entries) },
                    wgpu::BindGroupEntry { binding: 11, resource: sized(&self.drives, self.drive_stride) },
                    wgpu::BindGroupEntry { binding: 12, resource: sized(&self.history, self.hist_stride) },
                    wgpu::BindGroupEntry { binding: 13, resource: whole(&self.probes) },
                    wgpu::BindGroupEntry { binding: 14, resource: whole(&self.out) },
                    wgpu::BindGroupEntry { binding: 15, resource: whole(&self.cap_buf) },
                ],
            })
        };
        self.bgs = [make(&self.fields[0], &self.fields[1]), make(&self.fields[1], &self.fields[0])];
    }

    /// Encodes and submits the queued steps.
    fn flush(&mut self) {
        if self.pending == 0 {
            return;
        }
        let ctx = self.ctx.clone();
        let words = (self.drive_stride / 4) as usize;
        ctx.queue.write_buffer(&self.drives, 0, bytemuck::cast_slice(&self.drive_batch[..self.pending * words]));
        let mut enc = ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("steps") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("steps"), timestamp_writes: None });
            let gx = (self.params.gw + 31) / 32;
            let gy = (self.params.gh + 7) / 8;
            for k in 0..self.pending {
                let offs = [k as u32 * self.drive_stride as u32, self.pending_hist[k] * self.hist_stride as u32];
                if self.n_cells > 0 {
                    pass.set_pipeline(&self.pipes.sources);
                    pass.set_bind_group(0, &self.bgs[self.cur], &offs);
                    pass.dispatch_workgroups((self.n_cells + 63) / 64, 1, 1);
                }
                for s in 1..=self.sub {
                    let last = s == self.sub;
                    match &self.kerr {
                        Some((group, _)) => {
                            pass.set_pipeline(if last { &self.pipes.kerr_last } else { &self.pipes.kerr_mid });
                            pass.set_bind_group(1, group, &[]);
                        }
                        None => pass.set_pipeline(if last { &self.pipes.step_last } else { &self.pipes.step_mid }),
                    }
                    pass.set_bind_group(0, &self.bgs[self.cur], &offs);
                    pass.dispatch_workgroups(gx, gy, 1);
                    if self.open {
                        pass.set_pipeline(&self.pipes.edges);
                        pass.dispatch_workgroups((self.params.n_ring + 63) / 64, 1, 1);
                    }
                    self.cur = 1 - self.cur;
                }
                if self.n_probe > 0 {
                    pass.set_pipeline(&self.pipes.probe);
                    pass.set_bind_group(0, &self.bgs[self.cur], &offs);
                    pass.dispatch_workgroups((self.n_probe as u32 + 63) / 64, 1, 1);
                }
            }
        }
        ctx.queue.submit([enc.finish()]);
        self.pending = 0;
        self.pending_hist.clear();
    }

    fn read_back(&self, staging: &wgpu::Buffer, bytes: u64) -> Vec<u8> {
        read_back(&self.ctx, staging, bytes)
    }

    /// A buffer a capture is copied into: one from the pool, or a new one.
    fn take_staging(&self) -> wgpu::Buffer {
        if let Some(b) = self.staging_pool.lock().unwrap().pop() {
            return b;
        }
        self.ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture_staging"),
            size: self.out_words * 4,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Moves the probe history on the card to host memory.
    fn collect_history(&mut self) {
        self.flush();
        if self.hist_count == 0 || self.n_probe == 0 {
            self.hist_count = 0;
            return;
        }
        let bytes = self.hist_count as u64 * self.hist_stride;
        let mut enc = self.ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("history") });
        enc.copy_buffer_to_buffer(&self.history, 0, &self.hist_staging, 0, bytes);
        self.ctx.queue.submit([enc.finish()]);
        let raw = self.read_back(&self.hist_staging, bytes);
        let floats: &[f32] = bytemuck::cast_slice(&raw);
        let per = (self.hist_stride / 4) as usize;
        for k in 0..self.hist_count {
            let slot = &floats[k * per..];
            self.host_field.extend_from_slice(&slot[..self.n_probe]);
            if self.track {
                self.host_intensity.extend_from_slice(&slot[self.n_probe..2 * self.n_probe]);
            }
        }
        self.host_steps += self.hist_count;
        self.hist_count = 0;
    }

    /// Full reset of the state on the card and in the sources.
    pub fn reset(&mut self) {
        self.pending = 0;
        self.pending_hist.clear();
        let mut enc = self.ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("reset") });
        for b in [&self.fields[0], &self.fields[1], &self.s1, &self.s2] {
            enc.clear_buffer(b, 0, None);
        }
        if let Some((_, shift)) = &self.kerr {
            enc.clear_buffer(shift, 0, None);
        }
        self.ctx.queue.submit([enc.finish()]);
        self.driver.reset();
        self.cur = 0;
        self.step_no = 0;
        self.hist_count = 0;
        self.host_field.clear();
        self.host_intensity.clear();
        self.host_steps = 0;
    }

    pub fn sub_steps(&self) -> u32 {
        self.sub
    }
    pub fn context(&self) -> &Arc<GpuContext> {
        &self.ctx
    }
    pub fn scene_size(&self) -> (usize, usize) {
        (self.scene_w, self.scene_h)
    }
}

impl WaveEngine for GpuEngine {
    fn describe(&self) -> String {
        self.ctx.describe()
    }

    fn step(&mut self) {
        if self.n_probe > 0 && self.hist_count == self.hist_slots {
            self.collect_history();
        }
        let len = self.driver.len();
        let words = (self.drive_stride / 4) as usize;
        let slot = self.pending;
        self.driver.fill(self.step_no as f64, &mut self.drive_batch[slot * words..slot * words + len]);
        self.pending_hist.push(self.hist_count as u32);
        if self.n_probe > 0 {
            self.hist_count += 1;
        }
        self.pending += 1;
        self.step_no += 1;
        if self.pending == BATCH {
            self.flush();
        }
    }

    fn steps_done(&self) -> u64 {
        self.step_no
    }

    fn set_probe_pixels(&mut self, pixels: &[(i32, i32)]) {
        self.collect_history();
        let device = &self.ctx.device;
        // the cell indices follow `SceneData::index`: canvas origin plus the offset
        let origin = self.params.origin as i64;
        let stride = self.params.stride as i64;
        let cells: Vec<u32> = pixels
            .iter()
            .map(|&(x, y)| {
                let (x, y) = (x.clamp(0, self.scene_w as i32 - 1) as i64, y.clamp(0, self.scene_h as i32 - 1) as i64);
                (origin + y * stride + x) as u32
            })
            .collect();
        self.n_probe = cells.len();
        self.probes = init(device, "probes", bytemuck::cast_slice(&cells));
        let align = device.limits().min_storage_buffer_offset_alignment as u64;
        self.hist_stride = ((self.n_probe as u64 * 2 * 4).max(16)).next_multiple_of(align);
        self.hist_slots = ((HISTORY_BYTES / self.hist_stride) as usize).clamp(1, 8192);
        self.history = storage(device, "history", self.hist_stride * self.hist_slots as u64);
        self.hist_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hist_staging"),
            size: self.hist_stride * self.hist_slots as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.params.n_probe = self.n_probe as u32;
        self.params.hist_words = (self.hist_stride / 4) as u32;
        self.ctx.queue.write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
        self.hist_count = 0;
        self.host_field.clear();
        self.host_intensity.clear();
        self.host_steps = 0;
        self.rebuild_bind_groups();
    }

    fn drain_probes(&mut self) -> ProbeSamples {
        self.collect_history();
        let s = ProbeSamples {
            pixels: self.n_probe,
            steps: self.host_steps,
            field: std::mem::take(&mut self.host_field),
            intensity: std::mem::take(&mut self.host_intensity),
        };
        self.host_steps = 0;
        s
    }

    fn capture(&mut self, c: &CaptureParams) -> Frame {
        (self.capture_async(c))()
    }

    fn capture_async(&mut self, c: &CaptureParams) -> PendingFrame {
        self.flush();
        let d = c.divisor.max(1);
        let (ow, oh) = ((self.scene_w + d - 1) / d, (self.scene_h + d - 1) / d);
        let n = (ow * oh) as u64;
        let words = n.div_ceil(4);
        let with_i = c.with_intensity && self.track;
        let cap = Cap {
            divisor: d as u32,
            out_w: ow as u32,
            out_h: oh as u32,
            field_b: c.field_brightness,
            int_b: c.intensity_brightness,
            int_off: words as u32,
            pad: [0; 2],
        };
        self.ctx.queue.write_buffer(&self.cap_buf, 0, bytemuck::bytes_of(&cap));
        let mut enc = self.ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("capture") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("capture"), timestamp_writes: None });
            let groups = ((words + 63) / 64) as u32;
            pass.set_bind_group(0, &self.bgs[self.cur], &[0, 0]);
            pass.set_pipeline(&self.pipes.cap_field);
            pass.dispatch_workgroups(groups, 1, 1);
            if with_i {
                pass.set_pipeline(&self.pipes.cap_intensity);
                pass.dispatch_workgroups(groups, 1, 1);
            }
        }
        let planes = if with_i { 2 } else { 1 };
        let bytes = words * 4 * planes;
        let staging = self.take_staging();
        enc.copy_buffer_to_buffer(&self.out, 0, &staging, 0, bytes);
        self.ctx.queue.submit([enc.finish()]);
        let step = self.step_no.saturating_sub(1) as usize;
        let ctx = self.ctx.clone();
        let pool = self.staging_pool.clone();
        Box::new(move || {
            let raw = read_back(&ctx, &staging, bytes);
            pool.lock().unwrap().push(staging);
            let field = raw[..n as usize].to_vec();
            let intensity = with_i.then(|| raw[(words * 4) as usize..(words * 4) as usize + n as usize].to_vec());
            Frame { step, field, intensity }
        })
    }

    fn copy_planes(&mut self, field: Option<&mut [f32]>, intensity: Option<&mut [f32]>) {
        self.flush();
        let n = (self.scene_w * self.scene_h) as u64;
        let cap = Cap { divisor: 1, out_w: 0, out_h: 0, field_b: 1.0, int_b: 1.0, int_off: n as u32, pad: [0; 2] };
        self.ctx.queue.write_buffer(&self.cap_buf, 0, bytemuck::bytes_of(&cap));
        let mut enc = self.ctx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("planes") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("planes"), timestamp_writes: None });
            pass.set_bind_group(0, &self.bgs[self.cur], &[0, 0]);
            pass.set_pipeline(&self.pipes.dump);
            pass.dispatch_workgroups(((n + 63) / 64) as u32, 1, 1);
        }
        enc.copy_buffer_to_buffer(&self.out, 0, &self.out_staging, 0, n * 8);
        self.ctx.queue.submit([enc.finish()]);
        let raw = self.read_back(&self.out_staging, n * 8);
        let floats: &[f32] = bytemuck::cast_slice(&raw);
        if let Some(f) = field {
            f.copy_from_slice(&floats[..n as usize]);
        }
        if let Some(i) = intensity {
            i.copy_from_slice(&floats[n as usize..]);
        }
        let _ = self.out_words;
    }
}

fn read_back(ctx: &GpuContext, staging: &wgpu::Buffer, bytes: u64) -> Vec<u8> {
    let slice = staging.slice(..bytes);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    // Blocks until everything submitted so far has run. That is only safe on a device the window does not use:
    // a window's surface reconfigure waits for its device to be idle and fails if another thread keeps
    // submitting (`GpuContext::new` makes such a device of its own for exactly this reason).
    let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().expect("map callback").expect("buffer mapping");
    let data = slice.get_mapped_range().expect("mapped range").to_vec();
    staging.unmap();
    data
}
