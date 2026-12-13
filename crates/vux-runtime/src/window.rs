//! Real Cross-Platform Native Desktop Window (`winit` 0.30 + `wgpu` 30 GPU Presentation +
//! `accesskit_winit` 0.34 Windows UIA / macOS NSAccessibility / Linux AT-SPI2).

use std::sync::Arc;

use accesskit::{Action, ActionData, ActionRequest};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::a11y::build_accesskit_tree_update_scaled;
use crate::layout::{ComputedLayout, TaffyLayoutEngine};
use crate::renderer::{CompositorLayersFrame, MAX_RENDER_DIM, VelloVectorRenderer};
use crate::scene::{UiEvent, UiNodeKind, UiTree};
use crate::splat_gpu::{SplatAssetCache, SplatGpuCompositor};

/// Configuration for a native OS desktop window.
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// Optional path to capture the first GPU-presented frame as PNG and exit cleanly (for CI/proofs).
    pub snapshot_and_exit_path: Option<std::path::PathBuf>,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: String::from("VectorUX v2.0 Runtime"),
            width: 1024,
            height: 680,
            snapshot_and_exit_path: None,
        }
    }
}

/// Application callback interface for interactive native windows.
pub trait NativeAppHandler {
    fn tree(&self) -> &UiTree;
    fn tree_mut(&mut self) -> &mut UiTree;
    fn on_event(&mut self, event: UiEvent);
}

const BLIT_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var uv = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(2.0, 0.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(pos[vid], 0.0, 1.0);
    out.uv = uv[vid];
    return out;
}

@group(0) @binding(0) var frame_tex: texture_2d<f32>;
@group(0) @binding(1) var frame_samp: sampler;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(frame_tex, frame_samp, in.uv);
}
"#;

struct CachedUpload {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct GpuSurfaceState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    upload_format: wgpu::TextureFormat,
    max_tex_dim: u32,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    cached_upload: Option<CachedUpload>,
    compositor: SplatGpuCompositor,
    asset_cache: SplatAssetCache,
}

