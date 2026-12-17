//! Exports: float-coloured stills and PNG sequences, the scene outline overlay, probe CSV.

use crate::engine::{EngineBuilder, ScenePixels};
use crate::model::*;
use crate::probes::ProbeTrace;
use crate::rendering::*;
use crate::runs::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Edge strength of the scene's index map (Sobel on the red channel), the "glowing edges" overlay.
pub fn scene_outline(p: &ScenePixels) -> Vec<u8> {
    let (w, h) = (p.width, p.height);
    let r = |x: i64, y: i64| -> i32 {
        let x = x.clamp(0, w as i64 - 1) as usize;
        let y = y.clamp(0, h as i64 - 1) as usize;
        p.bgra[(y * w + x) * 4 + 2] as i32
    };
    let mut out = vec![0u8; w * h];
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let gx = -r(x - 1, y - 1) - 2 * r(x - 1, y) - r(x - 1, y + 1) + r(x + 1, y - 1) + 2 * r(x + 1, y) + r(x + 1, y + 1);
            let gy = -r(x - 1, y - 1) - 2 * r(x, y - 1) - r(x + 1, y - 1) + r(x - 1, y + 1) + 2 * r(x, y + 1) + r(x + 1, y + 1);
            let m = ((gx * gx + gy * gy) as f64).sqrt() / 4.0;
            out[y as usize * w + x as usize] = m.min(255.0) as u8;
        }
    }
    // absorbers change no index: outline their mask so they can be seen
    if !p.dump.is_empty() {
        let inside = |x: usize, y: usize| p.dump[y * w + x] >= 128;
        for y in 0..h {
            for x in 0..w {
                let edge = inside(x, y)
                    && (x == 0 || y == 0 || x + 1 == w || y + 1 == h || !inside(x - 1, y) || !inside(x + 1, y) || !inside(x, y - 1) || !inside(x, y + 1));
                if edge {
                    out[y * w + x] = out[y * w + x].max(120);
                }
            }
        }
    }
    out
}

/// Blends the outline into BGRA pixels as white, scaled by `gain`.
pub fn apply_outline(bgra: &mut [u8], outline: &[u8], gain: f64) {
    for (px, &o) in bgra.chunks_exact_mut(4).zip(outline) {
        if o == 0 {
            continue;
        }
        let a = (o as f64 * gain / 255.0).clamp(0.0, 1.0);
        for c in 0..3 {
            px[c] = (px[c] as f64 * (1.0 - a) + 255.0 * a).round() as u8;
        }
    }
}

/// Outline reduced to a store's resolution (every d-th pixel of every d-th row).
pub fn reduce_outline(outline: &[u8], w: usize, d: usize, ow: usize, oh: usize) -> Vec<u8> {
    let mut o = vec![0u8; ow * oh];
    for y in 0..oh {
        for x in 0..ow {
            let mut m = 0u8;
            for dy in 0..d {
                for dx in 0..d {
                    let i = (y * d + dy) * w + x * d + dx;
                    if let Some(&v) = outline.get(i) {
                        m = m.max(v);
                    }
                }
            }
            o[y * ow + x] = m;
        }
    }
    o
}

const LUT_SIZE: usize = 4096;

/// A layer's float colouring: gradient position → colour with the black level applied.
pub struct FloatLook {
    lut: Vec<[u8; 3]>,
    pub brightness: f64,
}

