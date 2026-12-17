//! Times the pieces of an interactive session on the default project: engine creation, a scratch frame and a full run.
//! `cargo run -p wavedude-gpu --release --example latency`

use std::sync::atomic::AtomicBool;
use std::time::Instant;
use wavedude_core::model::*;
use wavedude_core::runs::*;
use wavedude_gpu::{gpu_builder, GpuContext};

fn main() {
    let mut p = Project::new();
    p.add_source(p.scene.width / 2, p.scene.height / 2);
    p.normalize();
    let spec = RunSpec::create(&p, &compose_scene(&p).unwrap(), PreviewQuality::default());
    println!("{}x{} grid, {} steps, {} frames, 4th order: {}", spec.width, spec.height, spec.steps, spec.frame_count(), spec.options.fourth_order);
    let ctx = GpuContext::new().expect("gpu");
    let builders = [("CPU", cpu_builder()), ("GPU", gpu_builder(ctx))];
    for (name, b) in &builders {
        let t = Instant::now();
        let _ = b(&spec);
        println!("{name}: engine creation {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let _ = b(&spec);
        println!("{name}: second creation {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        for k in [1, 50, 300] {
            let t = Instant::now();
            scratch_frame_with(&spec, k, &AtomicBool::new(false), b).unwrap();
            println!("{name}: scratch frame {k}: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        }
        let t = Instant::now();
        let run = SimulationRun::start_with(spec.clone(), b.clone());
        while run.state() == RunState::Running {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        println!("{name}: full run {:.2} s", t.elapsed().as_secs_f64());
    }
}
