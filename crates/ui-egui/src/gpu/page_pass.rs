//! The page pass: every page, and flat fills, as tinted quads.

use std::sync::{Arc, OnceLock};

use eframe::egui_wgpu::{self, CallbackResources, ScreenDescriptor, wgpu};
use egui::{Color32, Pos2, Rect};
use mareader_appearance::{Blend, PageTone};

use super::buffers::{FrameStaging, INSTANCE, TONE_BYTES};

/// A page raster on the GPU, ready to bind.
#[derive(Debug)]
pub struct GpuPage {
    pub(super) bind_group: wgpu::BindGroup,
    /// The same texture bound as a backdrop picture (group 2).
    pub(super) backdrop_group: wgpu::BindGroup,
    _texture: wgpu::Texture,
    _ground: Option<wgpu::Texture>,
    /// The raster's own dominant paper, when its opaque pixels establish one.
    pub(crate) paper: Option<[f32; 3]>,
}

/// One quad: a page, or a flat fill when `texture` is none.
#[derive(Clone, Debug)]
pub struct Quad {
    pub rect: Rect,
    /// What clips it on screen: its pane's scroll area.
    pub clip: Rect,
    pub tint: Color32,
    pub texture: Option<Arc<GpuPage>>,
    /// Its pane's theme; fills keep [`PageTone::NONE`].
    pub tone: PageTone,
    /// Where its pattern starts: one per pane, so pages share one sheet.
    pub anchor: Anchor,
    /// The rounded rect it shows within: its own, or its pane's.
    pub round: Rect,
    /// That rect's corner radius in points; 0 keeps it square.
    pub radius: f32,
    /// The pane picture on the sheet quad, when its tone asks for one.
    pub backdrop: Option<Arc<GpuPage>>,
    /// This quad's rect in page uv (tiles carry their slice of the page).
    pub page_uv: [f32; 4],
    /// Knock-out: paper colour and tolerance; zero width disables it.
    pub knock: [f32; 4],
}

/// A pattern's origin on screen, and its points per page point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub origin: Pos2,
    pub zoom: f32,
}

impl Anchor {
    /// The page drawn in `rect`, `width` page points wide.
    pub fn page(rect: Rect, width: f32) -> Self {
        Self {
            origin: rect.min,
            zoom: rect.width() / width.max(1e-3),
        }
    }
}

impl Quad {
    pub fn fill(rect: Rect, colour: Color32) -> Self {
        Self {
            rect,
            clip: rect,
            tint: colour,
            texture: None,
            tone: PageTone::NONE,
            anchor: Anchor {
                origin: rect.min,
                zoom: 1.0,
            },
            round: rect,
            radius: 0.0,
            backdrop: None,
            page_uv: [0.0, 0.0, 1.0, 1.0],
            knock: [1.0, 1.0, 1.0, 0.0],
        }
    }

    /// The paper behind a pane's pages: a backdrop `tone` over white.
    pub fn backdrop(rect: Rect, radius: f32, tone: PageTone, anchor: Anchor) -> Self {
        Self {
            rect,
            clip: rect,
            tint: Color32::WHITE,
            texture: None,
            tone,
            anchor,
            round: rect,
            radius,
            backdrop: None,
            page_uv: [0.0, 0.0, 1.0, 1.0],
            knock: [1.0, 1.0, 1.0, 0.0],
        }
    }

    /// A page raster, or a blank page while none is drawn, themed by `tone`.
    pub fn page(
        (rect, clip): (Rect, Rect),
        texture: Option<Arc<GpuPage>>,
        tone: PageTone,
        anchor: Anchor,
    ) -> Self {
        Self {
            rect,
            clip,
            tint: Color32::WHITE,
            texture,
            tone,
            anchor,
            round: rect,
            radius: 0.0,
            backdrop: None,
            page_uv: [0.0, 0.0, 1.0, 1.0],
            knock: [1.0, 1.0, 1.0, 0.0],
        }
    }

    /// Hides what falls outside `frame`'s rounded corners.
    pub fn round_to(&mut self, frame: Rect, radius: f32) {
        self.round = frame;
        self.radius = radius;
    }
}