impl GpuSurfaceState {
    fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("wgpu create_surface failed: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| format!("wgpu request_adapter (hw+fallback) failed: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vux-runtime-device"),
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("wgpu request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| String::from("wgpu surface reported zero supported formats"))?;
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .ok_or_else(|| String::from("wgpu surface reported zero supported alpha modes"))?;
        let max_tex_dim = device
            .limits()
            .max_texture_dimension_2d
            .min(MAX_RENDER_DIM as u32)
            .max(1);
        // Match upload texture transfer curve to the surface format (prevents double-gamma on non-sRGB swapchains)
        let upload_format = if format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.clamp(1, max_tex_dim),
            height: size.height.clamp(1, max_tex_dim),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-blit-shader"),
            source: wgpu::ShaderSource::Wgsl(BLIT_WGSL.into()),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-blit-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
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
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-blit-pl"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-blit-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let compositor = SplatGpuCompositor::new_for_device(&device, Some(format))?;

        Ok(Self {
            surface,
            device,
            queue,
            config,
            upload_format,
            max_tex_dim,
            pipeline,
            bind_group_layout,
            sampler,
            cached_upload: None,
            compositor,
            asset_cache: SplatAssetCache::new(),
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width.min(self.max_tex_dim);
            self.config.height = height.min(self.max_tex_dim);
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn ensure_upload_target(&mut self, w: u32, h: u32) {
        let needs_recreate = match &self.cached_upload {
            Some(c) => c.width != w || c.height != h,
            None => true,
        };
        if needs_recreate {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vux-frame-tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.upload_format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vux-blit-bg"),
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
            self.cached_upload = Some(CachedUpload {
                width: w,
                height: h,
                texture,
                bind_group,
            });
        }
    }

    fn present_rgba8(&mut self, rgba8: &[u8], w: u32, h: u32) -> Result<bool, String> {
        let cw = w.clamp(1, self.max_tex_dim);
        let ch = h.clamp(1, self.max_tex_dim);
        if rgba8.len() < (cw as usize) * (ch as usize) * 4 {
            return Err(format!("present_rgba8 buffer too small for {cw}x{ch}"));
        }
        if self.config.width != cw || self.config.height != ch {
            self.resize(cw, ch);
        }

        let (frame, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
                    wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
                    wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                        return Ok(false);
                    }
                    other => {
                        return Err(format!("wgpu surface retry failed: {other:?}"));
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(false);
            }
            other => {
                return Err(format!("wgpu get_current_texture failed: {other:?}"));
            }
        };

        self.ensure_upload_target(cw, ch);
        let upload = self
            .cached_upload
            .as_ref()
            .expect("cached upload initialized");
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &upload.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * cw),
                rows_per_image: Some(ch),
            },
            wgpu::Extent3d {
                width: cw,
                height: ch,
                depth_or_array_layers: 1,
            },
        );

        let target_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-blit-enc"),
            });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &upload.bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        if suboptimal {
            self.surface.configure(&self.device, &self.config);
        }
        Ok(true)
    }

    /// Presents a [`CompositorLayersFrame`] using the unified 4-pass `wgpu 30` compositor
    /// (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`, `depth_stencil: None`).
    fn present_compositor(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        layers: &CompositorLayersFrame,
    ) -> Result<bool, String> {
        let cw = (layers.width as u32).clamp(1, self.max_tex_dim);
        let ch = (layers.height as u32).clamp(1, self.max_tex_dim);
        if self.config.width != cw || self.config.height != ch {
            self.resize(cw, ch);
        }

        let (frame, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
                    wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
                    wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                        return Ok(false);
                    }
                    other => {
                        return Err(format!("wgpu surface retry failed: {other:?}"));
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(false);
            }
            other => {
                return Err(format!("wgpu get_current_texture failed: {other:?}"));
            }
        };

        let target_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.compositor.render_compositor(
            &self.device,
            &self.queue,
            tree,
            computed,
            layers,
            &mut self.asset_cache,
            Some(&target_view),
        )?;
        self.queue.present(frame);
        if suboptimal {
            self.surface.configure(&self.device, &self.config);
        }
        Ok(true)
    }

    fn snapshot_compositor_png(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        layers: &CompositorLayersFrame,
    ) -> Result<Vec<u8>, String> {
        let w = (layers.width as u32).clamp(1, self.max_tex_dim);
        let h = (layers.height as u32).clamp(1, self.max_tex_dim);
        self.compositor.render_compositor(
            &self.device,
            &self.queue,
            tree,
            computed,
            layers,
            &mut self.asset_cache,
            None,
        )?;
        let rgba8 = self
            .compositor
            .readback_resolve_rgba8(&self.device, &self.queue, w, h)?;
        let mut pixmap = vello_cpu::Pixmap::new(w as u16, h as u16);
        let (dst_chunks, _) = pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>();
        let (src_chunks, _) = rgba8.as_chunks::<4>();
        for (dst, src) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
            let a = src[3];
            if a == 255 {
                *dst = *src;
            } else if a == 0 {
                *dst = [0, 0, 0, 0];
            } else {
                let af = a as f32 / 255.0;
                *dst = [
                    ((src[0] as f32 * af).round()).clamp(0.0, 255.0) as u8,
                    ((src[1] as f32 * af).round()).clamp(0.0, 255.0) as u8,
                    ((src[2] as f32 * af).round()).clamp(0.0, 255.0) as u8,
                    a,
                ];
            }
        }
        pixmap
            .into_png()
            .map_err(|e| format!("GPU compositor PNG encode failed: {e}"))
    }
}

struct NativeRunner<H: NativeAppHandler> {
    config: WindowConfig,
    handler: H,
    window: Option<Arc<Window>>,
    gpu: Option<GpuSurfaceState>,
    a11y_adapter: Option<accesskit_winit::Adapter>,
    layout_engine: TaffyLayoutEngine,
    renderer: VelloVectorRenderer,
    last_layout: Option<ComputedLayout>,
    scale_factor: f64,
    cursor_logical: (f32, f32),
    modifiers: ModifiersState,
    snapshot_retries: u8,
    fatal_error: Option<String>,
    proxy: winit::event_loop::EventLoopProxy<accesskit_winit::Event>,
}

