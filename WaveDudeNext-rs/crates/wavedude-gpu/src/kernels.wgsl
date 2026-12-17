// Wave kernels, ported from the original OpenCL program (GpuWaveSimulator.cs): the leapfrog step with
// 9-point or 4th-order Laplacian, soft sources, Mur's open edge, probe sampling and frame capture.
//
// Layout: the padded grid has `stride` columns and `rows` rows; the canvas lies inside it starting at `origin`.
// Fields u (current) and p (previous, overwritten with the next state) swap roles after every sub-step; the host
// owns the two orientations as two bind groups.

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
    pad0: u32,
    pad1: u32,
}

struct Cap {
    divisor: u32,
    out_w: u32,
    out_h: u32,
    field_b: f32,
    int_b: f32,
    int_off: u32,
    pad0: u32,
    pad1: u32,
}

// Pipeline-overridable constants: the stencil weights are the host's f32 values, so the arithmetic is the CPU's.
override FOURTH: bool = false;
override LAST: bool = false;
override TRACK: bool = false;
override CORNER: f32 = 0.066;
override EDGE: f32 = 0.184;
override NEAR: f32 = 1.3333334;
override FAR: f32 = -0.083333336;
override CENTRE: f32 = -5.0;
override MUR: f32 = 0.56213877;

const SKIP: f32 = 1.0e30;

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read_write> u: array<f32>;
@group(0) @binding(2) var<storage, read_write> p: array<f32>;
@group(0) @binding(3) var<storage, read_write> s1: array<f32>;
@group(0) @binding(4) var<storage, read_write> s2: array<f32>;
@group(0) @binding(5) var<storage, read> c2idx: array<u32>;
@group(0) @binding(6) var<storage, read> didx: array<u32>;
@group(0) @binding(7) var<storage, read> tabs: array<f32>;
@group(0) @binding(8) var<storage, read> src_cells: array<u32>;
@group(0) @binding(9) var<storage, read> src_starts: array<u32>;
@group(0) @binding(10) var<storage, read> src_entries: array<u32>;
@group(0) @binding(11) var<storage, read> drives: array<f32>;
@group(0) @binding(12) var<storage, read_write> history: array<f32>;
@group(0) @binding(13) var<storage, read> probes: array<u32>;
@group(0) @binding(14) var<storage, read_write> out: array<u32>;
@group(0) @binding(15) var<uniform> C: Cap;

fn c2_at(i: u32) -> f32 {
    return tabs[(c2idx[i >> 2u] >> ((i & 3u) * 8u)) & 255u];
}

fn damp_at(i: u32) -> f32 {
    return tabs[P.d_off + ((didx[i >> 1u] >> ((i & 1u) * 16u)) & 65535u)];
}

// Chi and retention per sub-step of each cell, and its relative index change now and one sub-step ago
// (nonlinear scenes only).
@group(1) @binding(0) var<storage, read> kerr: array<vec2<f32>>;
@group(1) @binding(1) var<storage, read_write> index_shift: array<vec2<f32>>;

// One sub-step of the leapfrog, in place into p; on the last sub-step the intensity averages are updated.
@compute @workgroup_size(32, 8)
fn wave_step(@builtin(global_invocation_id) g: vec3<u32>) {
    let x = g.x + 1u;
    let y = g.y + 1u;
    if (x > P.gw || y > P.gh) {
        return;
    }
    let i = y * P.stride + x;
    let c = u[i];
    store(i, c + (c - p[i]) * damp_at(i) + laplacian(x, y) * c2_at(i) * P.mult);
}

