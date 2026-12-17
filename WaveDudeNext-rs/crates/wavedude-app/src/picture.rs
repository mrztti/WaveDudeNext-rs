//! Frames on the screen, drawn by the GPU: the frame's palette indices go up as an 8-bit texture and a shader
//! colours them through the palette, filters them and blends the scene outline in. No pixel is coloured on the
//! CPU, and a picture costs one byte per pixel of upload.

use bytemuck::{Pod, Zeroable};
use eframe::egui;
use eframe::egui_wgpu::{self, wgpu, CallbackTrait};
use std::sync::Arc;
use wavedude_core::engine::Frame;
use wavedude_core::rendering::ColorLut;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    dims: [f32; 2],
    gain: f32,
    srgb_target: f32,
    /// The part of the picture shown: its top-left corner and its size, as shares of the whole.
    uv_min: [f32; 2],
    uv_size: [f32; 2],
}

struct LayerGpu {
    dims: (u32, u32),
    indices: wgpu::Texture,
    palette: wgpu::Texture,
    outline: wgpu::Texture,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    plane_key: u64,
    palette_key: u64,
    outline_key: u64,
}

/// Pipeline and per-picture textures, kept in egui's callback resources.
pub struct PictureResources {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    srgb_target: bool,
    layers: [Option<LayerGpu>; 2],
}

impl PictureResources {
    pub fn install(rs: &egui_wgpu::RenderState) {
        let device = &rs.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("picture"),
            source: wgpu::ShaderSource::Wgsl(include_str!("picture.wgsl").into()),
        });
        let tex = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("picture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex(1, wgpu::TextureSampleType::Uint),
                tex(2, wgpu::TextureSampleType::Float { filterable: false }),
                tex(3, wgpu::TextureSampleType::Uint),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("picture"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("picture"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(rs.target_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        rs.renderer
            .write()
            .callback_resources
            .insert(PictureResources {
                pipeline,
                layout,
                srgb_target: rs.target_format.is_srgb(),
                layers: [None, None],
            });
    }

    fn texture(
        device: &wgpu::Device,
        label: &str,
        w: u32,
        h: u32,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    fn layer(&mut self, device: &wgpu::Device, layer: usize, dims: (u32, u32)) -> &mut LayerGpu {
        let stale = self.layers[layer]
            .as_ref()
            .map(|l| l.dims != dims)
            .unwrap_or(true);
        if stale {
            let indices = Self::texture(
                device,
                "indices",
                dims.0,
                dims.1,
                wgpu::TextureFormat::R8Uint,
            );
            let palette = Self::texture(device, "palette", 256, 1, wgpu::TextureFormat::Rgba8Unorm);
            let outline = Self::texture(
                device,
                "outline",
                dims.0,
                dims.1,
                wgpu::TextureFormat::R8Uint,
            );
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("picture"),
                size: std::mem::size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let view = |t: &wgpu::Texture| t.create_view(&Default::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("picture"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view(&indices)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&view(&palette)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&view(&outline)),
                    },
                ],
            });
            self.layers[layer] = Some(LayerGpu {
                dims,
                indices,
                palette,
                outline,
                uniform,
                bind_group,
                plane_key: 0,
                palette_key: 0,
                outline_key: 0,
            });
        }
        self.layers[layer].as_mut().expect("layer")
    }
}

fn write_plane(
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    bytes: &[u8],
    w: u32,
    h: u32,
    bytes_per_pixel: u32,
) {
    queue.write_texture(
        tex.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * bytes_per_pixel),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

/// What one picture needs to be drawn; identical keys mean identical data, so nothing is uploaded again.
pub struct PictureCallback {
    pub layer: usize,
    pub frame: Arc<Frame>,
    pub dims: (u32, u32),
    pub plane_key: u64,
    pub lut: Arc<ColorLut>,
    pub lut_key: u64,
    /// The scene outline at the frame's size (empty: none).
    pub outline: Arc<Vec<u8>>,
    pub outline_key: u64,
    pub outline_gain: f32,
    /// The part of the picture the callback's rectangle shows: (left, top, right, bottom) as shares of the whole.
    pub uv: [f32; 4],
}

impl CallbackTrait for PictureCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = resources.get_mut::<PictureResources>() else {
            return Vec::new();
        };
        let srgb = res.srgb_target;
        let (w, h) = self.dims;
        let l = res.layer(device, self.layer, self.dims);
        if l.plane_key != self.plane_key {
            let plane: Option<&[u8]> = if self.layer == 0 {
                Some(&self.frame.field)
            } else {
                self.frame.intensity.as_deref()
            };
            if let Some(p) = plane.filter(|p| p.len() == (w * h) as usize) {
                write_plane(queue, &l.indices, p, w, h, 1);
            }
            l.plane_key = self.plane_key;
        }
        if l.palette_key != self.lut_key {
            let mut rgba = vec![255u8; 256 * 4];
            for (i, c) in self.lut.colors.iter().enumerate().take(256) {
                rgba[i * 4..i * 4 + 3].copy_from_slice(c);
            }
            write_plane(queue, &l.palette, &rgba, 256, 1, 4);
            l.palette_key = self.lut_key;
        }
        if l.outline_key != self.outline_key {
            if self.outline.len() == (w * h) as usize {
                write_plane(queue, &l.outline, &self.outline, w, h, 1);
            } else {
                write_plane(queue, &l.outline, &vec![0u8; (w * h) as usize], w, h, 1);
            }
            l.outline_key = self.outline_key;
        }
        let u = Uniform {
            dims: [w as f32, h as f32],
            gain: self.outline_gain,
            srgb_target: if srgb { 1.0 } else { 0.0 },
            uv_min: [self.uv[0], self.uv[1]],
            uv_size: [self.uv[2] - self.uv[0], self.uv[3] - self.uv[1]],
        };
        queue.write_buffer(&l.uniform, 0, bytemuck::bytes_of(&u));
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(res) = resources.get::<PictureResources>() else {
            return;
        };
        let Some(l) = &res.layers[self.layer] else {
            return;
        };
        pass.set_pipeline(&res.pipeline);
        pass.set_bind_group(0, &l.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
