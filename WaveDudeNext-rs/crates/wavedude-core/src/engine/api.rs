//! The contract every wave engine fulfils, so runs, scratch frames and probes work with the CPU and GPU engines alike.


/// What a frame capture produces and how.
#[derive(Clone, Copy, Debug)]
pub struct CaptureParams {
    /// Block size of the resolution reduction (1, 2 or 4).
    pub divisor: usize,
    pub field_brightness: f32,
    pub intensity_brightness: f32,
    pub with_intensity: bool,
}

/// One captured frame: palette indices of the field and (when tracked) the intensity.
#[derive(Clone, Debug)]
pub struct Frame {
    pub step: usize,
    pub field: Vec<u8>,
    pub intensity: Option<Vec<u8>>,
}

/// Probe values recorded step by step: for each step, the field and intensity at every probe pixel.
#[derive(Clone, Debug, Default)]
pub struct ProbeSamples {
    /// Number of pixels per step.
    pub pixels: usize,
    pub steps: usize,
    /// `steps × pixels` field values.
    pub field: Vec<f32>,
    /// `steps × pixels` displayed intensity values (empty when intensity is not tracked).
    pub intensity: Vec<f32>,
}

/// A capture under way: calling it waits for the frame.
pub type PendingFrame = Box<dyn FnOnce() -> Frame + Send>;

pub trait WaveEngine: Send {
    /// Short description for the status line ("CPU (rayon)", "GPU: Apple M2 (Metal)").
    fn describe(&self) -> String;
    /// Advances one step. Work may be queued; results are observed through `capture` and `drain_probes`.
    fn step(&mut self);
    fn steps_done(&self) -> u64;
    /// Pixels (canvas coordinates) whose field and intensity are recorded after every step from now on.
    fn set_probe_pixels(&mut self, pixels: &[(i32, i32)]);
    /// The probe values recorded since the last call.
    fn drain_probes(&mut self) -> ProbeSamples;
    /// The state after the steps so far, reduced and converted to palette indices.
    fn capture(&mut self, p: &CaptureParams) -> Frame;
    /// Starts a capture and returns what finishes it, so the engine can go on stepping meanwhile.
    fn capture_async(&mut self, p: &CaptureParams) -> PendingFrame {
        let f = self.capture(p);
        Box::new(move || f)
    }
    /// Copies the full-resolution canvas planes (row-major, width × height) of the field and/or the displayed intensity.
    fn copy_planes(&mut self, field: Option<&mut [f32]>, intensity: Option<&mut [f32]>);
}

/// A way to make an engine for a run (the CPU one by default, the GPU one when a head provides it).
pub type EngineBuilder = std::sync::Arc<dyn Fn(&crate::runs::RunSpec) -> Box<dyn WaveEngine> + Send + Sync>;

