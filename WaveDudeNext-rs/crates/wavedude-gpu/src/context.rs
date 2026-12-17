use crate::engine::Kernels;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A wgpu device and queue with what the engine needs from them.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: wgpu::AdapterInfo,
    /// Compiled kernels by (fourth order, tracking): built once per device, shared by every engine on it.
    kernels: Mutex<HashMap<(bool, bool), Arc<Kernels>>>,
}

impl GpuContext {
    /// The limits the engine asks of a device: the adapter's own (the kernels bind a dozen storage buffers).
    pub fn required_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
        adapter.limits()
    }

    /// A device of its own on the best adapter (high performance), for headless use and tests.
    pub fn new() -> Result<Arc<GpuContext>, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| format!("no graphics adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wavedude"),
            required_limits: Self::required_limits(&adapter),
            ..Default::default()
        }))
        .map_err(|e| format!("device refused: {e}"))?;
        Ok(Self::from_parts(device, queue, adapter.get_info()))
    }

    /// Wraps a device a head already has (egui's, for instance).
    pub fn from_parts(device: wgpu::Device, queue: wgpu::Queue, info: wgpu::AdapterInfo) -> Arc<GpuContext> {
        Arc::new(GpuContext { device, queue, info, kernels: Mutex::new(HashMap::new()) })
    }

    pub fn describe(&self) -> String {
        format!("GPU: {} ({:?})", self.info.name, self.info.backend)
    }

    /// The cached kernels for a choice, made with `build` the first time it is asked for.
    pub(crate) fn kernels(&self, fourth: bool, track: bool, build: fn(&wgpu::Device, bool, bool) -> Kernels) -> Arc<Kernels> {
        let mut map = self.kernels.lock().unwrap();
        map.entry((fourth, track)).or_insert_with(|| Arc::new(build(&self.device, fourth, track))).clone()
    }
}
