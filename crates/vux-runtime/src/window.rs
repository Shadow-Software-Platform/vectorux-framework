//! Real Cross-Platform Native Desktop Window (`winit` 0.30 + `wgpu` 30 GPU Presentation +
//! `accesskit_winit` 0.34 Windows UIA / macOS NSAccessibility / Linux AT-SPI2 +
//! `VUX-SPEC-10` IME, Clipboard, Dynamic Cursors, Drag Capture, KeyMap, File Drops & Async Commands).

use std::sync::Arc;
use std::time::{Duration, Instant};

use accesskit::{Action, ActionData, ActionRequest};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Fullscreen, Theme as WinitTheme, Window, WindowId};

use crate::a11y::build_accesskit_tree_update_scaled;
use crate::app::{Command, CommandQueue, MountedApp, VuxApp};
use crate::http_sse::{HttpPort, StdHttpClient};
use crate::io::{ClipboardPort, CloseDecision, NativeClipboard, TaskExecutor, WindowCommand};
use crate::keymap::{CursorHint, KeyChord, KeyCode, Modifiers};
use crate::layout::{ComputedLayout, OverlayHitAction, StructuredHit, TaffyLayoutEngine};
use crate::motion::MotionController;
use crate::renderer::{CompositorLayersFrame, MAX_RENDER_DIM, RenderMode, VelloVectorRenderer};
use crate::scene::{UiEvent, UiNodeId, UiNodeKind, UiTree, effective_table_col_widths};
use crate::splat_gpu::{SplatAssetCache, SplatGpuCompositor};
use crate::theme::ThemeKind;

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

/// Application callback interface for low-level interactive native windows.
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

#[inline]
fn sanitize_scale_factor(sf: f64) -> f64 {
    if sf.is_finite() && sf > 0.0 {
        sf.clamp(0.25, 8.0)
    } else {
        1.0
    }
}

fn winit_mods_to_vux(m: ModifiersState) -> Modifiers {
    Modifiers {
        ctrl: m.control_key(),
        shift: m.shift_key(),
        alt: m.alt_key(),
        super_key: m.super_key(),
    }
}

fn winit_key_to_vux(k: &Key) -> Option<KeyCode> {
    match k {
        Key::Named(NamedKey::Tab) => Some(KeyCode::Tab),
        Key::Named(NamedKey::Enter) => Some(KeyCode::Enter),
        Key::Named(NamedKey::Space) => Some(KeyCode::Space),
        Key::Named(NamedKey::Escape) => Some(KeyCode::Escape),
        Key::Named(NamedKey::Backspace) => Some(KeyCode::Backspace),
        Key::Named(NamedKey::Delete) => Some(KeyCode::Delete),
        Key::Named(NamedKey::Home) => Some(KeyCode::Home),
        Key::Named(NamedKey::End) => Some(KeyCode::End),
        Key::Named(NamedKey::PageUp) => Some(KeyCode::PageUp),
        Key::Named(NamedKey::PageDown) => Some(KeyCode::PageDown),
        Key::Named(NamedKey::ArrowLeft) => Some(KeyCode::ArrowLeft),
        Key::Named(NamedKey::ArrowRight) => Some(KeyCode::ArrowRight),
        Key::Named(NamedKey::ArrowUp) => Some(KeyCode::ArrowUp),
        Key::Named(NamedKey::ArrowDown) => Some(KeyCode::ArrowDown),
        Key::Named(NamedKey::F1) => Some(KeyCode::F(1)),
        Key::Named(NamedKey::F2) => Some(KeyCode::F(2)),
        Key::Named(NamedKey::F3) => Some(KeyCode::F(3)),
        Key::Named(NamedKey::F4) => Some(KeyCode::F(4)),
        Key::Named(NamedKey::F5) => Some(KeyCode::F(5)),
        Key::Named(NamedKey::F6) => Some(KeyCode::F(6)),
        Key::Named(NamedKey::F7) => Some(KeyCode::F(7)),
        Key::Named(NamedKey::F8) => Some(KeyCode::F(8)),
        Key::Named(NamedKey::F9) => Some(KeyCode::F(9)),
        Key::Named(NamedKey::F10) => Some(KeyCode::F(10)),
        Key::Named(NamedKey::F11) => Some(KeyCode::F(11)),
        Key::Named(NamedKey::F12) => Some(KeyCode::F(12)),
        Key::Character(s) => s.chars().next().map(|c| KeyCode::Char(c.to_ascii_lowercase())),
        _ => None,
    }
}

fn cursor_hint_to_winit(hint: CursorHint) -> CursorIcon {
    match hint {
        CursorHint::Default => CursorIcon::Default,
        CursorHint::Pointer => CursorIcon::Pointer,
        CursorHint::Text => CursorIcon::Text,
        CursorHint::ColResize => CursorIcon::ColResize,
        CursorHint::RowResize => CursorIcon::RowResize,
        CursorHint::Grab => CursorIcon::Grab,
        CursorHint::Grabbing => CursorIcon::Grabbing,
        CursorHint::NotAllowed => CursorIcon::NotAllowed,
    }
}

fn sync_window_ime(window: &Window, tree: &UiTree, layout: Option<&ComputedLayout>) {
    let allow = tree.has_text_focus();
    window.set_ime_allowed(allow);
    if allow
        && let Some(fid) = tree.focused_node
        && let Some(lay) = layout
        && let Some(r) = lay.rects.get(&fid)
    {
        window.set_ime_cursor_area(
            LogicalPosition::new(r.x as f64, r.y as f64),
            LogicalSize::new(r.w.max(16.0) as f64, r.h.max(24.0) as f64),
        );
    }
}

