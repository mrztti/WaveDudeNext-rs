//! WaveDude Next: a 2D wave-equation simulator. The simulation runs on the GPU (wgpu compute) and the pictures
//! are drawn by the GPU from the engine's palette indices; the CPU engine is the reference and the fallback.

mod app;
mod circuit_form;
mod design;
mod i18n;
mod icons;
mod picture;
mod props;
mod theme;
mod ui;
mod store;
mod vertices;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use wavedude_gpu::GpuContext;

fn main() -> eframe::Result {
    let setup = WgpuSetupCreateNew {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..WgpuSetupCreateNew::without_display_handle()
    };
    let options = eframe::NativeOptions {
        viewport: {
            let v = eframe::egui::ViewportBuilder::default().with_inner_size([1500.0, 920.0]).with_title("WaveDude Next");
            match icons::app_icon() {
                Some(icon) => v.with_icon(icon),
                None => v,
            }
        },
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "WaveDude Next",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, theme::Theme::Dark);
            // Ctrl/Cmd with plus, minus and 0 magnify the pictures, not the whole window
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            if let Some(rs) = cc.wgpu_render_state.as_ref() {
                picture::PictureResources::install(rs);
            }
            // The simulation gets a device of its own: a window's device cannot be shared with a thread that
            // keeps submitting (a resize waits for the device to be idle and fails, a run starves the window).
            // Frames reach the picture shader as plain arrays, so nothing needs the two to be one device.
            let gpu = match GpuContext::new() {
                Ok(_) if std::env::var_os("WAVEDUDE_CPU").is_some() => None,
                Ok(ctx) => Some(ctx),
                Err(e) => {
                    eprintln!("no GPU for the simulation, using the CPU engine: {e}");
                    None
                }
            };
            let mut app = app::WaveApp::new(cc.egui_ctx.clone(), gpu);
            app.load_stored();
            // a project file named on the command line is opened at once
            if let Some(path) = std::env::args().nth(1) {
                app.open_path(std::path::Path::new(&path), false);
            }
            Ok(Box::new(ui::Shell {
                app,
                pace: ui::Pace::new(),
            }))
        }),
    )
}