/// Pipelines and shared bindings; one per renderer.
#[derive(Debug)]
pub struct PagePass {
    /// Draws to the screen, and to the glass strip at a fraction of it.
    pub(super) screen: wgpu::RenderPipeline,
    pub(super) strip: wgpu::RenderPipeline,
    /// Highlighter fills under the ink: multiplied, or screened on dark.
    multiply: wgpu::RenderPipeline,
    lighten: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    pub(super) tone_layout: wgpu::BindGroupLayout,
    backdrop_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// A white texel: flat fills are white tinted.
    white: GpuPage,
    pub format: wgpu::TextureFormat,
}

/// Lattice noise, prepended to the shaders that grain.
pub(super) const NOISE: &str = include_str!("noise.wgsl");

/// Raster bytes per pixel; RGBA8 throughout.
const TEXEL: u32 = 4;

impl PagePass {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let linear = format!("const LINEAR: bool = {};\n", format.is_srgb());
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("page pass"),
            source: wgpu::ShaderSource::Wgsl((linear + NOISE + include_str!("page.wgsl")).into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("page"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let tone_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("page tone"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(TONE_BYTES),
                },
                count: None,
            }],
        });
        let backdrop_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("page backdrop"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("page pass"),
            bind_group_layouts: &[Some(&layout), Some(&tone_layout), Some(&backdrop_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: INSTANCE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32,
                            4 => Float32x3, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("page"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = upload(
            device,
            queue,
            (&layout, &backdrop_layout, &sampler),
            [1, 1],
            &[255u8; 4],
            None,
        );
        Self {
            screen: pipeline("fs", wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            strip: pipeline("fs_strip", wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            multiply: pipeline(
                "fs",
                under(wgpu::BlendFactor::Dst, wgpu::BlendFactor::OneMinusSrcAlpha),
            ),
            lighten: pipeline(
                "fs",
                under(wgpu::BlendFactor::OneMinusDst, wgpu::BlendFactor::One),
            ),
            layout,
            tone_layout,
            backdrop_layout,
            sampler,
            white,
            format,
        }
    }

    /// Uploads an RGBA8 raster; none if the bytes don't match the size.
    pub fn texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        pixels: &[u8],
        ground: Option<([u32; 2], &[u8])>,
    ) -> Option<GpuPage> {
        let row = width.checked_mul(TEXEL)?;
        if width == 0 || height == 0 || pixels.len() != (row as usize) * (height as usize) {
            return None;
        }
        let ground = ground.filter(|([gw, gh], bytes)| {
            *gw > 0 && *gh > 0 && bytes.len() == (*gw as usize) * (*gh as usize) * (TEXEL as usize)
        });
        let bind = (&self.layout, &self.backdrop_layout, &self.sampler);
        Some(upload(device, queue, bind, [width, height], pixels, ground))
    }

    /// Draws `quads` from instance `first` with per-quad tone `offsets`.
    pub(super) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (instances, tones): (&wgpu::Buffer, &wgpu::BindGroup),
        (first, offsets): (u32, &[u32]),
        quads: &[Quad],
        scissor: impl Fn(Rect) -> Option<[u32; 4]>,
    ) {
        // wgpu refuses a slice of an empty buffer.
        if quads.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, instances.slice(..));
        for ((i, quad), offset) in (first..).zip(quads).zip(offsets) {
            let Some([x, y, w, h]) = scissor(quad.clip) else {
                continue;
            };
            pass.set_scissor_rect(x, y, w, h);
            let group = quad
                .texture
                .as_ref()
                .map_or(&self.white.bind_group, |t| &t.bind_group);
            pass.set_bind_group(0, group, &[]);
            pass.set_bind_group(1, tones, &[*offset]);
            let back = quad
                .backdrop
                .as_ref()
                .map_or(&self.white.backdrop_group, |t| &t.backdrop_group);
            pass.set_bind_group(2, back, &[]);
            pass.draw(0..4, i..i + 1);
        }
    }
}

/// A premultiplied fill `c·a` blended as `c·a·src + dst·dst_factor`.
fn under(src: wgpu::BlendFactor, dst: wgpu::BlendFactor) -> wgpu::BlendState {
    let keep = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: src,
            dst_factor: dst,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: keep,
    }
}

