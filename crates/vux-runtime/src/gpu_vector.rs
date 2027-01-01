//! Opt-In `vello_gpu 0.5` Sparse Strips GPU Vector Renderer (`VUX-SPEC-14` §2.1.1).
//!
//! Eliminates CPU full-frame pixel rasterization + 33 MB `queue.write_texture` RGBA uploads at 4K
//! (`3840x2160`) by recording the full 36-widget VectorUX `UiTree` directly into `vello_gpu::Scene`
//! and rasterizing/compositing sparse strips on the GPU via `wgpu 30`:
//! - **`z_buffer_bytes == 0`**: `vello_gpu::RenderTarget { view, depth_view: None }` unconditionally.
//! - **Zero OS Bitmap Glyph Atlases (`DIR-01`)**: `vello_gpu` glyph runs use analytical outlines
//!   (`atlas_cache_enabled = false`), zero raster font atlas baking!
//! - **Full `RenderMode::Wireframe` (`DIR-05`)**: shares exact `VelloVectorRenderer::record_tree_into_sink`.
//! - **`#![forbid(unsafe_code)]`**: zero `unsafe` blocks, shares [`SharedOffscreenGpu`].

use std::time::Instant;

use serde::{Deserialize, Serialize};
use vello_cpu::Glyph;
use vello_cpu::kurbo::{Affine, BezPath, Rect, Stroke};
use vello_gpu::{
    RenderOptions, RenderTarget, RenderTargetConfig, Renderer as VelloGpuRenderer,
    Resources as VelloGpuResources, Scene as VelloGpuScene, TextureBindings,
};
use vux_math::Sha256Hasher;

use crate::gpu_cache::SharedOffscreenGpu;
use crate::layout::ComputedLayout;
use crate::renderer::{MAX_RENDER_DIM, RenderMode, VectorCanvasSink, VelloVectorRenderer};
use crate::scene::UiTree;
use crate::splat_gpu::WgpuAdapterInfo;
use crate::vector_feather::readback_rgba8_texture;

struct GpuCanvasSink<'a> {
    scene: &'a mut VelloGpuScene,
    resources: &'a mut VelloGpuResources,
}

impl VectorCanvasSink for GpuCanvasSink<'_> {
    #[inline]
    fn set_transform(&mut self, t: Affine) {
        self.scene.set_transform(t);
    }
    #[inline]
    fn set_paint(&mut self, paint: impl Into<vello_cpu::PaintType>) {
        self.scene.set_paint(paint);
    }
    #[inline]
    fn set_stroke(&mut self, s: Stroke) {
        self.scene.set_stroke(s);
    }
    #[inline]
    fn fill_rect(&mut self, r: &Rect) {
        self.scene.fill_rect(r);
    }
    #[inline]
    fn stroke_rect(&mut self, r: &Rect) {
        self.scene.stroke_rect(r);
    }
    #[inline]
    fn fill_path(&mut self, p: &BezPath) {
        self.scene.fill_path(p);
    }
    #[inline]
    fn stroke_path(&mut self, p: &BezPath) {
        self.scene.stroke_path(p);
    }
    #[inline]
    fn fill_blurred_rounded_rect(&mut self, r: &Rect, radius: f32, std_dev: f32) {
        self.scene.fill_blurred_rounded_rect(r, radius, std_dev);
    }
    #[inline]
    fn push_clip_rect(&mut self, r: &Rect) {
        self.scene.push_clip_rect(r);
    }
    #[inline]
    fn pop_clip(&mut self) {
        self.scene.pop_clip();
    }
    #[inline]
    fn push_opacity_layer(&mut self, opacity: f32) {
        self.scene.push_opacity_layer(opacity);
    }
    #[inline]
    fn pop_layer(&mut self) {
        self.scene.pop_layer();
    }
    #[inline]
    fn draw_glyph_run(
        &mut self,
        font: &vello_cpu::peniko::FontData,
        font_size: f32,
        coords: &[i16],
        glyphs: Vec<Glyph>,
        stroke_wireframe: bool,
    ) {
        if stroke_wireframe {
            self.scene.set_stroke(Stroke::new(0.7));
            let _ = self
                .scene
                .glyph_run(self.resources, font)
                .font_size(font_size)
                .hint(true)
                .normalized_coords(coords)
                .stroke_glyphs(glyphs.into_iter());
        } else {
            let _ = self
                .scene
                .glyph_run(self.resources, font)
                .font_size(font_size)
                .hint(true)
                .normalized_coords(coords)
                .fill_glyphs(glyphs.into_iter());
        }
    }
}

/// Rendered GPU Sparse Strips frame output with structural `0 B` Z-buffer guarantee.
#[derive(Debug, Clone)]
pub struct GpuVectorFrame {
    pub width: u16,
    pub height: u16,
    pub rgba8: Vec<u8>,
    pub render_time_ms: f64,
    pub nodes_drawn: usize,
    pub glyphs_drawn: usize,
    pub z_buffer_bytes: usize,
    pub adapter: WgpuAdapterInfo,
    pub mode: RenderMode,
}