fn handle_pointer_down_common(
    tree: &mut UiTree,
    layout: &ComputedLayout,
    cx: f32,
    cy: f32,
    streak: u8,
    mods: Modifiers,
) -> Vec<UiEvent> {
    if let Some(overlay_hit) = layout.hit_test_overlay_action(tree, cx, cy) {
        return match overlay_hit {
            OverlayHitAction::SelectOption { node_id, index } => {
                tree.select_option(node_id, index).into_iter().collect()
            }
            OverlayHitAction::MenuItem { node_id, action_id } => {
                tree.close_floating_overlays();
                vec![UiEvent::MenuAction { node_id, action_id }]
            }
            OverlayHitAction::ToastDismiss { node_id, toast_id } => {
                tree.dismiss_toast(node_id, &toast_id).into_iter().collect()
            }
            OverlayHitAction::CloseOverlays => {
                tree.close_floating_overlays();
                Vec::new()
            }
        };
    }

    let Some((nid, rel_x, rel_y, caret_byte)) = layout.hit_test_interactive_2d(tree, cx, cy) else {
        return Vec::new();
    };

    if streak >= 3 {
        tree.handle_triple_click_at(nid, caret_byte);
        return Vec::new();
    }
    if streak == 2 {
        if let Some((orig_row, col)) = layout.hit_test_table_cell(tree, nid, cx, cy) {
            tree.set_focus(nid);
            return tree
                .start_table_cell_edit(nid, orig_row, col)
                .into_iter()
                .collect();
        }
        if let Some(StructuredHit::FileEntry { index }) =
            layout.hit_test_structured_widget(tree, nid, cx, cy)
        {
            return tree
                .click_file_entry(nid, index, true)
                .into_iter()
                .collect();
        }
        return tree
            .handle_double_click_at(nid, caret_byte)
            .into_iter()
            .collect();
    }

    if let Some(sh) = layout.hit_test_structured_widget(tree, nid, cx, cy) {
        tree.set_focus(nid);
        return match sh {
            StructuredHit::TableHeader { col } => {
                tree.sort_table_by_column(nid, col).into_iter().collect()
            }
            StructuredHit::TableColumnResize { col } => {
                let orig_w = layout
                    .rects
                    .get(&nid)
                    .and_then(|r| {
                        tree.get(nid).and_then(|n| match &n.kind {
                            UiNodeKind::Table {
                                columns,
                                col_width_overrides,
                                ..
                            } => effective_table_col_widths(columns, col_width_overrides, r.w)
                                .get(col)
                                .copied(),
                            _ => None,
                        })
                    })
                    .unwrap_or(120.0);
                tree.active_node = Some(nid);
                tree.pending_table_col_resize = Some((nid, col, cx, orig_w));
                Vec::new()
            }
            StructuredHit::TableRow { row } => tree.select_table_row_with_modifiers(nid, row, mods),
            StructuredHit::TreeItem { index, on_chevron } => tree
                .click_tree_item(nid, index, on_chevron)
                .into_iter()
                .collect(),
            StructuredHit::FileEntry { index } => tree
                .click_file_entry(nid, index, false)
                .into_iter()
                .collect(),
        };
    }

    tree.handle_click_on_2d(nid, rel_x, rel_y, caret_byte)
        .into_iter()
        .collect()
}

fn handle_pointer_move_common(
    tree: &mut UiTree,
    layout: &ComputedLayout,
    cx: f32,
    cy: f32,
    dragging: bool,
) -> (Option<UiEvent>, CursorHint) {
    if dragging
        && let Some((tid, col, start_x, orig_w)) = tree.pending_table_col_resize
    {
        let ev = tree.resize_table_column(tid, col, orig_w + (cx - start_x));
        return (ev, CursorHint::ColResize);
    }
    if dragging && let Some(active) = tree.active_node {
        let ev = if let Some(rect) = layout.rects.get(&active) {
            let is_slide = tree
                .get(active)
                .is_some_and(|n| matches!(n.kind, UiNodeKind::SlideToConfirm { .. }));
            let rel_x = if is_slide {
                let thumb_d = (rect.h - 8.0).clamp(36.0, rect.h.max(36.0));
                let tx0 = rect.x + 4.0 + thumb_d * 0.5;
                let tx1 = (rect.x + rect.w - 4.0 - thumb_d * 0.5).max(tx0 + 1.0);
                ((cx - tx0) / (tx1 - tx0)).clamp(0.0, 1.0) as f64
            } else if rect.w > 1.0 {
                ((cx - rect.x) / rect.w) as f64
            } else {
                0.5
            };
            let rel_y = if rect.h > 1.0 {
                ((cy - rect.y) / rect.h) as f64
            } else {
                0.5
            };
            let caret = layout.resolve_caret_byte_at(tree, active, cx, cy);
            tree.handle_drag_on(active, rel_x, rel_y, caret)
        } else {
            None
        };
        let hint = tree.cursor_hint_for(Some(active));
        return (ev, hint);
    }
    let hovered = layout.hit_test_node_any(tree, cx, cy);
    let ev = tree.set_hovered(hovered);
    let hint = tree.cursor_hint_for(hovered);
    (ev, hint)
}

