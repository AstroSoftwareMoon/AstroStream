//! GPU compositor (wgpu): draws scenes, transitions and both canvases, and
//! converts the output to NV12 on the GPU so the CPU readback for the
//! encoder is only 1.5 bytes per pixel.
#![allow(dead_code)] // some accessors exist for diagnostics and tests

use super::frames::{CanvasFrame, Frame, OutputFrames, PixFmt, Slots};
use astro_core::model::{Id, Rect};
use eframe::wgpu;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// One quad to draw.
#[derive(Debug, Clone, Copy)]
pub struct DrawItem {
    pub source: Id,
    pub rect: Rect,
    /// Crop in source pixels (left, top, right, bottom).
    pub crop: [u32; 4],
    pub opacity: f32,
    pub mirror: bool,
}

/// What the program output shows this frame.
#[derive(Debug, Clone)]
pub enum ProgramDraw {
    Scene(Vec<DrawItem>),
    Transition {
        from: Vec<DrawItem>,
        to: Vec<DrawItem>,
        kind: u32,
        progress: f32,
    },
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ItemUniform {
    rect: [f32; 4],
    uv: [f32; 4],
    params: [f32; 4],
}

const UNIFORM_STRIDE: u64 = 256;
const MAX_DRAWS: u64 = 1024;

struct SourceTex {
    seq: u64,
    w: u32,
    h: u32,
    fmt: PixFmt,
    _t0: wgpu::Texture,
    _t1: Option<wgpu::Texture>,
    bind: wgpu::BindGroup,
}

#[derive(PartialEq, Eq)]
enum RbState {
    Free,
    /// Copy recorded, not yet submitted.
    Queued,
    /// Submitted, waiting for the map callback.
    Mapping,
}

struct Readback {
    buffer: wgpu::Buffer,
    ready: Arc<AtomicBool>,
    state: RbState,
}

/// GPU resources of one canvas.
struct CanvasTargets {
    w: u32,
    h: u32,
    program: wgpu::Texture,
    preview: wgpu::Texture,
    scratch_a: wgpu::Texture,
    scratch_b: wgpu::Texture,
    y: wgpu::Texture,
    uv: wgpu::Texture,
    program_bind: wgpu::BindGroup,
    transition_bind: wgpu::BindGroup,
    readbacks: Vec<Readback>,
    padded_row: u32,
}

/// Views for showing a canvas in the UI (sRGB views so egui displays the
/// stored gamma-encoded values unchanged).
#[derive(Clone)]
pub struct DisplayViews {
    pub program: wgpu::TextureView,
    pub preview: wgpu::TextureView,
    pub size: (u32, u32),
}

pub struct Compositor {
    device: wgpu::Device,
    queue: wgpu::Queue,
    item_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    uniform_bind: wgpu::BindGroup,
    pipe_rgba: wgpu::RenderPipeline,
    pipe_nv12: wgpu::RenderPipeline,
    pipe_transition: wgpu::RenderPipeline,
    pipe_y: wgpu::RenderPipeline,
    pipe_uv: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    dummy: wgpu::Texture,
    sources: HashMap<Id, SourceTex>,
    canvases: [Option<CanvasTargets>; 2],
    draws: Vec<ItemUniform>,
    seq: u64,
}

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const COLOR_SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn align(v: u32, a: u32) -> u32 {
    v.div_ceil(a) * a
}

impl Compositor {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astro-shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let item_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("item"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ItemUniform>() as u64
                    ),
                },
                count: None,
            }],
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("textures"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compositor"),
            bind_group_layouts: &[Some(&item_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let make =
            |vs: &str, fs: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fs),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let pipe_rgba = make("vs_item", "fs_rgba", COLOR, Some(blend));
        let pipe_nv12 = make("vs_item", "fs_nv12", COLOR, Some(blend));
        let pipe_transition = make("vs_quad", "fs_transition", COLOR, None);
        let pipe_y = make("vs_quad", "fs_y", wgpu::TextureFormat::R8Unorm, None);
        let pipe_uv = make("vs_quad", "fs_uv", wgpu::TextureFormat::Rg8Unorm, None);

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("items"),
            size: UNIFORM_STRIDE * MAX_DRAWS,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("items"),
            layout: &item_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<ItemUniform>() as u64),
                }),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let dummy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dummy"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            device,
            queue,
            item_layout,
            tex_layout,
            uniform,
            uniform_bind,
            pipe_rgba,
            pipe_nv12,
            pipe_transition,
            pipe_y,
            pipe_uv,
            sampler,
            dummy,
            sources: HashMap::new(),
            canvases: [None, None],
            draws: Vec::new(),
            seq: 0,
        }
    }

    /// Creates a compositor on its own headless device (tests).
    #[cfg(test)]
    pub fn headless() -> Option<Self> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("astro-headless"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .ok()?;
        Some(Self::new(device, queue))
    }

    fn texture(
        &self,
        label: &str,
        w: u32,
        h: u32,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
        srgb_view: bool,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: if srgb_view { &[COLOR_SRGB] } else { &[] },
        })
    }

    fn tex_bind(&self, a: &wgpu::Texture, b: Option<&wgpu::Texture>) -> wgpu::BindGroup {
        let va = a.create_view(&Default::default());
        let vb = b.unwrap_or(&self.dummy).create_view(&Default::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tex"),
            layout: &self.tex_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&va),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&vb),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    /// (Re)creates the targets of a canvas if its size changed. Returns true
    /// when the display views changed.
    pub fn ensure_canvas(&mut self, canvas: usize, w: u32, h: u32) -> bool {
        if let Some(c) = &self.canvases[canvas] {
            if c.w == w && c.h == h {
                return false;
            }
        }
        let rt = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let program = self.texture(
            "program",
            w,
            h,
            COLOR,
            rt | wgpu::TextureUsages::COPY_SRC,
            true,
        );
        let preview = self.texture("preview", w, h, COLOR, rt, true);
        let scratch_a = self.texture("scratch-a", w, h, COLOR, rt, false);
        let scratch_b = self.texture("scratch-b", w, h, COLOR, rt, false);
        let copy = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
        let y = self.texture("y", w, h, wgpu::TextureFormat::R8Unorm, copy, false);
        let uv = self.texture(
            "uv",
            w / 2,
            h / 2,
            wgpu::TextureFormat::Rg8Unorm,
            copy,
            false,
        );
        let padded_row = align(w, wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let size = padded_row as u64 * h as u64 + padded_row as u64 * (h / 2) as u64;
        let readbacks = (0..3)
            .map(|_| Readback {
                buffer: self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("readback"),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                ready: Arc::new(AtomicBool::new(false)),
                state: RbState::Free,
            })
            .collect();
        let program_bind = self.tex_bind(&program, None);
        let transition_bind = self.tex_bind(&scratch_a, Some(&scratch_b));
        self.canvases[canvas] = Some(CanvasTargets {
            w,
            h,
            program,
            preview,
            scratch_a,
            scratch_b,
            y,
            uv,
            program_bind,
            transition_bind,
            readbacks,
            padded_row,
        });
        true
    }

    pub fn display_views(&self, canvas: usize) -> Option<DisplayViews> {
        let c = self.canvases[canvas].as_ref()?;
        let view = |t: &wgpu::Texture| {
            t.create_view(&wgpu::TextureViewDescriptor {
                format: Some(COLOR_SRGB),
                ..Default::default()
            })
        };
        Some(DisplayViews {
            program: view(&c.program),
            preview: view(&c.preview),
            size: (c.w, c.h),
        })
    }

    /// Uploads new frames of the given sources; drops textures of sources
    /// that are no longer used.
    pub fn upload(&mut self, slots: &Slots, used: &[Id]) {
        self.sources.retain(|id, _| used.contains(id));
        for &id in used {
            let Some(slot) = slots.get(id) else { continue };
            let seq = slot.seq();
            if self.sources.get(&id).is_some_and(|t| t.seq == seq) {
                continue;
            }
            match slot.latest() {
                Some(frame) => self.upload_frame(id, seq, &frame),
                None => {
                    self.sources.remove(&id);
                }
            }
        }
    }

    fn upload_frame(&mut self, id: Id, seq: u64, f: &Frame) {
        let needs_new = match self.sources.get(&id) {
            Some(t) => t.w != f.w || t.h != f.h || t.fmt != f.fmt,
            None => true,
        };
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        if needs_new {
            let (t0, t1) = match f.fmt {
                PixFmt::Rgba => (self.texture("src", f.w, f.h, COLOR, usage, false), None),
                PixFmt::Nv12 => (
                    self.texture(
                        "src-y",
                        f.w,
                        f.h,
                        wgpu::TextureFormat::R8Unorm,
                        usage,
                        false,
                    ),
                    Some(self.texture(
                        "src-uv",
                        f.w / 2,
                        f.h / 2,
                        wgpu::TextureFormat::Rg8Unorm,
                        usage,
                        false,
                    )),
                ),
            };
            let bind = self.tex_bind(&t0, t1.as_ref());
            self.sources.insert(
                id,
                SourceTex {
                    seq,
                    w: f.w,
                    h: f.h,
                    fmt: f.fmt,
                    _t0: t0,
                    _t1: t1,
                    bind,
                },
            );
        }
        let t = self.sources.get_mut(&id).expect("just inserted");
        t.seq = seq;
        let write = |tex: &wgpu::Texture, data: &[u8], bpr: u32, w: u32, h: u32| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bpr),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        match f.fmt {
            PixFmt::Rgba => write(&t._t0, &f.data, f.w * 4, f.w, f.h),
            PixFmt::Nv12 => {
                let ysize = (f.w * f.h) as usize;
                if f.data.len() >= ysize + ysize / 2 {
                    write(&t._t0, &f.data[..ysize], f.w, f.w, f.h);
                    if let Some(uv) = &t._t1 {
                        write(uv, &f.data[ysize..ysize + ysize / 2], f.w, f.w / 2, f.h / 2);
                    }
                }
            }
        }
    }

    fn push_draw(&mut self, u: ItemUniform) -> Option<u32> {
        if self.draws.len() as u64 >= MAX_DRAWS {
            return None;
        }
        self.draws.push(u);
        Some(((self.draws.len() - 1) as u64 * UNIFORM_STRIDE) as u32)
    }

    fn item_uniform(&self, it: &DrawItem, cw: u32, ch: u32) -> Option<ItemUniform> {
        let t = self.sources.get(&it.source)?;
        let (cw, ch) = (cw as f32, ch as f32);
        let r = it.rect;
        let crop = astro_core::model::Crop {
            left: it.crop[0],
            top: it.crop[1],
            right: it.crop[2],
            bottom: it.crop[3],
        };
        let uv = astro_core::layout::crop_uv(&crop, t.w, t.h);
        Some(ItemUniform {
            rect: [
                r.x / cw * 2.0 - 1.0,
                1.0 - r.y / ch * 2.0,
                (r.x + r.w) / cw * 2.0 - 1.0,
                1.0 - (r.y + r.h) / ch * 2.0,
            ],
            uv,
            params: [
                it.opacity.clamp(0.0, 1.0),
                if it.mirror { 1.0 } else { 0.0 },
                0.0,
                0.0,
            ],
        })
    }

    fn full_quad(progress: f32, kind: f32) -> ItemUniform {
        ItemUniform {
            rect: [-1.0, 1.0, 1.0, -1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            params: [progress, kind, 0.0, 0.0],
        }
    }

    /// Records the draws of a scene into `target`.
    fn encode_scene(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        items: &[DrawItem],
        cw: u32,
        ch: u32,
    ) {
        let mut planned = Vec::new();
        for it in items {
            if let Some(u) = self.item_uniform(it, cw, ch) {
                if let Some(off) = self.push_draw(u) {
                    let t = &self.sources[&it.source];
                    planned.push((off, t.fmt, it.source));
                }
            }
        }
        let view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for (off, fmt, id) in planned {
            pass.set_pipeline(match fmt {
                PixFmt::Rgba => &self.pipe_rgba,
                PixFmt::Nv12 => &self.pipe_nv12,
            });
            pass.set_bind_group(0, &self.uniform_bind, &[off]);
            pass.set_bind_group(1, &self.sources[&id].bind, &[]);
            pass.draw(0..4, 0..1);
        }
    }

    fn encode_fullscreen(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        pipe: u8,
        bind: &wgpu::BindGroup,
        params: ItemUniform,
    ) {
        let Some(off) = self.push_draw(params) else {
            return;
        };
        let view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fullscreen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(match pipe {
            0 => &self.pipe_transition,
            1 => &self.pipe_y,
            _ => &self.pipe_uv,
        });
        pass.set_bind_group(0, &self.uniform_bind, &[off]);
        pass.set_bind_group(1, bind, &[]);
        pass.draw(0..4, 0..1);
    }

    /// Renders one frame of one canvas. `preview` is drawn only in studio
    /// mode. With `readback`, an NV12 copy is queued for the encoders.
    pub fn render_canvas(
        &mut self,
        canvas: usize,
        program: &ProgramDraw,
        preview: Option<&[DrawItem]>,
        readback: bool,
    ) -> Option<wgpu::CommandBuffer> {
        let c = self.canvases[canvas].as_ref()?;
        let (w, h) = (c.w, c.h);
        let program_tex = c.program.clone();
        let preview_tex = c.preview.clone();
        let scratch_a = c.scratch_a.clone();
        let scratch_b = c.scratch_b.clone();
        let transition_bind = c.transition_bind.clone();
        let program_bind = c.program_bind.clone();
        let y_tex = c.y.clone();
        let uv_tex = c.uv.clone();

        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        match program {
            ProgramDraw::Scene(items) => self.encode_scene(&mut enc, &program_tex, items, w, h),
            ProgramDraw::Transition {
                from,
                to,
                kind,
                progress,
            } => {
                self.encode_scene(&mut enc, &scratch_a, from, w, h);
                self.encode_scene(&mut enc, &scratch_b, to, w, h);
                self.encode_fullscreen(
                    &mut enc,
                    &program_tex,
                    0,
                    &transition_bind,
                    Self::full_quad(*progress, *kind as f32),
                );
            }
        }
        if let Some(items) = preview {
            self.encode_scene(&mut enc, &preview_tex, items, w, h);
        }
        if readback {
            self.encode_fullscreen(
                &mut enc,
                &y_tex,
                1,
                &program_bind,
                Self::full_quad(0.0, 0.0),
            );
            self.encode_fullscreen(
                &mut enc,
                &uv_tex,
                2,
                &program_bind,
                Self::full_quad(0.0, 0.0),
            );
            let c = self.canvases[canvas].as_mut().expect("canvas exists");
            if let Some(rb) = c.readbacks.iter_mut().find(|r| r.state == RbState::Free) {
                let pr = c.padded_row;
                let copy = |enc: &mut wgpu::CommandEncoder,
                            tex: &wgpu::Texture,
                            offset: u64,
                            w: u32,
                            h: u32| {
                    enc.copy_texture_to_buffer(
                        wgpu::TexelCopyTextureInfo {
                            texture: tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::TexelCopyBufferInfo {
                            buffer: &rb.buffer,
                            layout: wgpu::TexelCopyBufferLayout {
                                offset,
                                bytes_per_row: Some(pr),
                                rows_per_image: Some(h),
                            },
                        },
                        wgpu::Extent3d {
                            width: w,
                            height: h,
                            depth_or_array_layers: 1,
                        },
                    );
                };
                copy(&mut enc, &y_tex, 0, w, h);
                copy(&mut enc, &uv_tex, pr as u64 * h as u64, w / 2, h / 2);
                rb.state = RbState::Queued;
                rb.ready.store(false, Ordering::SeqCst);
                // Mapping is requested right after submit.
            }
        }
        Some(enc.finish())
    }

    /// Writes all queued uniforms; call before submitting the frame's
    /// command buffers.
    pub fn flush_uniforms(&mut self) {
        if self.draws.is_empty() {
            return;
        }
        let mut bytes = vec![0u8; self.draws.len() * UNIFORM_STRIDE as usize];
        for (i, d) in self.draws.iter().enumerate() {
            let off = i * UNIFORM_STRIDE as usize;
            bytes[off..off + std::mem::size_of::<ItemUniform>()]
                .copy_from_slice(bytemuck::bytes_of(d));
        }
        self.queue.write_buffer(&self.uniform, 0, &bytes);
        self.draws.clear();
    }

    pub fn submit(&mut self, cmds: Vec<wgpu::CommandBuffer>) {
        self.flush_uniforms();
        self.queue.submit(cmds);
        // Request mapping of the readbacks just queued.
        for c in self.canvases.iter_mut().flatten() {
            for rb in &mut c.readbacks {
                if rb.state == RbState::Queued {
                    let flag = rb.ready.clone();
                    rb.buffer
                        .slice(..)
                        .map_async(wgpu::MapMode::Read, move |r| {
                            if r.is_ok() {
                                flag.store(true, Ordering::SeqCst);
                            }
                        });
                    rb.state = RbState::Mapping;
                }
            }
        }
    }

    /// Collects finished readbacks into `out`. With `wait`, blocks until the
    /// GPU is done (tests).
    pub fn collect(&mut self, out: &OutputFrames, wait: bool) {
        let poll = if wait {
            wgpu::PollType::wait_indefinitely()
        } else {
            wgpu::PollType::Poll
        };
        let _ = self.device.poll(poll);
        for (ci, c) in self.canvases.iter_mut().enumerate() {
            let Some(c) = c else { continue };
            let (w, h, pr) = (c.w as usize, c.h as usize, c.padded_row as usize);
            for rb in &mut c.readbacks {
                if !(rb.state == RbState::Mapping && rb.ready.load(Ordering::SeqCst)) {
                    continue;
                }
                let mut data = vec![0u8; w * h * 3 / 2];
                if let Ok(view) = rb.buffer.slice(..).get_mapped_range() {
                    for row in 0..h {
                        data[row * w..row * w + w].copy_from_slice(&view[row * pr..row * pr + w]);
                    }
                    let uv_src = pr * h;
                    let uv_dst = w * h;
                    for row in 0..h / 2 {
                        let s = uv_src + row * pr;
                        data[uv_dst + row * w..uv_dst + row * w + w]
                            .copy_from_slice(&view[s..s + w]);
                    }
                }
                rb.buffer.unmap();
                rb.state = RbState::Free;
                rb.ready.store(false, Ordering::SeqCst);
                self.seq += 1;
                *out.canvases[ci].lock() = Some(CanvasFrame {
                    data: Arc::new(data),
                    seq: self.seq,
                });
            }
        }
    }

    pub fn has_canvas(&self, canvas: usize) -> bool {
        self.canvases[canvas].is_some()
    }

    pub fn drop_canvas(&mut self, canvas: usize) {
        self.canvases[canvas] = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::frames::SourceSlot;

    fn setup() -> Option<(Compositor, Slots, OutputFrames)> {
        let c = Compositor::headless();
        if c.is_none() {
            eprintln!(
                "no GPU adapter available; compositor tests need one (install mesa-vulkan-drivers)"
            );
        }
        Some((c?, Slots::default(), OutputFrames::default()))
    }

    fn render(
        c: &mut Compositor,
        slots: &Slots,
        out: &OutputFrames,
        ids: &[Id],
        prog: ProgramDraw,
    ) -> Vec<u8> {
        c.upload(slots, ids);
        let cmd = c.render_canvas(0, &prog, None, true).unwrap();
        c.submit(vec![cmd]);
        c.collect(out, true);
        out.latest(0).expect("frame read back").0.to_vec()
    }

    #[test]
    fn composites_and_converts_to_nv12() {
        let Some((mut c, slots, out)) = setup() else {
            return;
        };
        c.ensure_canvas(0, 64, 32);
        let white: Arc<SourceSlot> = slots.get_or_create(1);
        white.publish(Frame::solid(8, 8, [255, 255, 255, 255]));
        // White quad on the left half, black background on the right.
        let item = DrawItem {
            source: 1,
            rect: Rect::new(0.0, 0.0, 32.0, 32.0),
            crop: [0; 4],
            opacity: 1.0,
            mirror: false,
        };
        let nv12 = render(&mut c, &slots, &out, &[1], ProgramDraw::Scene(vec![item]));
        assert_eq!(nv12.len(), 64 * 32 * 3 / 2);
        let y = |x: usize, yy: usize| nv12[yy * 64 + x];
        assert!((y(5, 5) as i32 - 235).abs() <= 1, "white luma {}", y(5, 5));
        assert!(
            (y(50, 20) as i32 - 16).abs() <= 1,
            "black luma {}",
            y(50, 20)
        );
        let uv = &nv12[64 * 32..];
        assert!((uv[0] as i32 - 128).abs() <= 1 && (uv[1] as i32 - 128).abs() <= 1);
    }

    #[test]
    fn nv12_sources_and_opacity_and_transitions() {
        let Some((mut c, slots, out)) = setup() else {
            return;
        };
        c.ensure_canvas(0, 32, 32);
        // Full-range NV12 mid-grey source.
        let grey = slots.get_or_create(2);
        let mut data = vec![128u8; 16 * 16];
        data.extend(vec![128u8; 16 * 8]);
        grey.publish(Frame {
            w: 16,
            h: 16,
            fmt: PixFmt::Nv12,
            data,
        });
        let red = slots.get_or_create(3);
        red.publish(Frame::solid(4, 4, [255, 0, 0, 255]));
        let full = |id, opacity| DrawItem {
            source: id,
            rect: Rect::new(0.0, 0.0, 32.0, 32.0),
            crop: [0; 4],
            opacity,
            mirror: false,
        };
        let nv12 = render(
            &mut c,
            &slots,
            &out,
            &[2, 3],
            ProgramDraw::Scene(vec![full(2, 1.0)]),
        );
        let expected = 16.0 + 219.0 * (128.0 / 255.0);
        assert!(
            (nv12[100] as f32 - expected).abs() <= 2.0,
            "grey luma {}",
            nv12[100]
        );

        // 50 % fade between grey and red: Cr must be above neutral.
        let prog = ProgramDraw::Transition {
            from: vec![full(2, 1.0)],
            to: vec![full(3, 1.0)],
            kind: 1,
            progress: 0.5,
        };
        let nv12 = render(&mut c, &slots, &out, &[2, 3], prog);
        let cr = nv12[32 * 32 + 1];
        assert!(cr > 160, "cr {cr}");

        // Cut at progress < 0.5 shows the outgoing scene only.
        let prog = ProgramDraw::Transition {
            from: vec![full(2, 1.0)],
            to: vec![full(3, 1.0)],
            kind: 0,
            progress: 0.2,
        };
        let nv12 = render(&mut c, &slots, &out, &[2, 3], prog);
        assert!((nv12[32 * 32 + 1] as i32 - 128).abs() <= 2);

        // Opacity 0 → background stays black.
        let nv12 = render(
            &mut c,
            &slots,
            &out,
            &[3],
            ProgramDraw::Scene(vec![full(3, 0.0)]),
        );
        assert!((nv12[10] as i32 - 16).abs() <= 1);
    }

    #[test]
    fn readback_handles_unaligned_widths() {
        let Some((mut c, slots, out)) = setup() else {
            return;
        };
        // 1920 is not a multiple of 256: rows must be repacked.
        c.ensure_canvas(0, 1920, 8);
        let s = slots.get_or_create(9);
        s.publish(Frame::solid(2, 2, [255, 255, 255, 255]));
        let item = DrawItem {
            source: 9,
            rect: Rect::new(1900.0, 0.0, 20.0, 8.0),
            crop: [0; 4],
            opacity: 1.0,
            mirror: false,
        };
        let nv12 = render(&mut c, &slots, &out, &[9], ProgramDraw::Scene(vec![item]));
        assert_eq!(nv12.len(), 1920 * 8 * 3 / 2);
        for row in 0..8 {
            assert!(nv12[row * 1920 + 1910] > 230, "row {row}");
            assert!(nv12[row * 1920 + 100] < 20, "row {row}");
        }
    }
}