/// Uploads checked RGBA8 bytes of `[width, height]`.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    (layout, backdrop_layout, sampler): (
        &wgpu::BindGroupLayout,
        &wgpu::BindGroupLayout,
        &wgpu::Sampler,
    ),
    [width, height]: [u32; 2],
    pixels: &[u8],
    ground: Option<([u32; 2], &[u8])>,
) -> GpuPage {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("page"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * TEXEL),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let (ground_texture, ground_view) = match ground {
        Some(([gw, gh], bytes)) => {
            let gsize = wgpu::Extent3d {
                width: gw,
                height: gh,
                depth_or_array_layers: 1,
            };
            let gt = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("page ground"),
                size: gsize,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &gt,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(gw * TEXEL),
                    rows_per_image: Some(gh),
                },
                gsize,
            );
            let gv = gt.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(gt), gv)
        }
        None => (None, view.clone()),
    };
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("page"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    let backdrop_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("page backdrop"),
        layout: backdrop_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&ground_view),
            },
        ],
    });
    GpuPage {
        bind_group,
        backdrop_group,
        _texture: texture,
        _ground: ground_texture,
        paper: None,
    }
}

/// Scissor in a target of `px` pixels spanning `area`; none if empty.
pub(super) fn scissor(clip: Rect, area: Rect, px: [u32; 2]) -> Option<[u32; 4]> {
    let scale = egui::vec2(px[0] as f32, px[1] as f32) / area.size().max(egui::vec2(1.0, 1.0));
    let r = clip.intersect(area);
    if !r.is_positive() {
        return None;
    }
    let min = ((r.min - area.min) * scale).floor();
    let max = ((r.max - area.min) * scale)
        .ceil()
        .min(egui::vec2(px[0] as f32, px[1] as f32));
    let (x, y) = (min.x.max(0.0) as u32, min.y.max(0.0) as u32);
    let (w, h) = (
        (max.x as u32).saturating_sub(x),
        (max.y as u32).saturating_sub(y),
    );
    (w > 0 && h > 0).then_some([x, y, w, h])
}

struct Prepared {
    first: u32,
    offsets: Vec<u32>,
    area: Rect,
    px: [u32; 2],
}

/// One pane's pages, drawn into egui's pass.
pub struct PagesCallback {
    pass: Arc<PagePass>,
    quads: Vec<Quad>,
    /// Set for highlighter fills: how they meet the page.
    under: Option<Blend>,
    prepared: OnceLock<Prepared>,
}

impl PagesCallback {
    pub fn shape(pass: Arc<PagePass>, clip: Rect, quads: Vec<Quad>) -> egui::Shape {
        Self::with(pass, clip, quads, None)
    }

    /// Highlighter fills, `blend`ed under the ink already drawn.
    pub fn marks(pass: Arc<PagePass>, clip: Rect, quads: Vec<Quad>, blend: Blend) -> egui::Shape {
        Self::with(pass, clip, quads, Some(blend))
    }

    fn with(
        pass: Arc<PagePass>,
        clip: Rect,
        quads: Vec<Quad>,
        under: Option<Blend>,
    ) -> egui::Shape {
        let callback = Self {
            pass,
            quads,
            under,
            prepared: OnceLock::new(),
        };
        egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(clip, callback))
    }
}

impl egui_wgpu::CallbackTrait for PagesCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        screen: &ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let px = screen.size_in_pixels;
        let ppp = screen.pixels_per_point;
        let area = Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(px[0] as f32, px[1] as f32) / ppp,
        );
        if resources.get::<FrameStaging>().is_none() {
            resources.insert(FrameStaging::default());
        }
        if let Some(staging) = resources.get_mut::<FrameStaging>() {
            let (first, offsets) = staging.stage(device, &self.quads, area);
            let _ = self.prepared.set(Prepared {
                first,
                offsets,
                area,
                px,
            });
        }
        Vec::new()
    }

    fn finish_prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(staging) = resources.get_mut::<FrameStaging>() {
            staging.upload_once(device, queue, &self.pass.tone_layout);
        }
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(prepared) = self.prepared.get() else {
            return;
        };
        let Some(gpu) = resources.get::<FrameStaging>().and_then(FrameStaging::gpu) else {
            return;
        };
        // egui's clamped viewport squashes pages hanging off screen.
        pass.set_viewport(
            0.0,
            0.0,
            prepared.px[0] as f32,
            prepared.px[1] as f32,
            0.0,
            1.0,
        );
        let pipeline = match self.under {
            None => &self.pass.screen,
            Some(Blend::Screen) => &self.pass.lighten,
            Some(_) => &self.pass.multiply,
        };
        pass.set_pipeline(pipeline);
        let clip = info.clip_rect;
        self.pass.draw(
            pass,
            gpu,
            (prepared.first, &prepared.offsets),
            &self.quads,
            |q| scissor(q.intersect(clip), prepared.area, prepared.px),
        );
    }
}