fn handle_keyboard_common(
    tree: &mut UiTree,
    layout: Option<&ComputedLayout>,
    clipboard: &NativeClipboard,
    logical_key: &Key,
    text: Option<&str>,
    mods: Modifiers,
) -> Vec<UiEvent> {
    let vux_key = winit_key_to_vux(logical_key);
    if tree.has_text_focus() && mods.any_command()
        && let Some(k) = vux_key
    {
        match k {
            KeyCode::Char('c') => {
                if let Some(sel) = tree.copy_focused_selection() {
                    let _ = clipboard.set_text(&sel);
                }
                return Vec::new();
            }
            KeyCode::Char('x') => {
                if let Some((sel, ev)) = tree.cut_focused_selection() {
                    let _ = clipboard.set_text(&sel);
                    return vec![ev];
                }
                return Vec::new();
            }
            KeyCode::Char('v') => {
                if let Ok(clip) = clipboard.get_text() {
                    return tree
                        .handle_edit_key(k, mods, Some(clip.as_str()))
                        .into_iter()
                        .collect();
                }
                return Vec::new();
            }
            _ => {}
        }
    }

    if let Some(fid) = tree.focused_node
        && tree
            .get(fid)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::Table { .. }))
        && let Some(k) = vux_key
        && matches!(
            k,
            KeyCode::ArrowUp
                | KeyCode::ArrowDown
                | KeyCode::ArrowLeft
                | KeyCode::ArrowRight
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Space
                | KeyCode::Enter
                | KeyCode::Escape
                | KeyCode::F(2)
        )
    {
        let is_editing = tree
            .get(fid)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::Table { editing_cell: Some(_), .. }));
        if !is_editing || matches!(k, KeyCode::Enter | KeyCode::Escape) {
            let body_h = layout
                .and_then(|l| l.rects.get(&fid))
                .map_or(180.0, |r| (r.h - 32.0).max(28.0));
            return tree.handle_table_grid_key(fid, k, mods, body_h);
        }
    }

    let single = match vux_key {
        Some(KeyCode::Tab) => {
            tree.focus_next(mods.shift);
            None
        }
        Some(KeyCode::Enter) => tree.activate_focused(),
        Some(KeyCode::Space) if !tree.has_text_focus() => tree.activate_focused(),
        Some(KeyCode::Space) => tree.handle_text_input(" "),
        Some(KeyCode::Escape) => tree.close_topmost_modal(),
        Some(KeyCode::ArrowLeft) if !tree.has_text_focus() => tree.nudge_focused(-1),
        Some(KeyCode::ArrowRight) if !tree.has_text_focus() => tree.nudge_focused(1),
        Some(k)
            if matches!(
                k,
                KeyCode::Backspace
                    | KeyCode::Delete
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::ArrowLeft
                    | KeyCode::ArrowRight
                    | KeyCode::ArrowUp
                    | KeyCode::ArrowDown
            ) || (mods.any_command()
                && matches!(k, KeyCode::Char('a' | 'z' | 'y'))) =>
        {
            tree.handle_edit_key(k, mods, None)
        }
        _ => {
            if mods.any_command() {
                None
            } else {
                text.and_then(|t| tree.handle_text_input(t))
            }
        }
    };
    single.into_iter().collect()
}

fn handle_accesskit_action_common(tree: &mut UiTree, req: ActionRequest) -> Option<UiEvent> {
    let nid: UiNodeId = req.target_node.0;
    match req.action {
        Action::Click => {
            if tree
                .get(nid)
                .is_some_and(|n| matches!(n.kind, UiNodeKind::SlideToConfirm { .. }))
            {
                if tree.set_focus(nid) {
                    tree.activate_focused()
                } else {
                    None
                }
            } else {
                tree.handle_click_on(nid, 0.5)
            }
        }
        Action::Focus => {
            tree.set_focus(nid);
            None
        }
        Action::SetValue => match req.data {
            Some(ActionData::Value(text)) => tree.set_text_value(nid, &text),
            Some(ActionData::NumericValue(v)) => tree.set_numeric_value(nid, v),
            _ => None,
        },
        Action::Increment => {
            if tree.set_focus(nid) {
                tree.nudge_focused(1)
            } else {
                None
            }
        }
        Action::Decrement => {
            if tree.set_focus(nid) {
                tree.nudge_focused(-1)
            } else {
                None
            }
        }
        _ => None,
    }
}

// =========================================================================
// 1. LOW-LEVEL `NativeAppHandler` RUNNER (100% BACKWARDS COMPATIBLE)
// =========================================================================

struct NativeRunner<H: NativeAppHandler> {
    config: WindowConfig,
    handler: H,
    window: Option<Arc<Window>>,
    gpu: Option<GpuSurfaceState>,
    a11y_adapter: Option<accesskit_winit::Adapter>,
    layout_engine: TaffyLayoutEngine,
    renderer: VelloVectorRenderer,
    motion: MotionController,
    last_motion_tick: Instant,
    clipboard: NativeClipboard,
    last_layout: Option<ComputedLayout>,
    scale_factor: f64,
    cursor_logical: (f32, f32),
    left_pressed: bool,
    last_click_time: Instant,
    last_click_pos: (f32, f32),
    click_streak: u8,
    modifiers: ModifiersState,
    snapshot_retries: u8,
    fatal_error: Option<String>,
    proxy: EventLoopProxy<accesskit_winit::Event>,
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