// The same step where the index is n0 (1 + shift): the leapfrog runs on the displacement (1 + shift)² u and
// the field is solved back from it by Newton's method (see `kerr_solve` on the host).
@compute @workgroup_size(32, 8)
fn wave_step_kerr(@builtin(global_invocation_id) g: vec3<u32>) {
    let x = g.x + 1u;
    let y = g.y + 1u;
    if (x > P.gw || y > P.gh) {
        return;
    }
    let i = y * P.stride + x;
    let c = u[i];
    let lap = laplacian(x, y) * c2_at(i) * P.mult;
    let k = kerr[i];
    if (k.x <= 0.0) {
        store(i, c + (c - p[i]) * damp_at(i) + lap);
        return;
    }
    let shift = index_shift[i];
    let held = (1.0 + shift.x) * (1.0 + shift.x) * c;
    let held_before = (1.0 + shift.y) * (1.0 + shift.y) * p[i];
    let displacement = held + (held - held_before) * damp_at(i) + lap;
    let base = 1.0 + shift.x * k.y;
    let gain = k.x * (1.0 - k.y);
    var next = c;
    for (var it = 0; it < 4; it++) {
        let n = base + gain * next * next;
        next -= (n * n * next - displacement) / (n * (n + 4.0 * gain * next * next));
    }
    index_shift[i] = vec2<f32>(shift.x * k.y + k.x * next * next * (1.0 - k.y), shift.x);
    store(i, next);
}

fn laplacian(x: u32, y: u32) -> f32 {
    let s = P.stride;
    let i = y * s + x;
    let c = u[i];
    if (FOURTH && y >= 2u && y + 3u <= P.rows && x >= 2u && x + 3u <= s) {
        return FAR * (u[i - 2u] + u[i + 2u] + u[i - 2u * s] + u[i + 2u * s])
            + NEAR * (u[i - 1u] + u[i + 1u] + u[i - s] + u[i + s])
            + CENTRE * c;
    }
    return CORNER * (u[i - s - 1u] + u[i - s + 1u] + u[i + s - 1u] + u[i + s + 1u])
            + EDGE * (u[i - 1u] + u[i + 1u] + u[i - s] + u[i + s])
            - c;
}

fn store(i: u32, next: f32) {
    p[i] = next;
    if (LAST && TRACK) {
        let a = s1[i] * P.alpha + next * next * P.beta;
        s1[i] = a;
        s2[i] = s2[i] * P.alpha + a * P.beta;
    }
}

// Mur's first-order absorbing condition on the one-cell ring, after a sub-step (u old, p new).
@compute @workgroup_size(64)
fn open_edges(@builtin(global_invocation_id) g: vec3<u32>) {
    let t = g.x;
    if (t >= P.n_ring) {
        return;
    }
    let s = P.stride;
    let top = P.gw + 2u;
    var ring: u32;
    var inner: u32;
    if (t < top) {
        ring = t;
        inner = s + clamp(t, 1u, P.gw);
    } else if (t < 2u * top) {
        let x = t - top;
        ring = (P.gh + 1u) * s + x;
        inner = P.gh * s + clamp(x, 1u, P.gw);
    } else if (t < 2u * top + P.gh) {
        let y = t - 2u * top + 1u;
        ring = y * s;
        inner = y * s + 1u;
    } else {
        let y = t - 2u * top - P.gh + 1u;
        ring = y * s + P.gw + 1u;
        inner = y * s + P.gw;
    }
    let sp = sqrt(c2_at(inner) * P.mult) * MUR;
    let k = (sp - 1.0) / (sp + 1.0);
    p[ring] = u[inner] + k * (p[inner] - u[ring]);
}

// Soft sources: one thread per source cell blends that cell's drives in, in list order (no races).
@compute @workgroup_size(64)
fn apply_sources(@builtin(global_invocation_id) g: vec3<u32>) {
    let t = g.x;
    if (t >= P.n_src_cells) {
        return;
    }
    let cell = src_cells[t];
    var v = u[cell];
    for (var e = src_starts[t]; e < src_starts[t + 1u]; e++) {
        let entry = src_entries[e];
        let d = drives[entry & 0x7FFFFFFFu];
        if (d < SKIP) {
            v = v * select(P.opacity, 1.0, (entry & 0x80000000u) != 0u) + d * P.blend;
        }
    }
    u[cell] = v;
}

fn shown_intensity(i: u32) -> f32 {
    return (s1[i] * 0.5 + s2[i] * 0.5) * P.int_scale;
}

// Records the probes' field and intensity after a step (the history slot is a dynamic offset).
@compute @workgroup_size(64)
fn probe_sample(@builtin(global_invocation_id) g: vec3<u32>) {
    let j = g.x;
    if (j >= P.n_probe) {
        return;
    }
    let cell = probes[j];
    history[j] = u[cell];
    history[P.n_probe + j] = shown_intensity(cell);
}

