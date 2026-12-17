//! Times the CPU and GPU engines on one scene and reports their difference: `cargo run -p wavedude-gpu --release --example bench [w h steps]`.

use std::time::Instant;
use wavedude_core::engine::*;
use wavedude_core::model::*;
use wavedude_gpu::{GpuContext, GpuEngine};

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (w, h, steps) = (a.first().copied().unwrap_or(1920), a.get(1).copied().unwrap_or(1080), a.get(2).copied().unwrap_or(300));
    let ctx = GpuContext::new().expect("gpu");
    println!("{}  grid {w}x{h}, {steps} steps", ctx.describe());
    for fourth in [false, true] {
        let scene = SceneData::new(&ScenePixels::blank(w, h, 100), &SceneSettings { rim: 32, damping_edge: -32, edges: EdgeMode::Open });
        let opts = EngineOptions { fourth_order: fourth, time_decay: 10.0, intensity_scale: 1.0, source_frequency_scale: 2.0 };
        let em = vec![Emitter::continuous(w / 2, h / 2, 150.0, 1.0)];
        let mut cpu = WaveSimulator::new(scene.clone(), opts, em.clone());
        let mut gpu = GpuEngine::new(ctx.clone(), &scene, opts, em, true).unwrap();
        let cap = CaptureParams { divisor: 1, field_brightness: 2.0, intensity_brightness: 2.0, with_intensity: true };
        gpu.step();
        gpu.capture(&cap);
        let t = Instant::now();
        for _ in 0..steps {
            gpu.step();
        }
        gpu.capture(&cap);
        let g = t.elapsed();
        let t = Instant::now();
        let cpu_steps = steps.min(60);
        for _ in 0..cpu_steps {
            cpu.step();
        }
        let c = t.elapsed();
        println!(
            "{}: GPU {:.3} ms/step ({} sub-steps), CPU {:.3} ms/step, speed-up {:.1}x",
            if fourth { "4th order" } else { "9-point  " },
            g.as_secs_f64() * 1e3 / (steps + 1) as f64,
            gpu.sub_steps(),
            c.as_secs_f64() * 1e3 / (cpu_steps) as f64,
            (c.as_secs_f64() / cpu_steps as f64) / (g.as_secs_f64() / (steps + 1) as f64)
        );
        // frames every second step, as a run stores them
        let mut q = std::collections::VecDeque::new();
        let t = Instant::now();
        for i in 0..steps {
            gpu.step();
            if i % 2 == 0 {
                q.push_back(gpu.capture_async(&cap));
                if q.len() > 3 {
                    q.pop_front().unwrap()();
                }
            }
        }
        while let Some(p) = q.pop_front() {
            p();
        }
        println!("          with a capture every 2nd step: {:.3} ms/step", t.elapsed().as_secs_f64() * 1e3 / steps as f64);
    }
}