    fn update_click_streak(&mut self, pos: (f32, f32)) -> u8 {
        let now = Instant::now();
        let dx = pos.0 - self.last_click_pos.0;
        let dy = pos.1 - self.last_click_pos.1;
        if now.duration_since(self.last_click_time) <= Duration::from_millis(450)
            && (dx * dx + dy * dy) <= 36.0
        {
            self.click_streak = (self.click_streak % 3) + 1;
        } else {
            self.click_streak = 1;
        }
        self.last_click_time = now;
        self.last_click_pos = pos;
        self.click_streak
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
            accesskit_winit::WindowEvent::ActionRequested(req) => {
                if let Some(ev) = handle_accesskit_action_common(self.handler.tree_mut(), req) {
                    self.handler.on_event(ev);
                }
                if let Some(w) = &self.window {
                    sync_window_ime(w, self.handler.tree(), self.last_layout.as_ref());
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
            WindowEvent::ThemeChanged(t) => {
                let kind = match t {
                    WinitTheme::Dark => ThemeKind::Obsidian,
                    WinitTheme::Light => ThemeKind::Porcelain,
                };
                self.handler.on_event(UiEvent::ThemeChanged { kind });
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.handler.on_event(UiEvent::FilesDropped {
                    paths: vec![path.to_string_lossy().into_owned()],
                });
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width == 0 || new_size.height == 0 {
                    return;
                }
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                }
                self.handler.on_event(UiEvent::WindowResized {
                    width: new_size.width,
                    height: new_size.height,
                });
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor);
                let pos = ((position.x / sf) as f32, (position.y / sf) as f32);
                self.cursor_logical = pos;
                if let Some(layout) = &self.last_layout {
                    let (ev, hint) = handle_pointer_move_common(
                        self.handler.tree_mut(),
                        layout,
                        pos.0,
                        pos.1,
                        self.left_pressed,
                    );
                    if let Some(w) = &self.window {
                        w.set_cursor(cursor_hint_to_winit(hint));
                    }
                    if let Some(e) = ev {
                        self.handler.on_event(e);
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.left_pressed = true;
                let (cx, cy) = self.cursor_logical;
                let streak = self.update_click_streak((cx, cy));
                let mods = winit_mods_to_vux(self.modifiers);
                if let Some(layout) = &self.last_layout {
                    for ev in handle_pointer_down_common(
                        self.handler.tree_mut(),
                        layout,
                        cx,
                        cy,
                        streak,
                        mods,
                    ) {
                        self.handler.on_event(ev);
                    }
                }
                if let Some(w) = &self.window {
                    sync_window_ime(w, self.handler.tree(), self.last_layout.as_ref());
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.left_pressed = false;
                if let Some(active) = self.handler.tree_mut().active_node.take()
                    && let Some(ev) = self.handler.tree_mut().release_pointer_on_with_motion(
                        active,
                        &mut self.motion,
                        1.0 / 60.0,
                    )
                {
                    self.handler.on_event(ev);
                }
                self.handler.tree_mut().pending_table_col_resize = None;
                if self.motion.has_active_motion()
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let (cx, cy) = self.cursor_logical;
                let nid = self
                    .last_layout
                    .as_ref()
                    .and_then(|l| l.hit_test_node_any(self.handler.tree(), cx, cy))
                    .unwrap_or(self.handler.tree().root);
                self.handler
                    .on_event(UiEvent::SecondaryClick { node_id: nid, x: cx, y: cy });
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor) as f32;
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x * 36.0, -y * 36.0),
                    MouseScrollDelta::PixelDelta(p) => (-(p.x as f32) / sf, -(p.y as f32) / sf),
                };
                if dx.is_finite() && dy.is_finite() {
                    let (cx, cy) = self.cursor_logical;
                    let canvas_target = self
                        .last_layout
                        .as_ref()
                        .and_then(|lay| lay.hit_test_vector_canvas(self.handler.tree(), cx, cy));
                    if let Some((node_id, rel_x, rel_y)) = canvas_target {
                        self.handler.on_event(UiEvent::CanvasWheel {
                            node_id,
                            rel_x,
                            rel_y,
                            delta_x: dx,
                            delta_y: dy,
                        });
                    } else {
                        let scroll_target = self.last_layout.as_ref().and_then(|lay| {
                            let sid = lay.hit_test_scroll_container(self.handler.tree(), cx, cy)?;
                            let max_x = lay.scroll_max_x.get(&sid).copied().unwrap_or(0.0);
                            let max_y = lay.scroll_max_y.get(&sid).copied().unwrap_or(0.0);
                            Some((sid, max_x, max_y))
                        });
                        if let Some((sid, max_x, max_y)) = scroll_target
                            && let Some(ev) = self
                                .handler
                                .tree_mut()
                                .apply_scroll_2d(sid, dx, dy, max_x, max_y)
                        {
                            self.handler.on_event(ev);
                        }
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Ime(ime) => {
                let ev = match ime {
                    Ime::Preedit(text, range) => self.handler.tree_mut().handle_ime_preedit(text, range),
                    Ime::Commit(text) => self.handler.tree_mut().handle_ime_commit(&text),
                    Ime::Disabled => self.handler.tree_mut().handle_ime_preedit(String::new(), None),
                    Ime::Enabled => None,
                };
                if let Some(e) = ev {
                    self.handler.on_event(e);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = winit_mods_to_vux(self.modifiers);
                for ev in handle_keyboard_common(
                    self.handler.tree_mut(),
                    self.last_layout.as_ref(),
                    &self.clipboard,
                    &event.logical_key,
                    event.text.as_deref(),
                    mods,
                ) {
                    self.handler.on_event(ev);
                }
                if let Some(w) = &self.window {
                    sync_window_ime(w, self.handler.tree(), self.last_layout.as_ref());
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

                let now = Instant::now();
                let dt_s = now
                    .duration_since(self.last_motion_tick)
                    .as_secs_f64()
                    .clamp(1.0 / 240.0, 0.05);
                self.last_motion_tick = now;
                self.renderer.motion_profile = self.motion.effective_profile();
                let _ = self.motion.attach_from_tree(self.handler.tree(), dt_s);
                let _ = self.motion.step(self.handler.tree_mut(), dt_s);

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
                    let res = if layers.splat_viewports.is_empty()
                        && self.config.snapshot_and_exit_path.is_some()
                    {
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
                        Err(String::from(
                            "GPU compositor unavailable for SplatViewport snapshot",
                        ))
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
                if self.motion.has_active_motion()
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Runs a real native cross-platform desktop window powered by `winit` + `wgpu` + `vello_cpu`
/// + `taffy` + `parley` + `accesskit_winit`.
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
        motion: MotionController::new(),
        last_motion_tick: Instant::now(),
        clipboard: NativeClipboard::new(),
        last_layout: None,
        scale_factor: 1.0,
        cursor_logical: (0.0, 0.0),
        left_pressed: false,
        last_click_time: Instant::now() - Duration::from_secs(10),
        last_click_pos: (0.0, 0.0),
        click_streak: 0,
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

// =========================================================================
// 2. ERGONOMIC DECLARATIVE `VuxApp` NATIVE RUNNER (`VUX-SPEC-10`, `ADR-23`)
// =========================================================================

enum VuxRuntimeEvent<M: Send + 'static> {
    AccessKit(accesskit_winit::Event),
    AppMessage(M),
}

impl<M: Send + 'static> From<accesskit_winit::Event> for VuxRuntimeEvent<M> {
    fn from(e: accesskit_winit::Event) -> Self {
        Self::AccessKit(e)
    }
}

struct VuxAppRunner<A: VuxApp> {
    config: WindowConfig,
    mounted: MountedApp<A>,
    window: Option<Arc<Window>>,
    gpu: Option<GpuSurfaceState>,
    a11y_adapter: Option<accesskit_winit::Adapter>,
    layout_engine: TaffyLayoutEngine,
    renderer: VelloVectorRenderer,
    motion: MotionController,
    last_motion_tick: Instant,
    clipboard: Arc<NativeClipboard>,
    executor: TaskExecutor,
    last_layout: Option<ComputedLayout>,
    scale_factor: f64,
    cursor_logical: (f32, f32),
    left_pressed: bool,
    last_click_time: Instant,
    last_click_pos: (f32, f32),
    click_streak: u8,
    modifiers: ModifiersState,
    snapshot_retries: u8,
    fatal_error: Option<String>,
    proxy: EventLoopProxy<VuxRuntimeEvent<A::Message>>,
}

impl<A: VuxApp> VuxAppRunner<A> {
    fn update_click_streak(&mut self, pos: (f32, f32)) -> u8 {
        let now = Instant::now();
        let dx = pos.0 - self.last_click_pos.0;
        let dy = pos.1 - self.last_click_pos.1;
        if now.duration_since(self.last_click_time) <= Duration::from_millis(450)
            && (dx * dx + dy * dy) <= 36.0
        {
            self.click_streak = (self.click_streak % 3) + 1;
        } else {
            self.click_streak = 1;
        }
        self.last_click_time = now;
        self.last_click_pos = pos;
        self.click_streak
    }

    fn apply_window_cmd(&mut self, cmd: WindowCommand, event_loop: &ActiveEventLoop) {
        match cmd {
            WindowCommand::SetTitle(t) => {
                if let Some(w) = &self.window {
                    w.set_title(&t);
                }
            }
            WindowCommand::SetInnerSize { width, height } => {
                if let Some(w) = &self.window {
                    let _ = w.request_inner_size(LogicalSize::new(width.max(1), height.max(1)));
                }
            }
            WindowCommand::SetFullscreen(fs) => {
                if let Some(w) = &self.window {
                    w.set_fullscreen(if fs {
                        Some(Fullscreen::Borderless(None))
                    } else {
                        None
                    });
                }
            }
            WindowCommand::SetCursor(hint) => {
                if let Some(w) = &self.window {
                    w.set_cursor(cursor_hint_to_winit(hint));
                }
            }
            WindowCommand::SetWireframe(wf) => {
                self.mounted.wireframe = wf;
                self.renderer.set_render_mode(if wf {
                    RenderMode::Wireframe
                } else {
                    RenderMode::Solid
                });
                self.mounted.refresh_view();
            }
            WindowCommand::RequestClose => event_loop.exit(),
        }
    }

    fn execute_commands(
        &mut self,
        mut cmds: CommandQueue<A::Message>,
        event_loop: &ActiveEventLoop,
    ) {
        for cmd in cmds.drain() {
            match cmd {
                Command::None => {}
                Command::Message(m) => {
                    let _ = self.proxy.send_event(VuxRuntimeEvent::AppMessage(m));
                }
                Command::Window(wc) => self.apply_window_cmd(wc, event_loop),
                Command::SetFocusKey(key) => {
                    if let Some(nid) = self.mounted.tree.find_by_key(&key) {
                        self.mounted.tree.set_focus(nid);
                    }
                }
                Command::ClipboardSet(txt) => {
                    let _ = self.clipboard.set_text(&txt);
                }
                Command::ClipboardGet(cb) => {
                    let res = self.clipboard.get_text();
                    let _ = self.proxy.send_event(VuxRuntimeEvent::AppMessage(cb(res)));
                }
                Command::TimerOnce { delay, on_fire, .. } => {
                    let proxy = self.proxy.clone();
                    let _ = self.executor.spawn(
                        move || {
                            std::thread::sleep(delay);
                            on_fire()
                        },
                        move |msg| {
                            let _ = proxy.send_event(VuxRuntimeEvent::AppMessage(msg));
                        },
                    );
                }
                Command::SpawnBlocking { work } => {
                    let proxy = self.proxy.clone();
                    let _ = self.executor.spawn(work, move |msg| {
                        let _ = proxy.send_event(VuxRuntimeEvent::AppMessage(msg));
                    });
                }
                Command::Http {
                    request,
                    on_response,
                } => {
                    let proxy = self.proxy.clone();
                    let _ = self.executor.spawn(
                        move || {
                            let client = StdHttpClient;
                            on_response(client.send(&request))
                        },
                        move |msg| {
                            let _ = proxy.send_event(VuxRuntimeEvent::AppMessage(msg));
                        },
                    );
                }
                Command::SseStream { request, on_event } => {
                    let proxy = self.proxy.clone();
                    let _ = self.executor.spawn(
                        move || {
                            let client = StdHttpClient;
                            let _ = client.stream_sse(&request, |ev| {
                                if let Some(m) = on_event(ev) {
                                    return proxy
                                        .send_event(VuxRuntimeEvent::AppMessage(m))
                                        .is_ok();
                                }
                                true
                            });
                        },
                        |_| {},
                    );
                }
            }
        }
    }

    fn dispatch_ui_event(&mut self, ev: UiEvent, event_loop: &ActiveEventLoop) {
        let mut q = CommandQueue::new();
        self.mounted.dispatch_ui_event(ev, &mut q);
        self.execute_commands(q, event_loop);
    }
}

impl<A: VuxApp> ApplicationHandler<VuxRuntimeEvent<A::Message>> for VuxAppRunner<A> {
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

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: VuxRuntimeEvent<A::Message>) {
        match event {
            VuxRuntimeEvent::AccessKit(ak_ev) => match ak_ev.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => {
                    if self.last_layout.is_none() {
                        self.last_layout = Some(self.layout_engine.compute(
                            &self.mounted.tree,
                            self.mounted.viewport_w,
                            self.mounted.viewport_h,
                        ));
                    }
                    if let (Some(adapter), Some(layout)) =
                        (&mut self.a11y_adapter, &self.last_layout)
                    {
                        let update = build_accesskit_tree_update_scaled(
                            &self.mounted.tree,
                            layout,
                            self.scale_factor,
                        );
                        adapter.update_if_active(|| update);
                    }
                }
                accesskit_winit::WindowEvent::ActionRequested(req) => {
                    if let Some(ev) = handle_accesskit_action_common(&mut self.mounted.tree, req) {
                        self.dispatch_ui_event(ev, event_loop);
                    }
                    if let Some(w) = &self.window {
                        sync_window_ime(w, &self.mounted.tree, self.last_layout.as_ref());
                        w.request_redraw();
                    }
                }
                _ => {}
            },
            VuxRuntimeEvent::AppMessage(msg) => {
                let mut q = CommandQueue::new();
                self.mounted.dispatch_message(msg, &mut q);
                self.execute_commands(q, event_loop);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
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
            WindowEvent::CloseRequested => {
                if self.mounted.app.on_close_requested() == CloseDecision::Allow {
                    event_loop.exit();
                } else {
                    self.mounted.refresh_view();
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = sanitize_scale_factor(scale_factor);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::ThemeChanged(t) => {
                let kind = match t {
                    WinitTheme::Dark => ThemeKind::Obsidian,
                    WinitTheme::Light => ThemeKind::Porcelain,
                };
                self.dispatch_ui_event(UiEvent::ThemeChanged { kind }, event_loop);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                self.dispatch_ui_event(
                    UiEvent::FilesDropped {
                        paths: vec![path.to_string_lossy().into_owned()],
                    },
                    event_loop,
                );
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width == 0 || new_size.height == 0 {
                    return;
                }
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                }
                let sf = sanitize_scale_factor(self.scale_factor);
                self.mounted.viewport_w = (new_size.width as f64 / sf).max(1.0) as f32;
                self.mounted.viewport_h = (new_size.height as f64 / sf).max(1.0) as f32;
                self.dispatch_ui_event(
                    UiEvent::WindowResized {
                        width: new_size.width,
                        height: new_size.height,
                    },
                    event_loop,
                );
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor);
                let pos = ((position.x / sf) as f32, (position.y / sf) as f32);
                self.cursor_logical = pos;
                if let Some(layout) = &self.last_layout {
                    let (ev, hint) = handle_pointer_move_common(
                        &mut self.mounted.tree,
                        layout,
                        pos.0,
                        pos.1,
                        self.left_pressed,
                    );
                    if let Some(w) = &self.window {
                        w.set_cursor(cursor_hint_to_winit(hint));
                    }
                    if let Some(e) = ev {
                        self.dispatch_ui_event(e, event_loop);
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.left_pressed = true;
                let (cx, cy) = self.cursor_logical;
                let streak = self.update_click_streak((cx, cy));
                let mods = winit_mods_to_vux(self.modifiers);
                if let Some(layout) = &self.last_layout {
                    let evs = handle_pointer_down_common(
                        &mut self.mounted.tree,
                        layout,
                        cx,
                        cy,
                        streak,
                        mods,
                    );
                    for ev in evs {
                        self.dispatch_ui_event(ev, event_loop);
                    }
                }
                if let Some(w) = &self.window {
                    sync_window_ime(w, &self.mounted.tree, self.last_layout.as_ref());
                    w.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.left_pressed = false;
                self.mounted.tree.pending_table_col_resize = None;
                if let Some(active) = self.mounted.tree.active_node.take() {
                    if self
                        .mounted
                        .tree
                        .get(active)
                        .is_some_and(|node| matches!(node.kind, UiNodeKind::VectorCanvas { .. }))
                    {
                        let (cx, cy) = self.cursor_logical;
                        let (rel_x, rel_y) = self
                            .last_layout
                            .as_ref()
                            .and_then(|l| l.rects.get(&active))
                            .map(|r| {
                                (
                                    if r.w > 1.0 {
                                        ((cx - r.x) / r.w) as f64
                                    } else {
                                        0.5
                                    },
                                    if r.h > 1.0 {
                                        ((cy - r.y) / r.h) as f64
                                    } else {
                                        0.5
                                    },
                                )
                            })
                            .unwrap_or((0.5, 0.5));
                        self.dispatch_ui_event(
                            UiEvent::CanvasPointerUp {
                                node_id: active,
                                rel_x,
                                rel_y,
                            },
                            event_loop,
                        );
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    } else if let Some(ev) = self.mounted.tree.release_pointer_on_with_motion(
                        active,
                        &mut self.motion,
                        1.0 / 60.0,
                    ) {
                        self.dispatch_ui_event(ev, event_loop);
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                    } else if self.motion.has_active_motion()
                        && let Some(w) = &self.window
                    {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let (cx, cy) = self.cursor_logical;
                let nid = self
                    .last_layout
                    .as_ref()
                    .and_then(|l| l.hit_test_node_any(&self.mounted.tree, cx, cy))
                    .unwrap_or(self.mounted.tree.root);
                self.dispatch_ui_event(
                    UiEvent::SecondaryClick { node_id: nid, x: cx, y: cy },
                    event_loop,
                );
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let sf = sanitize_scale_factor(self.scale_factor) as f32;
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x * 36.0, -y * 36.0),
                    MouseScrollDelta::PixelDelta(p) => (-(p.x as f32) / sf, -(p.y as f32) / sf),
                };
                if dx.is_finite() && dy.is_finite() {
                    let (cx, cy) = self.cursor_logical;
                    let canvas_target = self
                        .last_layout
                        .as_ref()
                        .and_then(|lay| lay.hit_test_vector_canvas(&self.mounted.tree, cx, cy));
                    if let Some((node_id, rel_x, rel_y)) = canvas_target {
                        self.dispatch_ui_event(
                            UiEvent::CanvasWheel {
                                node_id,
                                rel_x,
                                rel_y,
                                delta_x: dx,
                                delta_y: dy,
                            },
                            event_loop,
                        );
                    } else {
                        let scroll_target = self.last_layout.as_ref().and_then(|lay| {
                            let sid = lay.hit_test_scroll_container(&self.mounted.tree, cx, cy)?;
                            let max_x = lay.scroll_max_x.get(&sid).copied().unwrap_or(0.0);
                            let max_y = lay.scroll_max_y.get(&sid).copied().unwrap_or(0.0);
                            Some((sid, max_x, max_y))
                        });
                        if let Some((sid, max_x, max_y)) = scroll_target
                            && let Some(ev) = self
                                .mounted
                                .tree
                                .apply_scroll_2d(sid, dx, dy, max_x, max_y)
                        {
                            self.dispatch_ui_event(ev, event_loop);
                        }
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Ime(ime) => {
                let ev = match ime {
                    Ime::Preedit(text, range) => self.mounted.tree.handle_ime_preedit(text, range),
                    Ime::Commit(text) => self.mounted.tree.handle_ime_commit(&text),
                    Ime::Disabled => self.mounted.tree.handle_ime_preedit(String::new(), None),
                    Ime::Enabled => None,
                };
                if let Some(e) = ev {
                    self.dispatch_ui_event(e, event_loop);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = winit_mods_to_vux(self.modifiers);
                if let Some(vux_k) = winit_key_to_vux(&event.logical_key) {
                    let chord = KeyChord::new(mods, vux_k);
                    let scope = self.mounted.app.active_shortcut_scope();
                    if (!self.mounted.tree.has_text_focus()
                        || mods.any_command()
                        || matches!(vux_k, KeyCode::Escape | KeyCode::F(_)))
                        && let Some(cmd_id) = self.mounted.app.keymap().resolve(chord, scope)
                    {
                        let cid = cmd_id.to_string();
                        self.dispatch_ui_event(
                            UiEvent::KeyShortcut { command_id: cid },
                            event_loop,
                        );
                        if let Some(w) = &self.window {
                            w.request_redraw();
                        }
                        return;
                    }
                }
                let evs = handle_keyboard_common(
                    &mut self.mounted.tree,
                    self.last_layout.as_ref(),
                    &self.clipboard,
                    &event.logical_key,
                    event.text.as_deref(),
                    mods,
                );
                for ev in evs {
                    self.dispatch_ui_event(ev, event_loop);
                }
                if let Some(w) = &self.window {
                    sync_window_ime(w, &self.mounted.tree, self.last_layout.as_ref());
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
                self.mounted.viewport_w = logical_w;
                self.mounted.viewport_h = logical_h;

                let now = Instant::now();
                let dt_s = now
                    .duration_since(self.last_motion_tick)
                    .as_secs_f64()
                    .clamp(1.0 / 240.0, 0.05);
                self.last_motion_tick = now;
                self.renderer.motion_profile = self.motion.effective_profile();
                let _ = self.motion.attach_from_tree(&self.mounted.tree, dt_s);
                let _ = self.motion.step(&mut self.mounted.tree, dt_s);

                let computed = self
                    .layout_engine
                    .compute(&self.mounted.tree, logical_w, logical_h);
                let layers = self.renderer.render_compositor_layers_scaled(
                    &self.mounted.tree,
                    &computed,
                    phys_w,
                    phys_h,
                    sf as f32,
                );

                let mut presented = false;
                if let Some(gpu) = &mut self.gpu {
                    let res = if layers.splat_viewports.is_empty()
                        && self.config.snapshot_and_exit_path.is_some()
                    {
                        let frame = self.renderer.render_scaled(
                            &self.mounted.tree,
                            &computed,
                            phys_w,
                            phys_h,
                            sf as f32,
                        );
                        gpu.present_rgba8(&frame.rgba8, phys_w as u32, phys_h as u32)
                    } else {
                        gpu.present_compositor(&self.mounted.tree, &computed, &layers)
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
                        build_accesskit_tree_update_scaled(&self.mounted.tree, &computed, sf);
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
                            &self.mounted.tree,
                            &computed,
                            phys_w,
                            phys_h,
                            sf as f32,
                        );
                        frame.to_png_bytes()
                    } else if let Some(gpu) = &mut self.gpu {
                        gpu.snapshot_compositor_png(&self.mounted.tree, &computed, &layers)
                    } else {
                        Err(String::from(
                            "GPU compositor unavailable for SplatViewport snapshot",
                        ))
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
                if self.motion.has_active_motion()
                    && let Some(w) = &self.window
                {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

/// Runs any declarative [`VuxApp`] inside a native cross-platform desktop window with full
/// pure-vector rendering, IME, OS clipboard, dynamic cursors, drag capture, KeyMap shortcuts,
/// file drops, close-interception, AccessKit, and async commands (`VUX-SPEC-10`).
pub fn run_vux_app<A: VuxApp>(config: WindowConfig, app: A) -> Result<(), String> {
    let event_loop = EventLoop::<VuxRuntimeEvent<A::Message>>::with_user_event()
        .build()
        .map_err(|e| format!("winit event_loop failed: {e}"))?;
    let proxy = event_loop.create_proxy();
    let mounted = MountedApp::new(app, config.width.max(1) as f32, config.height.max(1) as f32);
    let mut runner = VuxAppRunner {
        config,
        mounted,
        window: None,
        gpu: None,
        a11y_adapter: None,
        layout_engine: TaffyLayoutEngine::new(),
        renderer: VelloVectorRenderer::new(),
        motion: MotionController::new(),
        last_motion_tick: Instant::now(),
        clipboard: Arc::new(NativeClipboard::new()),
        executor: TaskExecutor::new(4),
        last_layout: None,
        scale_factor: 1.0,
        cursor_logical: (0.0, 0.0),
        left_pressed: false,
        last_click_time: Instant::now() - Duration::from_secs(10),
        last_click_pos: (0.0, 0.0),
        click_streak: 0,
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

/// Zero-Z-buffer headless `wgpu 30` offscreen frame presenter (`VUX-SPEC-12` P0.3 / `VUX-STRESS-03`).
///
/// Uploads rendered RGBA8 pure-vector layers to GPU texture memory and executes a hardware
/// full-screen compositing pass with `depth_stencil: None` (`z_buffer_bytes == 0`), proving real
/// GPU submission latency without requiring a visible OS window.
pub struct HeadlessGpuPresenter {
    adapter_name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    max_tex_dim: u32,
    upload: Option<(u32, u32, wgpu::Texture, wgpu::BindGroup)>,
    target: Option<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl HeadlessGpuPresenter {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .or_else(|_| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
                ..Default::default()
            }))
        })
        .map_err(|e| format!("wgpu headless request_adapter failed: {e}"))?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("vux-headless-gpu-bench-device"),
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("wgpu headless request_device failed: {e}"))?;

        let max_tex_dim = device
            .limits()
            .max_texture_dimension_2d
            .min(MAX_RENDER_DIM as u32)
            .max(1);
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-headless-blit-shader"),
            source: wgpu::ShaderSource::Wgsl(BLIT_WGSL.into()),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-headless-blit-bgl"),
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
            label: Some("vux-headless-blit-pl"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-headless-blit-pipeline"),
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
            adapter_name,
            device,
            queue,
            pipeline,
            bind_group_layout,
            sampler,
            max_tex_dim,
            upload: None,
            target: None,
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Always `0` — VectorUX hardware compositing never allocates a depth/stencil attachment.
    pub fn z_buffer_bytes(&self) -> usize {
        0
    }

    /// Uploads `rgba8` (`width * height * 4` bytes) and executes one `0 B` Z-buffer GPU compositing pass.
    /// Returns GPU upload + render-pass + completion wall-clock time in milliseconds.
    pub fn composite_rgba8(&mut self, width: u32, height: u32, rgba8: &[u8]) -> Result<f64, String> {
        let w = width.clamp(1, self.max_tex_dim);
        let h = height.clamp(1, self.max_tex_dim);
        let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if rgba8.len() < expected {
            return Err(format!(
                "rgba8 buffer too small ({} < {expected} for {w}x{h})",
                rgba8.len()
            ));
        }

        let need_up = self.upload.as_ref().is_none_or(|(uw, uh, _, _)| *uw != w || *uh != h);
        if need_up {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vux-headless-up"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vux-headless-bg"),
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
            self.upload = Some((w, h, tex, bg));
        }

        let need_tgt = self.target.as_ref().is_none_or(|(tw, th, _, _)| *tw != w || *th != h);
        if need_tgt {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vux-headless-rt"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.target = Some((w, h, tex, view));
        }

        let t0 = Instant::now();
        let (_, _, up_tex, up_bg) = self.upload.as_ref().expect("upload initialized");
        let (_, _, _, rt_view) = self.target.as_ref().expect("target initialized");
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: up_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba8[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-headless-blit-enc"),
            });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-headless-blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: rt_view,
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
            rpass.set_bind_group(0, up_bg, &[]);
            rpass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("wgpu headless poll failed: {e:?}"))?;
        Ok(t0.elapsed().as_secs_f64() * 1000.0)
    }
}