impl FloatLook {
    pub fn new(scheme: &ColorScheme, black_level: f64, brightness: f64) -> FloatLook {
        let lut = (0..LUT_SIZE).map(|i| with_black_level(scheme.evaluate(i as f64 / (LUT_SIZE - 1) as f64), black_level)).collect();
        FloatLook { lut, brightness }
    }
    fn at(&self, pos: f64) -> [u8; 3] {
        self.lut[(pos * (LUT_SIZE - 1) as f64).round().clamp(0.0, (LUT_SIZE - 1) as f64) as usize]
    }
    pub fn field_rgba(&self, plane: &[f32], out: &mut [u8]) {
        for (px, &v) in out.chunks_exact_mut(4).zip(plane) {
            let c = self.at(field_position(v, self.brightness));
            px.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    pub fn intensity_rgba(&self, plane: &[f32], out: &mut [u8]) {
        for (px, &v) in out.chunks_exact_mut(4).zip(plane) {
            let c = self.at(intensity_position(v, self.brightness));
            px.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

pub fn write_png(path: &Path, w: usize, h: usize, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(|e| e.to_string())?;
    wr.write_image_data(rgba).map_err(|e| e.to_string())
}

/// Semicolon-separated values with a decimal point: one row per step (series) or per frame (profile).
pub fn probe_csv(t: &ProbeTrace) -> String {
    let mut s = String::new();
    if t.shows_profile {
        s.push_str("frame");
        for i in 0..t.pixels.len() {
            s.push_str(&format!(";p{}", i));
        }
        s.push('\n');
        for (k, p) in t.profiles.iter().enumerate() {
            s.push_str(&k.to_string());
            for v in p {
                s.push_str(&format!(";{}", v));
            }
            s.push('\n');
        }
    } else {
        s.push_str("step;value\n");
        for (i, v) in t.series.iter().enumerate() {
            s.push_str(&format!("{};{}\n", i, v));
        }
    }
    s
}

#[derive(Clone, Debug)]
pub struct ExportOptions {
    pub field: bool,
    pub intensity: bool,
    /// Timeline frames, inclusive; `to` 0 means up to the last.
    pub from_frame: usize,
    pub to_frame: usize,
    pub outline: bool,
    pub folder: PathBuf,
    pub base_name: String,
}

/// Steps the simulation itself at full resolution and writes a PNG per frame and layer.
/// Returns the number of files written.
pub fn export_png_sequence(
    p: &Project,
    opts: &ExportOptions,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
) -> Result<usize, String> {
    export_png_sequence_with(p, opts, progress, cancel, &cpu_builder())
}

/// The same on the engine `builder` makes.
pub fn export_png_sequence_with(
    p: &Project,
    opts: &ExportOptions,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
    builder: &EngineBuilder,
) -> Result<usize, String> {
    let pixels = compose_scene(p)?;
    let spec = RunSpec::create(p, &pixels, PreviewQuality::default());
    std::fs::create_dir_all(&opts.folder).map_err(|e| e.to_string())?;
    let scheme_f = p.find_scheme(&p.display.field.color_scheme).ok_or("field colour scheme not found")?;
    let scheme_i = p.find_scheme(&p.display.intensity.color_scheme).ok_or("intensity colour scheme not found")?;
    let lf = FloatLook::new(&scheme_f, p.display.field.black_level, p.display.field.brightness);
    let li = FloatLook::new(&scheme_i, p.display.intensity.black_level, p.display.intensity.brightness);
    let (w, h) = (spec.width, spec.height);
    let outline = scene_outline(&pixels);
    let total_frames = spec.frame_count();
    let last = if opts.to_frame == 0 { total_frames - 1 } else { opts.to_frame.min(total_frames - 1) };
    let mut spec = spec;
    spec.track_intensity = spec.track_intensity || opts.intensity;
    let mut sim = builder(&spec);
    let mut plane = vec![0.0f32; w * h];
    let mut rgba = vec![0u8; w * h * 4];
    let mut written = 0;
    let digits = (total_frames.max(10) as f64).log10().ceil() as usize;
    for i in 0..=(last * spec.every).min(spec.steps - 1) {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        sim.step();
        if i % spec.every != 0 {
            continue;
        }
        let k = i / spec.every;
        if k < opts.from_frame {
            continue;
        }
        if opts.field {
            sim.copy_planes(Some(&mut plane), None);
            lf.field_rgba(&plane, &mut rgba);
            if opts.outline && p.display.field.overlay_in_export && p.display.field.overlay {
                let mut bgra = rgba.clone();
                for px in bgra.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                apply_outline(&mut bgra, &outline, p.display.field.overlay_gain);
                for (a, b) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
                    a[0] = b[2];
                    a[1] = b[1];
                    a[2] = b[0];
                }
            }
            write_png(&opts.folder.join(format!("{}_field_{:0w$}.png", opts.base_name, k, w = digits)), w, h, &rgba)?;
            written += 1;
        }
        if opts.intensity {
            sim.copy_planes(None, Some(&mut plane));
            li.intensity_rgba(&plane, &mut rgba);
            write_png(&opts.folder.join(format!("{}_intensity_{:0w$}.png", opts.base_name, k, w = digits)), w, h, &rgba)?;
            written += 1;
        }
        progress(k - opts.from_frame + 1, last + 1 - opts.from_frame);
    }
    Ok(written)
}