#[inline]
fn sanitize_scale_factor(sf: f64) -> f64 {
    if sf.is_finite() && sf > 0.0 {
        sf.clamp(0.25, 8.0)
    } else {
        1.0
    }
}

impl<H: NativeAppHandler> NativeRunner<H> {
    fn logical_viewport(&self) -> (f32, f32) {
        if let Some(win) = &self.window {
            let sz = win.inner_size();
            let sf = sanitize_scale_factor(self.scale_factor);
            if sz.width > 0 && sz.height > 0 {
                return ((sz.width as f64 / sf) as f32, (sz.height as f64 / sf) as f32);
            }
        }
        (self.config.width.max(1) as f32, self.config.height.max(1) as f32)
    }
}

impl<H: NativeAppHandler> ApplicationHandler<accesskit_winit::Event> for NativeRunner<H> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height))
            .with_visible(false);
        let Ok(win) = event_loop.create_window(attrs) else {
            self.fatal_error = Some(String::from("winit create_window failed"));
            event_loop.exit();
            return;
        };
        let win = Arc::new(win);
        self.scale_factor = sanitize_scale_factor(win.scale_factor());
        let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &win,
            self.proxy.clone(),
        );
        self.a11y_adapter = Some(adapter);

        match GpuSurfaceState::new(Arc::clone(&win)) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(e) => {
                self.fatal_error = Some(format!("wgpu surface initialization failed: {e}"));
                event_loop.exit();
                return;
            }
        }
        win.set_visible(true);
        win.request_redraw();
        self.window = Some(win);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                // Compute layout immediately if not yet rendered so screen readers receive a complete tree!
                if self.last_layout.is_none() {
                    let (lw, lh) = self.logical_viewport();
                    self.last_layout =
                        Some(self.layout_engine.compute(self.handler.tree(), lw, lh));
                }
                if let (Some(adapter), Some(layout)) = (&mut self.a11y_adapter, &self.last_layout) {
                    let update = build_accesskit_tree_update_scaled(
                        self.handler.tree(),
                        layout,
                        self.scale_factor,
                    );
                    adapter.update_if_active(|| update);
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(ActionRequest {
                action,
                target_node,
                data,
                ..
            }) => {
                let nid = target_node.0;
                let ev = match action {
                    Action::Click => self.handler.tree_mut().handle_click_on(nid, 0.5),
                    Action::Focus => {
                        self.handler.tree_mut().set_focus(nid);
                        None
                    }
                    Action::SetValue => match data {
                        Some(ActionData::Value(text)) => {
                            self.handler.tree_mut().set_text_value(nid, &text)
                        }
                        Some(ActionData::NumericValue(v)) => {
                            self.handler.tree_mut().set_numeric_value(nid, v)
                        }
                        _ => None,
                    },
                    Action::Increment => {
                        if self.handler.tree_mut().set_focus(nid) {
                            self.handler.tree_mut().nudge_focused(1)
                        } else {
                            None
                        }
                    }
                    Action::Decrement => {
                        if self.handler.tree_mut().set_focus(nid) {
                            self.handler.tree_mut().nudge_focused(-1)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(e) = ev {
                    self.handler.on_event(e);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let (Some(adapter), Some(win)) = (&mut self.a11y_adapter, &self.window) {
            adapter.process_event(win, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = sanitize_scale_factor(scale_factor);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width == 0 || new_size.height == 0 {
                    return;
                }
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor);
                self.cursor_logical = ((position.x / sf) as f32, (position.y / sf) as f32);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (cx, cy) = self.cursor_logical;
                if let Some(layout) = &self.last_layout
                    && let Some((nid, rel_x)) =
                        layout.hit_test_interactive(self.handler.tree(), cx, cy)
                    && let Some(ev) = self.handler.tree_mut().handle_click_on(nid, rel_x)
                {
                    self.handler.on_event(ev);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor) as f32;
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 36.0,
                    MouseScrollDelta::PixelDelta(p) => -(p.y as f32) / sf,
                };
                if dy.is_finite() {
                    let (cx, cy) = self.cursor_logical;
                    let scroll_target = self.last_layout.as_ref().and_then(|lay| {
                        let sid = lay.hit_test_scroll_container(self.handler.tree(), cx, cy)?;
                        let max_y = lay.scroll_max_y.get(&sid).copied().unwrap_or(0.0);
                        Some((sid, max_y))
                    });
                    if let Some((sid, max_y)) = scroll_target
                        && self.handler.tree().is_in_active_scope(sid)
                    {
                        let new_sy = if let Some(node) = self.handler.tree_mut().get_mut(sid)
                            && let UiNodeKind::ScrollView { scroll_y } = &mut node.kind
                        {
                            let cur = if scroll_y.is_finite() { *scroll_y } else { 0.0 };
                            *scroll_y = (cur + dy).clamp(0.0, max_y.max(0.0));
                            Some(*scroll_y)
                        } else {
                            None
                        };
                        if let Some(sy) = new_sy {
                            self.handler.on_event(UiEvent::Scroll {
                                node_id: sid,
                                scroll_y: sy,
                            });
                        }
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let ev = match event.logical_key {
                    Key::Named(NamedKey::Tab) => {
                        self.handler
                            .tree_mut()
                            .focus_next(self.modifiers.shift_key());
                        None
                    }
                    Key::Named(NamedKey::Enter) => self.handler.tree_mut().activate_focused(),
                    Key::Named(NamedKey::Space) => {
                        // Space types into a focused Input, or activates focused Button/Checkbox/Switch!
                        let in_input = self
                            .handler
                            .tree()
                            .focused_node
                            .and_then(|id| self.handler.tree().get(id))
                            .is_some_and(|n| matches!(n.kind, UiNodeKind::Input { .. }));
                        if in_input {
                            self.handler.tree_mut().handle_text_input(" ")
                        } else {
                            self.handler.tree_mut().activate_focused()
                        }
                    }
                    Key::Named(NamedKey::ArrowLeft) => self.handler.tree_mut().nudge_focused(-1),
                    Key::Named(NamedKey::ArrowRight) => self.handler.tree_mut().nudge_focused(1),
                    Key::Named(NamedKey::Backspace) => self.handler.tree_mut().handle_backspace(),
                    Key::Named(NamedKey::Escape) => self.handler.tree_mut().close_topmost_modal(),
                    _ => {
                        let is_shortcut = self.modifiers.super_key()
                            || (self.modifiers.control_key() && !self.modifiers.alt_key());
                        if is_shortcut {
                            None
                        } else {
                            event
                                .text
                                .as_deref()
                                .and_then(|t| self.handler.tree_mut().handle_text_input(t))
                        }
                    }
                };
                if let Some(e) = ev {
                    self.handler.on_event(e);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let (phys_w, phys_h) = match &self.window {
                    Some(win) => {
                        let sz = win.inner_size();
                        if sz.width == 0 || sz.height == 0 {
                            return;
                        }
                        self.scale_factor = sanitize_scale_factor(win.scale_factor());
                        let cap = self
                            .gpu
                            .as_ref()
                            .map_or(MAX_RENDER_DIM as u32, |g| g.max_tex_dim);
                        (
                            sz.width.clamp(1, cap) as u16,
                            sz.height.clamp(1, cap) as u16,
                        )
                    }
                    None => (
                        self.config.width.clamp(1, MAX_RENDER_DIM as u32) as u16,
                        self.config.height.clamp(1, MAX_RENDER_DIM as u32) as u16,
                    ),
                };

                let sf = sanitize_scale_factor(self.scale_factor);
                let logical_w = (phys_w as f64 / sf).max(1.0) as f32;
                let logical_h = (phys_h as f64 / sf).max(1.0) as f32;

                let computed = self
                    .layout_engine
                    .compute(self.handler.tree(), logical_w, logical_h);
                let layers = self.renderer.render_compositor_layers_scaled(
                    self.handler.tree(),
                    &computed,
                    phys_w,
                    phys_h,
                    sf as f32,
                );

                let mut presented = false;
                if let Some(gpu) = &mut self.gpu {
                    let res = if layers.splat_viewports.is_empty() && self.config.snapshot_and_exit_path.is_some() {
                        let frame = self.renderer.render_scaled(
                            self.handler.tree(),
                            &computed,
                            phys_w,
                            phys_h,
                            sf as f32,
                        );
                        gpu.present_rgba8(&frame.rgba8, phys_w as u32, phys_h as u32)
                    } else {
                        gpu.present_compositor(self.handler.tree(), &computed, &layers)
                    };
                    match res {
                        Ok(did_present) => presented = did_present,
                        Err(e) => {
                            if self.config.snapshot_and_exit_path.is_some() {
                                self.fatal_error = Some(e);
                                event_loop.exit();
                                return;
                            }
                        }
                    }
                }
                if let Some(adapter) = &mut self.a11y_adapter {
                    let update =
                        build_accesskit_tree_update_scaled(self.handler.tree(), &computed, sf);
                    adapter.update_if_active(|| update);
                }

                if let Some(snap_path) = &self.config.snapshot_and_exit_path {
                    if !presented && self.snapshot_retries < 5 {
                        self.snapshot_retries += 1;
                        self.last_layout = Some(computed);
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                        return;
                    }
                    if !presented {
                        self.last_layout = Some(computed);
                        self.fatal_error = Some(String::from(
                            "GPU snapshot aborted: swapchain remained Occluded/Timeout after retries",
                        ));
                        event_loop.exit();
                        return;
                    }
                    let png_res = if layers.splat_viewports.is_empty() {
                        let frame = self.renderer.render_scaled(
                            self.handler.tree(),
                            &computed,
                            phys_w,
                            phys_h,
                            sf as f32,
                        );
                        frame.to_png_bytes()
                    } else if let Some(gpu) = &mut self.gpu {
                        gpu.snapshot_compositor_png(self.handler.tree(), &computed, &layers)
                    } else {
                        Err(String::from("GPU compositor unavailable for SplatViewport snapshot"))
                    };
                    match png_res {
                        Ok(png_bytes) => {
                            if let Some(parent) = snap_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            if let Err(e) = std::fs::write(snap_path, png_bytes) {
                                self.fatal_error = Some(format!("snapshot write failed: {e}"));
                            }
                        }
                        Err(e) => {
                            self.fatal_error = Some(e);
                        }
                    }
                    self.last_layout = Some(computed);
                    event_loop.exit();
                    return;
                }
                self.last_layout = Some(computed);
            }
            _ => {}
        }
    }
}

/// Runs a real native cross-platform desktop window (Windows/macOS/Linux) powered by
/// `winit` + `wgpu` + `vello_cpu` + `taffy` + `parley` + `accesskit_winit`.
pub fn run_native_window<H: NativeAppHandler + 'static>(
    config: WindowConfig,
    handler: H,
) -> Result<(), String> {
    let event_loop = EventLoop::<accesskit_winit::Event>::with_user_event()
        .build()
        .map_err(|e| format!("winit event_loop failed: {e}"))?;
    let proxy = event_loop.create_proxy();
    let mut runner = NativeRunner {
        config,
        handler,
        window: None,
        gpu: None,
        a11y_adapter: None,
        layout_engine: TaffyLayoutEngine::new(),
        renderer: VelloVectorRenderer::new(),
        last_layout: None,
        scale_factor: 1.0,
        cursor_logical: (0.0, 0.0),
        modifiers: ModifiersState::empty(),
        snapshot_retries: 0,
        fatal_error: None,
        proxy,
    };
    event_loop
        .run_app(&mut runner)
        .map_err(|e| format!("winit run_app failed: {e}"))?;
    if let Some(err) = runner.fatal_error {
        return Err(err);
    }
    Ok(())
}
