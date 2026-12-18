//! Paints the scene image (red = index × 100, blue = absorption) from the background and the parts.

pub mod shapes;

pub use shapes::*;

use crate::engine::ScenePixels;
use crate::model::Part;
use rayon::prelude::*;

const SUPER: usize = 4;

/// Paints `parts` (enabled ones, in list order) over a canvas of the background index.
pub fn paint_scene(width: usize, height: usize, background_index: f64, parts: &[Part], ctx: &WaveContext) -> ScenePixels {
    let red = (background_index * 100.0).round().clamp(0.0, 255.0) as u8;
    let mut pixels = ScenePixels::blank(width, height, red);
    paint_parts(&mut pixels, background_index, parts, ctx);
    pixels
}

/// Paints parts onto existing pixels (the decoded scene image, or a blank canvas).
pub fn paint_parts(pixels: &mut ScenePixels, background_index: f64, parts: &[Part], ctx: &WaveContext) {
    for part in parts.iter().filter(|p| p.enabled) {
        paint_part(pixels, background_index, part, ctx);
    }
}

fn paint_part(pixels: &mut ScenePixels, background: f64, part: &Part, ctx: &WaveContext) {
    let prepared = Prepared::new(part, background, ctx);
    let (w, h) = (pixels.width, pixels.height);
    let r = prepared.extent;
    let x0 = ((part.x as f64 - r).floor().max(0.0)) as usize;
    let x1 = (((part.x as f64 + r).ceil()) as i64).clamp(0, w as i64 - 1) as usize;
    let y0 = ((part.y as f64 - r).floor().max(0.0)) as usize;
    let y1 = (((part.y as f64 + r).ceil()) as i64).clamp(0, h as i64 - 1) as usize;
    if x0 > x1 || y0 > y1 || part.x as usize >= w + r as usize + 1 {
        return;
    }
    let (sin, cos) = part.angle.to_radians().sin_cos();
    let (px, py) = (part.x as f64, part.y as f64);
    // the extra planes exist only once a part needs them; later parts then overwrite what they cover
    if part.kind.def().needs_kerr(part) && pixels.kerr.is_empty() {
        pixels.kerr = vec![[0.0; 2]; w * h];
    }
    if part.kind.def().amplifies(part) && pixels.gain.is_empty() {
        pixels.gain = vec![0.0; w * h];
    }
    if part.kind.def().keeps_index() && pixels.dump.is_empty() {
        pixels.dump = vec![0; w * h];
    }
    let rows = &mut pixels.bgra[y0 * w * 4..(y1 + 1) * w * 4];
    let mut kerr_rows: Vec<Option<&mut [[f32; 2]]>> = match pixels.kerr.is_empty() {
        true => (y0..=y1).map(|_| None).collect(),
        false => pixels.kerr[y0 * w..(y1 + 1) * w].chunks_mut(w).map(Some).collect(),
    };
    let mut gain_rows: Vec<Option<&mut [f32]>> = match pixels.gain.is_empty() || !part.kind.def().amplifies(part) {
        true => (y0..=y1).map(|_| None).collect(),
        false => pixels.gain[y0 * w..(y1 + 1) * w].chunks_mut(w).map(Some).collect(),
    };
    let mut dump_rows: Vec<Option<&mut [u8]>> = match pixels.dump.is_empty() || !part.kind.def().keeps_index() {
        true => (y0..=y1).map(|_| None).collect(),
        false => pixels.dump[y0 * w..(y1 + 1) * w].chunks_mut(w).map(Some).collect(),
    };
    rows.par_chunks_mut(w * 4).zip(kerr_rows.par_iter_mut()).zip(dump_rows.par_iter_mut()).zip(gain_rows.par_iter_mut()).enumerate().for_each(|(ry, (((row, kerr), dump), gain))| {
        let y = y0 + ry;
        for x in x0..=x1 {
            let to_frame = |fx: f64, fy: f64| {
                let (dx, dy) = (fx - px, fy - py);
                (cos * dx + sin * dy, -sin * dx + cos * dy)
            };
            let (u, v) = to_frame(x as f64, y as f64);
            let (centre, depth) = prepared.eval_depth(u, v);
            let px4 = &mut row[x * 4..x * 4 + 4];
            if centre.is_none() && depth > 2.0 {
                continue;
            }
            if let Some(m) = centre {
                if depth > 2.0 {
                    apply(px4, &[Some(m)]);
                    mark(x, &[Some(m)], kerr, dump, gain);
                    continue;
                }
            }
            // supersample near edges
            let mut samples: [Option<Material>; SUPER * SUPER] = [None; SUPER * SUPER];
            let mut any = false;
            for sy in 0..SUPER {
                for sx in 0..SUPER {
                    let fx = x as f64 + (sx as f64 + 0.5) / SUPER as f64 - 0.5;
                    let fy = y as f64 + (sy as f64 + 0.5) / SUPER as f64 - 0.5;
                    let (u, v) = to_frame(fx, fy);
                    let s = prepared.eval(u, v);
                    any |= s.is_some();
                    samples[sy * SUPER + sx] = s;
                }
            }
            if any {
                apply(px4, &samples);
                mark(x, &samples, kerr, dump, gain);
            }
        }
    });
}

/// Writes the extra planes of a pixel from its samples.
fn mark(x: usize, samples: &[Option<Material>], kerr: &mut Option<&mut [[f32; 2]]>, dump: &mut Option<&mut [u8]>, gain: &mut Option<&mut [f32]>) {
    let n = samples.len() as f64;
    let hits = samples.iter().flatten();
    if let Some(d) = dump {
        d[x] = d[x].max((hits.clone().count() as f64 / n * 255.0).round() as u8);
    }
    if let Some(g) = gain {
        g[x] += (hits.clone().map(|m| m.gain).sum::<f64>() / n) as f32;
    }
    let Some(k) = kerr else { return };
    // whatever this part paints replaces the material there; an index-keeping part leaves it
    let solid = hits.clone().filter(|m| !m.keep_index).count() as f64 / n;
    if solid == 0.0 {
        return;
    }
    let chi = hits.clone().map(|m| m.kerr.0).sum::<f64>() / n;
    let tau = hits.clone().filter(|m| m.kerr.0 > 0.0).map(|m| m.kerr.1).fold(k[x][1] as f64, f64::max);
    k[x] = [(k[x][0] as f64 * (1.0 - solid) + chi) as f32, tau as f32];
}

/// Blends the samples of a pixel (None = the part is not there) into the pixel.
fn apply(px: &mut [u8], samples: &[Option<Material>]) {
    let n = samples.len() as f64;
    let hits: Vec<&Material> = samples.iter().flatten().collect();
    let mirrors = hits.iter().filter(|m| m.mirror).count() as f64;
    let existing_red = px[2] as f64;
    let red = if mirrors / n >= 0.5 {
        0.0
    } else {
        let solid: Vec<&&Material> = hits.iter().filter(|m| !m.mirror && !m.keep_index).collect();
        if solid.is_empty() {
            existing_red
        } else {
            let avg = solid.iter().map(|m| (m.index * 100.0).clamp(0.0, 255.0)).sum::<f64>() / solid.len() as f64;
            let c = solid.len() as f64 / n;
            existing_red * (1.0 - c) + avg * c
        }
    };
    px[2] = red.round().clamp(0.0, 255.0) as u8;
    let blue = hits.iter().map(|m| m.absorb).sum::<f64>() / n;
    let blue = blue.round().clamp(0.0, 255.0) as u8;
    if blue > px[0] {
        px[0] = blue;
    }
}
