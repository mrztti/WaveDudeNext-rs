//! The GPU engine against the CPU one for the additive (laser) sources and the Kerr plane.

use wavedude_core::model::*;
use wavedude_core::runs::*;
use wavedude_gpu::{GpuContext, GpuEngine};

#[test]
fn laser_and_kerr_ring_match_the_cpu() {
    let Ok(ctx) = GpuContext::new() else {
        eprintln!("no GPU here, skipping");
        return;
    };
    for (fourth, tau) in [(true, 0.0), (true, 30.0), (false, 0.0)] {
        let mut p = Project::new();
        p.sources.clear();
        p.parts.clear();
        p.scene.width = 320;
        p.scene.height = 224;
        p.simulation.fourth_order_laplacian = fourth;
        let k = p.add_part(PartKind::KerrRing, 160, 112);
        p.parts[k].set_num("Nonlinearity", 0.4);
        p.parts[k].set_num("ResponseTime", tau);
        let i = p.add_laser(60, 184);
        p.sources[i].laser.as_mut().unwrap().width = 10.0;
        let s = RunSpec::create(&p, &compose_scene(&p).unwrap(), PreviewQuality::default());
        assert!(!s.scene.kerr.is_empty());
        let mut cpu = s.build_cpu_engine();
        let mut gpu = GpuEngine::new(ctx.clone(), &s.scene, s.options, s.emitters.clone(), true).unwrap();
        use wavedude_core::engine::WaveEngine;
        for _ in 0..600 {
            cpu.step();
            gpu.step();
        }
        let (mut a, mut b) = (vec![0.0f32; 320 * 224], vec![0.0f32; 320 * 224]);
        cpu.copy_planes(Some(&mut a), None);
        gpu.copy_planes(Some(&mut b), None);
        let max = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let diff = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        println!("fourth={fourth} tau={tau}: max {max:.4}, largest difference {diff:.2e}");
        assert!(max > 0.01);
        assert!(diff < 1e-3 * max, "{diff} of {max}");
    }
}
