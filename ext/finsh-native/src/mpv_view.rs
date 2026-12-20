//! NSH `GpuRenderer` ("finsh/mpv") that renders `libmpv` video frames into a `wgpu` texture.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use finsh_player::{MpvEngine, MpvEvent};
use nsh_core::JsonValue;
use nsh_gpu::{GpuContext, GpuFrame, GpuRenderer, wgpu};

const FULLSCREEN_WGSL: &str = r"
struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(2.0, 0.0),
    );
    var out: VertexOut;
    out.pos = vec4<f32>(positions[idx], 0.0, 1.0);
    out.uv = uvs[idx];
    return out;
}

@group(0) @binding(0) var t_video: texture_2d<f32>;
@group(0) @binding(1) var s_video: sampler;

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let color = textureSample(t_video, s_video, in.uv);
    return vec4<f32>(color.rgb, 1.0);
}
";

#[cfg(not(target_arch = "wasm32"))]
struct GpuPipelineState {
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
    texture: Option<wgpu::Texture>,
    bind_group: Option<wgpu::BindGroup>,
    tex_size: (u32, u32),
}

#[cfg(not(target_arch = "wasm32"))]
impl GpuPipelineState {
    fn new(device: &wgpu::Device) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("finsh-mpv-bgl"),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("finsh-mpv-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            bind_group_layout,
            sampler,
            pipeline: None,
            pipeline_format: None,
            texture: None,
            bind_group: None,
            tex_size: (0, 0),
        }
    }

    fn ensure_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.pipeline_format == Some(format) {
            return;
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("finsh-mpv-shader"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_WGSL.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("finsh-mpv-layout"),
            bind_group_layouts: &[Some(&self.bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("finsh-mpv-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipeline = Some(pipeline);
        self.pipeline_format = Some(format);
    }

    fn ensure_texture(&mut self, device: &wgpu::Device, width: u32, height: u32) -> bool {
        if self.texture.is_some() && self.tex_size == (width, height) {
            return false;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("finsh-mpv-frame"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("finsh-mpv-bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.texture = Some(texture);
        self.bind_group = Some(bind_group);
        self.tex_size = (width, height);
        true
    }
}

/// Native `libmpv` video renderer mounted by TSX via `gpuView("finsh/mpv", ...)`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct MpvGpuRenderer {
    engine: Option<MpvEngine>,
    init_error: Option<String>,
    gpu: Option<GpuPipelineState>,
    rgba: Vec<u8>,
    src: String,
    src_dirty: bool,
    start_sec: Option<f64>,
    paused: bool,
    last_seek_seq: i64,
    subtitle_url: Option<String>,
    last_progress: Duration,
}

#[cfg(not(target_arch = "wasm32"))]
impl MpvGpuRenderer {
    pub(crate) fn new() -> Self {
        let (engine, init_error) = match MpvEngine::new() {
            Ok(engine) => (Some(engine), None),
            Err(err) => (None, Some(err.to_string())),
        };
        Self {
            engine,
            init_error,
            gpu: None,
            rgba: Vec::new(),
            src: String::new(),
            src_dirty: false,
            start_sec: None,
            paused: false,
            last_seek_seq: 0,
            subtitle_url: None,
            last_progress: Duration::ZERO,
        }
    }

    fn emit_events(&mut self, frame: &mut GpuFrame<'_>) {
        if let Some(err) = self.init_error.take() {
            frame.emit("error", serde_json::json!({ "message": err }));
            return;
        }
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        for ev in engine.poll_events() {
            match ev {
                MpvEvent::Loaded { duration_secs } => {
                    frame.emit("load", serde_json::json!({ "duration": duration_secs }));
                }
                MpvEvent::Ended => {
                    frame.emit("end", serde_json::json!({}));
                }
                MpvEvent::Error(message) => {
                    frame.emit("error", serde_json::json!({ "message": message }));
                }
            }
        }
        let now = frame.time();
        if !self.src.is_empty()
            && now.saturating_sub(self.last_progress) >= Duration::from_millis(250)
        {
            self.last_progress = now;
            let (pos, dur) = engine.timing_secs();
            if pos > 0.0 || dur > 0.0 {
                frame.emit(
                    "progress",
                    serde_json::json!({ "currentTime": pos, "duration": dur }),
                );
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl GpuRenderer for MpvGpuRenderer {
    fn prepare(&mut self, cx: &GpuContext<'_>) {
        self.gpu = Some(GpuPipelineState::new(cx.device()));
        if let Some(engine) = self.engine.as_mut() {
            let waker = cx.waker();
            engine.set_update_callback(Arc::new(move || waker.wake()));
        }
    }

    fn set_prop(&mut self, name: &str, value: Option<&JsonValue>) {
        match name {
            "startSec" => {
                self.start_sec = value.and_then(JsonValue::as_f64).filter(|s| *s > 0.0);
            }
            "src" => {
                let next = value.and_then(JsonValue::as_str).unwrap_or("").to_owned();
                if next != self.src {
                    self.src = next;
                    self.src_dirty = true;
                }
            }
            "paused" => {
                let paused = value.and_then(JsonValue::as_bool).unwrap_or(false);
                self.paused = paused;
                if let Some(engine) = self.engine.as_mut() {
                    drop(engine.set_paused(paused));
                }
            }
            "muted" => {
                let muted = value.and_then(JsonValue::as_bool).unwrap_or(false);
                if let Some(engine) = self.engine.as_ref() {
                    drop(engine.set_muted(muted));
                }
            }
            "volume" => {
                if let Some(vol) = value.and_then(JsonValue::as_f64)
                    && let Some(engine) = self.engine.as_ref()
                {
                    drop(engine.set_volume(vol));
                }
            }
            "seek" => {
                if let Some(obj) = value.and_then(JsonValue::as_object)
                    && let Some(seq) = obj.get("seq").and_then(JsonValue::as_i64)
                    && seq != self.last_seek_seq
                    && let Some(secs) = obj.get("seconds").and_then(JsonValue::as_f64)
                {
                    self.last_seek_seq = seq;
                    if let Some(engine) = self.engine.as_mut() {
                        drop(engine.seek_seconds(secs));
                    }
                }
            }
            "subtitleUrl" => {
                let next = value
                    .and_then(JsonValue::as_str)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                if next != self.subtitle_url {
                    self.subtitle_url = next;
                    if let Some(engine) = self.engine.as_ref() {
                        engine.set_subtitle_url(self.subtitle_url.as_deref());
                    }
                }
            }
            _ => {}
        }
    }

    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        if self.src_dirty {
            self.src_dirty = false;
            if let Some(engine) = self.engine.as_mut() {
                if self.src.is_empty() {
                    engine.stop_playback();
                } else if let Err(err) = engine.load_url(&self.src, self.start_sec) {
                    self.init_error = Some(err.to_string());
                }
            }
        }
        self.emit_events(frame);

        let width = frame.width();
        let height = frame.height();
        if width == 0 || height == 0 {
            return;
        }

        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        gpu.ensure_pipeline(frame.device(), frame.format());
        let recreated = gpu.ensure_texture(frame.device(), width, height);

        let needed = usize::try_from(width)
            .unwrap_or(0)
            .saturating_mul(usize::try_from(height).unwrap_or(0))
            .saturating_mul(4);
        if self.rgba.len() != needed {
            self.rgba.resize(needed, 0);
        }

        if let Some(engine) = self.engine.as_ref()
            && engine.render_rgba(width, height, &mut self.rgba, recreated)
            && let Some(texture) = gpu.texture.as_ref()
        {
            frame.queue().write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width.saturating_mul(4)),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }

        let Some(pipeline) = gpu.pipeline.as_ref() else {
            return;
        };
        let Some(bind_group) = gpu.bind_group.as_ref() else {
            return;
        };

        let target = frame.target().clone();
        let mut pass = frame
            .encoder()
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("finsh-mpv-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Web stub renderer (libmpv is unavailable on wasm32).
#[cfg(target_arch = "wasm32")]
pub(crate) struct MpvGpuRenderer {
    reported: bool,
}

#[cfg(target_arch = "wasm32")]
impl MpvGpuRenderer {
    pub(crate) fn new() -> Self {
        Self { reported: false }
    }
}

#[cfg(target_arch = "wasm32")]
impl GpuRenderer for MpvGpuRenderer {
    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        if !self.reported {
            self.reported = true;
            frame.emit(
                "error",
                serde_json::json!({ "message": "libmpv is not available on web" }),
            );
        }
    }
}