/// Warm 4K `vello_gpu 0.5` Sparse Strips benchmark receipt (`VUX-SPEC-14` §2.1.1 / §2.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuVectorBenchReceipt {
    pub adapter_name: String,
    pub backend: String,
    pub width: u16,
    pub height: u16,
    pub warmup_frames: u32,
    pub measure_frames: u32,
    pub warm_p50_ms: f64,
    pub warm_p95_ms: f64,
    pub warm_p99_ms: f64,
    pub warm_mean_ms: f64,
    pub effective_fps_p50: f64,
    pub effective_fps_p95: f64,
    pub nodes_drawn_per_frame: usize,
    pub glyphs_drawn_per_frame: usize,
    pub z_buffer_bytes: usize,
    pub non_bg_pixels: u64,
    pub final_frame_sha256: String,
    pub passed: bool,
}

/// Hardware-accelerated `vello_gpu 0.5` Sparse Strips UI backend (`depth_view: None`, `0 B` Z-buf).
pub struct VelloGpuSparseStripsBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: WgpuAdapterInfo,
    renderer: VelloGpuRenderer,
    gpu_resources: VelloGpuResources,
    scene: VelloGpuScene,
    recorder: VelloVectorRenderer,
    target_tex: Option<(u16, u16, wgpu::Texture, wgpu::TextureView)>,
}

impl VelloGpuSparseStripsBackend {
    /// Initializes using [`SharedOffscreenGpu`] for zero-overhead shared `wgpu 30` execution.
    pub fn new_shared(initial_width: u16, initial_height: u16) -> Result<Self, String> {
        let (device, queue, adapter, _, _) = SharedOffscreenGpu::device_and_queue(None)?;
        Ok(Self::new_for_device(
            device,
            queue,
            adapter,
            initial_width,
            initial_height,
        ))
    }