// ---- captures -----------------------------------------------------------------------------------------------

// A float rounded to the nearest half (ties to even), as a float: what a 16-bit frame stores.
fn round_to_half(f: f32) -> f32 {
    let bits = bitcast<u32>(f);
    let sign = bits & 0x80000000u;
    let a = bits & 0x7FFFFFFFu;
    if (a >= 0x7F800000u) {
        return f;
    }
    if (a >= 0x477FF000u) {
        return bitcast<f32>(sign | 0x7F800000u);
    }
    if (a < 0x38800000u) {
        let q = round(bitcast<f32>(a) * 16777216.0) * 5.9604645e-8;
        return bitcast<f32>(sign | bitcast<u32>(q));
    }
    let rest = a & 0x1FFFu;
    var kept = a & ~0x1FFFu;
    if (rest > 0x1000u || (rest == 0x1000u && (kept & 0x2000u) != 0u)) {
        kept += 0x2000u;
    }
    return bitcast<f32>(sign | kept);
}

fn field_index(v: f32, b: f32) -> u32 {
    let scaled = round_to_half(v) * b;
    if (scaled != scaled) {
        return 127u;
    }
    return u32(i32(clamp(scaled, -1.0, 1.0) * 127.0 + 127.0));
}

fn intensity_index(mean: f32, b: f32) -> u32 {
    let root = round_to_half(sqrt(mean));
    if (root > 0.0) {
        return u32(i32(min(root * b, 1.0) * 254.0));
    }
    return 0u;
}

// Block mean of the field (or intensity) over the output pixel's cells, clipped at the canvas edge.
fn block_mean(ox: u32, oy: u32, intensity: bool) -> f32 {
    let d = C.divisor;
    let y0 = oy * d;
    let x0 = ox * d;
    let y1 = min(y0 + d, P.canvas_h);
    let x1 = min(x0 + d, P.canvas_w);
    if (d == 1u) {
        let i = P.origin + y0 * P.stride + x0;
        if (intensity) {
            return shown_intensity(i);
        }
        return u[i];
    }
    var sum = 0.0;
    for (var cy = y0; cy < y1; cy++) {
        for (var cx = x0; cx < x1; cx++) {
            let i = P.origin + cy * P.stride + cx;
            if (intensity) {
                sum += shown_intensity(i);
            } else {
                sum += u[i];
            }
        }
    }
    return sum / f32((y1 - y0) * (x1 - x0));
}

// Four palette indices packed into a word per thread. The field plane is first in `out`, the intensity at int_off.
@compute @workgroup_size(64)
fn capture_field(@builtin(global_invocation_id) g: vec3<u32>) {
    let n = C.out_w * C.out_h;
    var packed = 0u;
    for (var k = 0u; k < 4u; k++) {
        let o = g.x * 4u + k;
        if (o < n) {
            packed |= field_index(block_mean(o % C.out_w, o / C.out_w, false), C.field_b) << (8u * k);
        }
    }
    if (g.x * 4u < n) {
        out[g.x] = packed;
    }
}

@compute @workgroup_size(64)
fn capture_intensity(@builtin(global_invocation_id) g: vec3<u32>) {
    let n = C.out_w * C.out_h;
    var packed = 0u;
    for (var k = 0u; k < 4u; k++) {
        let o = g.x * 4u + k;
        if (o < n) {
            packed |= intensity_index(block_mean(o % C.out_w, o / C.out_w, true), C.int_b) << (8u * k);
        }
    }
    if (g.x * 4u < n) {
        out[C.int_off + g.x] = packed;
    }
}

// Full-resolution canvas planes as floats: the field first, the intensity after it at int_off.
@compute @workgroup_size(64)
fn dump_planes(@builtin(global_invocation_id) g: vec3<u32>) {
    let n = P.canvas_w * P.canvas_h;
    if (g.x >= n) {
        return;
    }
    let i = P.origin + (g.x / P.canvas_w) * P.stride + g.x % P.canvas_w;
    out[g.x] = bitcast<u32>(u[i]);
    out[C.int_off + g.x] = bitcast<u32>(shown_intensity(i));
}
