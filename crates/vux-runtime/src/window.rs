//! Real Cross-Platform Native Desktop Window (`winit` 0.30 + `wgpu` 30 GPU Presentation +
//! `accesskit_winit` 0.34 Windows UIA / macOS NSAccessibility / Linux AT-SPI2).

use std::sync::Arc;

use accesskit::ActionRequest;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::a11y::build_accesskit_tree_update;
use crate::layout::{ComputedLayout, TaffyLayoutEngine};
use crate::renderer::VelloVectorRenderer;
use crate::scene::{UiEvent, UiTree};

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

struct GpuSurfaceState {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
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
        .map_err(|e| format!("wgpu request_adapter failed: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vux-runtime-device"),
            ..Default::default()
        }))
        .map_err(|e| format!("wgpu request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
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

        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            bind_group_layout,
            sampler,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn present_rgba8(&self, rgba8: &[u8], w: u32, h: u32) {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vux-frame-tex"),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w.max(1)),
                rows_per_image: Some(h.max(1)),
            },
            wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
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

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex)
            | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
            _ => return,
        };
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
            rpass.set_bind_group(0, &bg, &[]);
            rpass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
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
    cursor_pos: (f32, f32),
    proxy: winit::event_loop::EventLoopProxy<accesskit_winit::Event>,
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
            event_loop.exit();
            return;
        };
        let win = Arc::new(win);
        let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &win,
            self.proxy.clone(),
        );
        self.a11y_adapter = Some(adapter);
        self.gpu = GpuSurfaceState::new(Arc::clone(&win)).ok();
        win.set_visible(true);
        win.request_redraw();
        self.window = Some(win);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: accesskit_winit::Event) {
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                if let (Some(adapter), Some(layout)) = (&mut self.a11y_adapter, &self.last_layout) {
                    let update = build_accesskit_tree_update(self.handler.tree(), layout);
                    adapter.update_if_active(|| update);
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(ActionRequest {
                action: accesskit::Action::Click,
                target_node,
                ..
            }) => {
                if let Some(ev) = self.handler.tree_mut().handle_click_on(target_node.0, 0.5) {
                    self.handler.on_event(ev);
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
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (cx, cy) = self.cursor_pos;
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
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 36.0,
                    MouseScrollDelta::PixelDelta(p) => -(p.y as f32),
                };
                for node in self.handler.tree_mut().nodes.values_mut() {
                    if let crate::scene::UiNodeKind::ScrollView { scroll_y } = &mut node.kind {
                        *scroll_y = (*scroll_y + dy).max(0.0);
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let ev = match event.logical_key {
                    Key::Named(NamedKey::Backspace) => self.handler.tree_mut().handle_backspace(),
                    Key::Named(NamedKey::Escape) => {
                        for n in self.handler.tree_mut().nodes.values_mut() {
                            if let crate::scene::UiNodeKind::Modal { open, .. } = &mut n.kind {
                                *open = false;
                            }
                        }
                        None
                    }
                    _ => event
                        .text
                        .as_deref()
                        .and_then(|t| self.handler.tree_mut().handle_text_input(t)),
                };
                if let Some(e) = ev {
                    self.handler.on_event(e);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let (w, h) = self
                    .window
                    .as_ref()
                    .map(|win| {
                        let sz = win.inner_size();
                        (sz.width.clamp(1, u16::MAX as u32) as u16, sz.height.clamp(1, u16::MAX as u32) as u16)
                    })
                    .unwrap_or((self.config.width as u16, self.config.height as u16));

                let computed = self
                    .layout_engine
                    .compute(self.handler.tree(), w as f32, h as f32);
                let frame = self
                    .renderer
                    .render(self.handler.tree(), &computed, w, h);

                if let Some(gpu) = &self.gpu {
                    gpu.present_rgba8(&frame.rgba8, w as u32, h as u32);
                }
                if let Some(adapter) = &mut self.a11y_adapter {
                    let update = build_accesskit_tree_update(self.handler.tree(), &computed);
                    adapter.update_if_active(|| update);
                }
                self.last_layout = Some(computed);

                if let Some(snap_path) = &self.config.snapshot_and_exit_path {
                    if let Ok(png_bytes) = frame.to_png_bytes() {
                        let _ = std::fs::write(snap_path, png_bytes);
                    }
                    event_loop.exit();
                }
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
        cursor_pos: (0.0, 0.0),
        proxy,
    };
    event_loop
        .run_app(&mut runner)
        .map_err(|e| format!("winit run_app failed: {e}"))
}