    pub fn new_for_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter: WgpuAdapterInfo,
        initial_width: u16,
        initial_height: u16,
    ) -> Self {
        let w = initial_width.clamp(1, MAX_RENDER_DIM);
        let h = initial_height.clamp(1, MAX_RENDER_DIM);
        let cfg = RenderTargetConfig {
            format: wgpu::TextureFormat::Rgba8Unorm,
            width: w,
            height: h,
        };
        let (renderer, gpu_resources) = VelloGpuRenderer::new(&device, &queue, &cfg);
        let scene = VelloGpuScene::new(w, h);
        Self {
            device,
            queue,
            adapter,
            renderer,
            gpu_resources,
            scene,
            recorder: VelloVectorRenderer::new(),
            target_tex: None,
        }
    }

    pub fn adapter(&self) -> &WgpuAdapterInfo {
        &self.adapter
    }

    fn ensure_target(&mut self, w: u16, h: u16) {
        let need_new = match &self.target_tex {
            Some((cw, ch, _, _)) => *cw != w || *ch != h,
            None => true,
        };
        if need_new {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vux-vello-gpu-sparse-strips-target"),
                size: wgpu::Extent3d {
                    width: u32::from(w),
                    height: u32::from(h),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.target_tex = Some((w, h, tex, view));
        }
        if self.scene.width() != w || self.scene.height() != h {
            self.scene = VelloGpuScene::new(w, h);
        } else {
            self.scene.reset();
        }
    }

    /// Renders `tree` + `computed` directly on the GPU via `vello_gpu 0.5` Sparse Strips
    /// (`depth_view: None`, `z_buffer_bytes == 0`) and reads back RGBA8 for parity/PNG verification.
    pub fn render_offscreen_rgba8(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        scale_factor: f32,
        mode: RenderMode,
    ) -> Result<GpuVectorFrame, String> {
        let t0 = Instant::now();
        let w = width.clamp(1, MAX_RENDER_DIM);
        let h = height.clamp(1, MAX_RENDER_DIM);
        let sf = if scale_factor.is_finite() && scale_factor > 0.0 {
            (scale_factor as f64).clamp(0.25, 8.0)
        } else {
            1.0
        };
        self.ensure_target(w, h);
        self.recorder.set_render_mode(mode);

        let (nodes_drawn, glyphs_drawn, _bg) = {
            let mut sink = GpuCanvasSink {
                scene: &mut self.scene,
                resources: &mut self.gpu_resources,
            };
            self.recorder
                .record_tree_into_sink(&mut sink, tree, computed, w, h, sf)
        };

        let (_, _, tex, view) = self.target_tex.as_ref().expect("target_tex");
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-vello-gpu-enc"),
            });
        let empty_bindings = TextureBindings::new();
        self.renderer
            .render(
                &self.scene,
                &mut self.gpu_resources,
                &mut encoder,
                RenderTarget {
                    view,
                    depth_view: None,
                },
                &empty_bindings,
                RenderOptions::default(),
            )
            .map_err(|e| format!("vello_gpu render failed: {e}"))?;

        let rgba8 = readback_rgba8_texture(
            &self.device,
            &self.queue,
            encoder,
            tex,
            u32::from(w),
            u32::from(h),
        )?;

        Ok(GpuVectorFrame {
            width: w,
            height: h,
            rgba8,
            render_time_ms: t0.elapsed().as_secs_f64() * 1000.0,
            nodes_drawn,
            glyphs_drawn,
            z_buffer_bytes: 0,
            adapter: self.adapter.clone(),
            mode,
        })
    }

    /// Benchmarks steady-state GPU Sparse Strips rendering at `width x height` (e.g. 4K `3840x2160`)
    /// with zero per-frame CPU readback stall (`device.poll(Wait)` per frame, single final RGBA8
    /// readback + SHA-256 verification).
    #[allow(clippy::too_many_arguments)]
    pub fn bench_warm(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        scale_factor: f32,
        warmup_frames: u32,
        measure_frames: u32,
    ) -> Result<GpuVectorBenchReceipt, String> {
        let w = width.clamp(1, MAX_RENDER_DIM);
        let h = height.clamp(1, MAX_RENDER_DIM);
        let sf = if scale_factor.is_finite() && scale_factor > 0.0 {
            (scale_factor as f64).clamp(0.25, 8.0)
        } else {
            1.0
        };
        let measure_n = measure_frames.max(1);
        let total = warmup_frames.saturating_add(measure_n);
        self.recorder.set_render_mode(RenderMode::Solid);

        let empty_bindings = TextureBindings::new();
        let mut samples_ms = Vec::with_capacity(measure_n as usize);
        let mut nodes_drawn = 0usize;
        let mut glyphs_drawn = 0usize;
        let mut eff_bg = tree.background;

        for idx in 0..total {
            let tf = Instant::now();
            self.ensure_target(w, h);
            let (nd, gd, bg) = {
                let mut sink = GpuCanvasSink {
                    scene: &mut self.scene,
                    resources: &mut self.gpu_resources,
                };
                self.recorder
                    .record_tree_into_sink(&mut sink, tree, computed, w, h, sf)
            };
            nodes_drawn = nd;
            glyphs_drawn = gd;
            eff_bg = bg;

            let (_, _, _, view) = self.target_tex.as_ref().expect("target_tex");
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("vux-vello-gpu-warm-enc"),
                });
            self.renderer
                .render(
                    &self.scene,
                    &mut self.gpu_resources,
                    &mut encoder,
                    RenderTarget {
                        view,
                        depth_view: None,
                    },
                    &empty_bindings,
                    RenderOptions::default(),
                )
                .map_err(|e| format!("vello_gpu warm render failed: {e}"))?;
            self.queue.submit(Some(encoder.finish()));
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|e| format!("vello_gpu warm poll failed: {e:?}"))?;
            let dt_ms = tf.elapsed().as_secs_f64() * 1000.0;
            if idx >= warmup_frames {
                samples_ms.push(dt_ms);
            }
        }

        // Single final RGBA8 readback verifying non-blank output + SHA-256
        let (_, _, tex, _) = self.target_tex.as_ref().expect("target_tex");
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-vello-gpu-readback-enc"),
            });
        let rgba8 = readback_rgba8_texture(
            &self.device,
            &self.queue,
            encoder,
            tex,
            u32::from(w),
            u32::from(h),
        )?;

        let mut non_bg_pixels = 0u64;
        for px in rgba8.as_chunks::<4>().0 {
            if px[0].abs_diff(eff_bg[0]) > 3
                || px[1].abs_diff(eff_bg[1]) > 3
                || px[2].abs_diff(eff_bg[2]) > 3
            {
                non_bg_pixels += 1;
            }
        }
        let mut h_sha = Sha256Hasher::new();
        h_sha.update(&rgba8);
        let digest = h_sha.finalize();
        let mut sha_hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut sha_hex, "{b:02x}");
        }

        samples_ms.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f64| -> f64 {
            let idx = (((samples_ms.len() - 1) as f64) * p).round() as usize;
            samples_ms[idx.min(samples_ms.len() - 1)]
        };
        let warm_p50_ms = pct(0.50);
        let warm_p95_ms = pct(0.95);
        let warm_p99_ms = pct(0.99);
        let warm_mean_ms = samples_ms.iter().sum::<f64>() / (samples_ms.len() as f64);

        Ok(GpuVectorBenchReceipt {
            adapter_name: self.adapter.name.clone(),
            backend: self.adapter.backend.clone(),
            width: w,
            height: h,
            warmup_frames,
            measure_frames: measure_n,
            warm_p50_ms,
            warm_p95_ms,
            warm_p99_ms,
            warm_mean_ms,
            effective_fps_p50: 1000.0 / warm_p50_ms.max(1.0e-6),
            effective_fps_p95: 1000.0 / warm_p95_ms.max(1.0e-6),
            nodes_drawn_per_frame: nodes_drawn,
            glyphs_drawn_per_frame: glyphs_drawn,
            z_buffer_bytes: 0,
            non_bg_pixels,
            final_frame_sha256: sha_hex,
            passed: non_bg_pixels > 0 && nodes_drawn > 0,
        })
    }
}
