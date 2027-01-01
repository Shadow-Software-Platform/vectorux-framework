//! SIMD + Multithreaded 2D Pure-Vector Renderer (`vello_cpu` 0.4 + `parley` 0.14 HarfRust glyphs).
//!
//! Renders every node in strict 5-pass painter/Z order (`0 B` hardware Z-buffer, `DIR-01`, `DIR-05`):
//! 1. Background fill (Solid or Wireframe vector-inspection obsidian backdrop)
//! 2. Normal document subtree with viewport/clip culling (chrome -> Parley text -> widget vectors -> children)
//! 3. Pure-vector scrollbars for scrollable containers
//! 4. Floating overlays (`Select`/`Combobox` popups, `MenuBar` dropdowns, `ContextMenu`, `Popover`, `Tooltip`, `ToastStack`)
//! 5. Top-layer `Modal` overlays (scrim -> modal shadow -> modal card -> modal text & children)
//!
//! Supports full [`RenderMode::Wireframe`] (`DIR-05`) proving empirically that every UI pixel
//! originates from pure analytical vectors (zero bitmap font atlases, zero raster PNG icons,
//! zero native OS widget bitmaps).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext,
    PositionedLayoutItem, StyleProperty,
};
use vello_cpu::color::AlphaColor;
use vello_cpu::kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Rect, RoundedRect, Shape, Stroke};
use vello_cpu::peniko::{ColorStop, ColorStops, Extend, Gradient, LinearGradientPosition};
use vello_cpu::{Glyph, Pixmap, RenderContext, Resources};
use vux_math::{MotionProfile, OklchColor};

use crate::bounds_tree::{
    BoundsTreeStats, DrawBatch, DrawBatchKind, DrawCallItem, batch_draw_calls,
};
use crate::icons::{IconAnimKind, VectorIconName, animated_icon_to_bezpath, icon_to_bezpath};
use crate::layout::{
    ComputedLayout, LayoutRect, context_menu_overlay_rect, menubar_overlay_rect,
    select_overlay_rect, toast_overlay_rect,
};
use crate::scene::{
    SplatCamera, SplatSourceRef, TextAlignMode, ToastLevel, UiNode, UiNodeId, UiNodeKind, UiTree,
    VectorChartKind, VectorDrawCmd, effective_table_col_widths, oklch_to_srgb_u8,
    table_visible_row_indices,
};
use crate::text_edit::build_ime_wavy_underline;

/// Maximum physical framebuffer dimension on either axis (prevents OOM / allocation panics).
pub const MAX_RENDER_DIM: u16 = 8192;

/// Rendering fidelity mode (`DIR-05`: full pure-vector wireframe inspection across all widgets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    #[default]
    Solid,
    Wireframe,
}

/// Physical and logical bounds of a visible [`UiNodeKind::SplatViewport`] within a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplatViewportRect {
    pub node_id: UiNodeId,
    pub logical_rect: LayoutRect,
    /// Clamped physical pixel rectangle `[x, y, width, height]` inside the compositor framebuffer.
    pub physical_rect: [u32; 4],
}

/// Multi-layer compositor output separating normal UI from top-layer `Modal`s and exposing
/// [`UiNodeKind::SplatViewport`] scissor regions (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`).
pub struct CompositorLayersFrame {
    pub width: u16,
    pub height: u16,
    pub scale_factor: f32,
    pub normal_layer_rgba8: Vec<u8>,
    pub modal_layer_rgba8: Vec<u8>,
    pub has_open_modals: bool,
    pub splat_viewports: Vec<SplatViewportRect>,
    pub render_time_ms: f64,
    pub nodes_drawn: usize,
    pub glyphs_drawn: usize,
}

/// Rendered RGBA8 frame with real wall-clock telemetry.
pub struct RenderFrame {
    pub width: u16,
    pub height: u16,
    /// Straight-alpha RGBA8 pixels (`width * height * 4` bytes).
    pub rgba8: Vec<u8>,
    pub pixmap: Pixmap,
    pub render_time_ms: f64,
    pub nodes_drawn: usize,
    pub glyphs_drawn: usize,
}

impl RenderFrame {
    /// Encodes a real compressed PNG byte buffer via `vello_cpu::Pixmap::into_png`.
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, String> {
        self.pixmap
            .clone()
            .into_png()
            .map_err(|e| format!("PNG encode failed: {e}"))
    }

    /// Reads straight-alpha `[r, g, b, a]` at pixel `(x, y)`.
    pub fn pixel_at(&self, x: u16, y: u16) -> [u8; 4] {
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if idx + 4 <= self.rgba8.len() {
            [
                self.rgba8[idx],
                self.rgba8[idx + 1],
                self.rgba8[idx + 2],
                self.rgba8[idx + 3],
            ]
        } else {
            [0, 0, 0, 0]
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct InlineLabelKey {
    text: String,
    size_q: u16,
    weight_q: u16,
    color: [u8; 4],
    max_w_q: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum GeomPathKey {
    RoundedRect {
        w_q4: u32,
        h_q4: u32,
        rad_q4: u32,
    },
    Icon {
        icon_disc: u16,
        size_q4: u32,
    },
}

const MAX_INLINE_LABEL_CACHE: usize = 2048;
const MAX_PATH_CACHE: usize = 4096;

/// Internal zero-overhead backend abstraction unifying `vello_cpu 0.5` (`RenderContext`) and
/// `vello_gpu 0.5` Sparse Strips (`Scene`) with identical 36-widget pure-vector geometry & text!
pub(crate) trait VectorCanvasSink {
    fn set_transform(&mut self, t: Affine);
    fn set_paint(&mut self, paint: impl Into<vello_cpu::PaintType>);
    fn set_stroke(&mut self, s: Stroke);
    fn fill_rect(&mut self, r: &Rect);
    fn stroke_rect(&mut self, r: &Rect);
    fn fill_path(&mut self, p: &BezPath);
    fn stroke_path(&mut self, p: &BezPath);
    fn fill_blurred_rounded_rect(&mut self, r: &Rect, radius: f32, std_dev: f32);
    fn push_clip_rect(&mut self, r: &Rect);
    fn pop_clip(&mut self);
    fn push_opacity_layer(&mut self, opacity: f32);
    fn pop_layer(&mut self);
    fn draw_glyph_run(
        &mut self,
        font: &vello_cpu::peniko::FontData,
        font_size: f32,
        coords: &[i16],
        glyphs: Vec<Glyph>,
        stroke_wireframe: bool,
    );
}

struct CpuCanvasSink<'a> {
    ctx: &'a mut RenderContext,
    resources: &'a mut Resources,
}

impl VectorCanvasSink for CpuCanvasSink<'_> {
    #[inline]
    fn set_transform(&mut self, t: Affine) {
        self.ctx.set_transform(t);
    }
    #[inline]
    fn set_paint(&mut self, paint: impl Into<vello_cpu::PaintType>) {
        self.ctx.set_paint(paint);
    }
    #[inline]
    fn set_stroke(&mut self, s: Stroke) {
        self.ctx.set_stroke(s);
    }
    #[inline]
    fn fill_rect(&mut self, r: &Rect) {
        self.ctx.fill_rect(r);
    }
    #[inline]
    fn stroke_rect(&mut self, r: &Rect) {
        self.ctx.stroke_rect(r);
    }
    #[inline]
    fn fill_path(&mut self, p: &BezPath) {
        self.ctx.fill_path(p);
    }
    #[inline]
    fn stroke_path(&mut self, p: &BezPath) {
        self.ctx.stroke_path(p);
    }
    #[inline]
    fn fill_blurred_rounded_rect(&mut self, r: &Rect, radius: f32, std_dev: f32) {
        self.ctx.fill_blurred_rounded_rect(r, radius, std_dev);
    }
    #[inline]
    fn push_clip_rect(&mut self, r: &Rect) {
        self.ctx.push_clip_rect(r);
    }
    #[inline]
    fn pop_clip(&mut self) {
        self.ctx.pop_clip();
    }
    #[inline]
    fn push_opacity_layer(&mut self, opacity: f32) {
        self.ctx.push_opacity_layer(opacity);
    }
    #[inline]
    fn pop_layer(&mut self) {
        self.ctx.pop_layer();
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
            self.ctx.set_stroke(Stroke::new(0.7));
            let _ = self
                .ctx
                .glyph_run(self.resources, font)
                .font_size(font_size)
                .hint(true)
                .normalized_coords(coords)
                .stroke_glyphs(glyphs.into_iter());
        } else {
            let _ = self
                .ctx
                .glyph_run(self.resources, font)
                .font_size(font_size)
                .hint(true)
                .normalized_coords(coords)
                .fill_glyphs(glyphs.into_iter());
        }
    }
}

/// Reusable `vello_cpu` SIMD + multithreaded pure-vector renderer with inline Parley label cache,
/// geometry-keyed `BezPath` cache (`VUX-SPEC-13` §5.1.1), and persistent framebuffer reuse
/// (`VUX-STRESS-03` zero-allocation hot frames).
pub struct VelloVectorRenderer {
    resources: Option<Resources>,
    cached_ctx: Option<(u16, u16, RenderContext)>,
    cached_pixmap: Option<(u16, u16, Pixmap)>,
    render_mode: RenderMode,
    pub motion_profile: MotionProfile,
    inline_font_cx: FontContext,
    inline_layout_cx: LayoutContext<[u8; 4]>,
    inline_labels: BTreeMap<InlineLabelKey, Layout<[u8; 4]>>,
    path_cache: BTreeMap<GeomPathKey, Arc<BezPath>>,
}

impl Default for VelloVectorRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl VelloVectorRenderer {
    pub fn new() -> Self {
        Self {
            resources: Some(Resources::new()),
            cached_ctx: None,
            cached_pixmap: None,
            render_mode: RenderMode::Solid,
            motion_profile: MotionProfile::Full,
            inline_font_cx: FontContext::new(),
            inline_layout_cx: LayoutContext::new(),
            inline_labels: BTreeMap::new(),
            path_cache: BTreeMap::new(),
        }
    }

    /// Number of cached local-origin vector `BezPath`s currently resident in `path_cache`.
    pub fn path_cache_len(&self) -> usize {
        self.path_cache.len()
    }

    /// Clears the geometry-keyed `BezPath` cache deterministically.
    pub fn clear_path_cache(&mut self) {
        self.path_cache.clear();
    }

    fn cached_rounded_rect_path(&mut self, w: f64, h: f64, rad: f64) -> Arc<BezPath> {
        let key = GeomPathKey::RoundedRect {
            w_q4: (w.max(0.0) * 16.0).round() as u32,
            h_q4: (h.max(0.0) * 16.0).round() as u32,
            rad_q4: (rad.max(0.0) * 16.0).round() as u32,
        };
        if let Some(p) = self.path_cache.get(&key) {
            return Arc::clone(p);
        }
        if self.path_cache.len() >= MAX_PATH_CACHE {
            self.path_cache.clear();
        }
        let path = Arc::new(RoundedRect::from_rect(Rect::new(0.0, 0.0, w, h), rad).to_path(0.1));
        self.path_cache.insert(key, Arc::clone(&path));
        path
    }

    fn cached_icon_path(&mut self, icon: VectorIconName, size: f64) -> Arc<BezPath> {
        let key = GeomPathKey::Icon {
            icon_disc: icon as u16,
            size_q4: (size.max(0.0) * 16.0).round() as u32,
        };
        if let Some(p) = self.path_cache.get(&key) {
            return Arc::clone(p);
        }
        if self.path_cache.len() >= MAX_PATH_CACHE {
            self.path_cache.clear();
        }
        let path = Arc::new(icon_to_bezpath(icon, 0.0, 0.0, size));
        self.path_cache.insert(key, Arc::clone(&path));
        path
    }

    fn fill_rounded_cached<S: VectorCanvasSink>(&mut self, ctx: &mut S, cur_xf: Affine, r: Rect, rad: f64) {
        if rad <= 0.25 {
            ctx.fill_rect(&r);
        } else {
            let path = self.cached_rounded_rect_path(r.width(), r.height(), rad);
            ctx.set_transform(cur_xf * Affine::translate((r.x0, r.y0)));
            ctx.fill_path(&path);
            ctx.set_transform(cur_xf);
        }
    }

    fn stroke_rounded_cached<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        cur_xf: Affine,
        r: Rect,
        rad: f64,
    ) {
        if rad <= 0.25 {
            ctx.stroke_rect(&r);
        } else {
            let path = self.cached_rounded_rect_path(r.width(), r.height(), rad);
            ctx.set_transform(cur_xf * Affine::translate((r.x0, r.y0)));
            ctx.stroke_path(&path);
            ctx.set_transform(cur_xf);
        }
    }

    pub fn render_mode(&self) -> RenderMode {
        self.render_mode
    }

    pub fn set_render_mode(&mut self, mode: RenderMode) {
        self.render_mode = mode;
    }

    /// Extracts visible frame draw primitives in strict painter order and batches non-overlapping
    /// same-style draws via [`crate::bounds_tree::BoundsTree`] (`0 B` Z-buffer, `0` order inversions;
    /// `VUX-SPEC-14` §5.1.5).
    pub fn plan_frame_draw_batches(
        &self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
    ) -> (Vec<DrawBatch>, BoundsTreeStats) {
        let viewport = LayoutRect {
            x: 0.0,
            y: 0.0,
            w: width as f32,
            h: height as f32,
        };
        let mut raw = Vec::with_capacity(computed.normal_paint_order.len() * 2);
        let mut draw_index = 0usize;
        for &nid in &computed.normal_paint_order {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if !node.visible {
                continue;
            }
            let Some(&rect) = computed.rects.get(&nid) else {
                continue;
            };
            let clipped = match computed.clip_rects.get(&nid) {
                Some(c) => rect.intersect(c),
                None => rect,
            };
            if clipped.w <= 0.0 || clipped.h <= 0.0 {
                continue;
            }
            if let Some(bg) = node.paint.background {
                let style_key = u32::from_le_bytes(bg) as u64
                    | (((node.paint.corner_radius * 4.0) as u32 as u64) << 32);
                raw.push(DrawCallItem {
                    draw_index,
                    node_id: nid,
                    kind: DrawBatchKind::FillRect,
                    style_key,
                    bounds: clipped,
                });
                draw_index += 1;
            }
            if node.paint.border_width > 0.0
                && let Some(bc) = node.paint.border_color
            {
                let style_key = u32::from_le_bytes(bc) as u64
                    | (((node.paint.border_width * 4.0) as u32 as u64) << 32);
                raw.push(DrawCallItem {
                    draw_index,
                    node_id: nid,
                    kind: DrawBatchKind::BorderStroke,
                    style_key,
                    bounds: clipped,
                });
                draw_index += 1;
            }
            if matches!(node.kind, UiNodeKind::VectorIcon { .. }) {
                let style_key = u32::from_le_bytes(node.text_style.color) as u64;
                raw.push(DrawCallItem {
                    draw_index,
                    node_id: nid,
                    kind: DrawBatchKind::VectorIcon,
                    style_key,
                    bounds: clipped,
                });
                draw_index += 1;
            } else if computed.text_layouts.contains_key(&nid) {
                let style_key = u32::from_le_bytes(node.text_style.color) as u64
                    | (((node.text_style.font_size * 4.0) as u32 as u64) << 32);
                raw.push(DrawCallItem {
                    draw_index,
                    node_id: nid,
                    kind: DrawBatchKind::TextRun,
                    style_key,
                    bounds: clipped,
                });
                draw_index += 1;
            }
        }
        batch_draw_calls(&raw, Some(viewport))
    }

    /// Renders `tree` at `1.0x` scale using the renderer's active [`RenderMode`].
    pub fn render(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
    ) -> RenderFrame {
        self.render_scaled(tree, computed, width, height, 1.0)
    }

    /// Renders `tree` at `1.0x` scale with an explicit one-shot [`RenderMode`] (`Solid` or `Wireframe`).
    pub fn render_with_mode(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        mode: RenderMode,
    ) -> RenderFrame {
        let prev = self.render_mode;
        self.render_mode = mode;
        let frame = self.render_scaled(tree, computed, width, height, 1.0);
        self.render_mode = prev;
        frame
    }

    /// Records the entire 5-pass pure-vector UI tree into any [`VectorCanvasSink`] (`vello_cpu`
    /// or `vello_gpu` Sparse Strips). Returns `(nodes_drawn, glyphs_drawn, effective_bg)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_tree_into_sink<S: VectorCanvasSink>(
        &mut self,
        sink: &mut S,
        tree: &UiTree,
        computed: &ComputedLayout,
        w: u16,
        h: u16,
        sf: f64,
    ) -> (usize, usize, [u8; 4]) {
        let logical_w = (w as f64) / sf;
        let logical_h = (h as f64) / sf;
        let vp_clip = LayoutRect {
            x: 0.0,
            y: 0.0,
            w: logical_w as f32,
            h: logical_h as f32,
        };
        let mut nodes_drawn = 0usize;
        let mut glyphs_drawn = 0usize;

        // Pass 1: Clear full physical framebuffer cleanly at identity transform
        sink.set_transform(Affine::IDENTITY);
        let bg = if self.render_mode == RenderMode::Wireframe {
            [8, 12, 20, 255]
        } else {
            tree.background
        };
        sink.set_paint(rgba_color(bg));
        sink.fill_rect(&Rect::new(0.0, 0.0, w as f64, h as f64));

        let base_xf = Affine::scale(sf);
        sink.set_transform(base_xf);

        // Pass 2: Normal document subtree with viewport/clip culling
        let mut visited = BTreeSet::new();
        self.render_subtree(
            sink,
            tree,
            computed,
            tree.root,
            false,
            false,
            vp_clip,
            base_xf,
            &mut visited,
            &mut nodes_drawn,
            &mut glyphs_drawn,
        );

        // Pass 4: Floating overlays
        self.draw_floating_overlays(
            sink,
            tree,
            computed,
            logical_w as f32,
            logical_h as f32,
            &mut nodes_drawn,
            &mut glyphs_drawn,
        );

        // Pass 5: Open top-layer Modals strictly AFTER all normal + floating overlay layers
        let live_modals: BTreeSet<UiNodeId> = tree.open_modal_roots().into_iter().collect();
        for &modal_id in &computed.modal_roots {
            if !live_modals.contains(&modal_id)
                || !computed.rects.get(&modal_id).is_some_and(|r| r.is_finite())
            {
                continue;
            }
            if let Some(m) = tree.get(modal_id)
                && m.visible
                && let UiNodeKind::Modal {
                    open: true,
                    scrim_color,
                    ..
                } = m.kind
            {
                if self.render_mode == RenderMode::Wireframe {
                    sink.set_paint(rgba_color([8, 12, 20, 180]));
                    sink.fill_rect(&Rect::new(0.0, 0.0, logical_w, logical_h));
                } else {
                    sink.set_paint(rgba_color(scrim_color));
                    sink.fill_rect(&Rect::new(0.0, 0.0, logical_w, logical_h));
                }
                let mut m_visited = BTreeSet::new();
                self.render_subtree(
                    sink,
                    tree,
                    computed,
                    modal_id,
                    true,
                    false,
                    vp_clip,
                    base_xf,
                    &mut m_visited,
                    &mut nodes_drawn,
                    &mut glyphs_drawn,
                );
            }
        }
        (nodes_drawn, glyphs_drawn, bg)
    }

    /// Renders `tree` (laid out in logical pixels) into a physical `width x height` RGBA8
    /// [`RenderFrame`] with HiDPI `scale_factor` applied via Vello's vector transform matrix.
    pub fn render_scaled(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        scale_factor: f32,
    ) -> RenderFrame {
        let t0 = Instant::now();
        let w = width.clamp(1, MAX_RENDER_DIM);
        let h = height.clamp(1, MAX_RENDER_DIM);
        let sf = if scale_factor.is_finite() && scale_factor > 0.0 {
            (scale_factor as f64).clamp(0.25, 8.0)
        } else {
            1.0
        };

        let mut ctx = match self.cached_ctx.take() {
            Some((cw, ch, mut c)) if cw == w && ch == h => {
                c.reset();
                c
            }
            _ => RenderContext::new(w, h),
        };
        let mut resources = self.resources.take().unwrap_or_default();
        let (nodes_drawn, glyphs_drawn, bg) = {
            let mut sink = CpuCanvasSink {
                ctx: &mut ctx,
                resources: &mut resources,
            };
            self.record_tree_into_sink(&mut sink, tree, computed, w, h, sf)
        };

        ctx.flush();
        let mut pixmap = Pixmap::new(w, h);
        ctx.render(&mut pixmap, &mut resources);
        self.resources = Some(resources);
        self.cached_ctx = Some((w, h, ctx));

        let rgba8 = if bg[3] == 255 {
            pixmap.data_as_u8_slice().to_vec()
        } else {
            premul_pixmap_to_straight_rgba8(&pixmap)
        };

        RenderFrame {
            width: w,
            height: h,
            rgba8,
            pixmap,
            render_time_ms: t0.elapsed().as_secs_f64() * 1000.0,
            nodes_drawn,
            glyphs_drawn,
        }
    }

    /// Zero-allocation hot-path renderer reusing both `RenderContext` and `Pixmap` across frames
    /// and writing straight RGBA8 pixels directly into caller-owned `out_rgba8` (`VUX-STRESS-03`).
    /// Returns `(nodes_drawn, glyphs_drawn, render_time_ms)`.
    pub fn render_rgba8_into(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        scale_factor: f32,
        out_rgba8: &mut Vec<u8>,
    ) -> (usize, usize, f64) {
        let t0 = Instant::now();
        let w = width.clamp(1, MAX_RENDER_DIM);
        let h = height.clamp(1, MAX_RENDER_DIM);
        let sf = if scale_factor.is_finite() && scale_factor > 0.0 {
            (scale_factor as f64).clamp(0.25, 8.0)
        } else {
            1.0
        };

        let mut ctx = match self.cached_ctx.take() {
            Some((cw, ch, mut c)) if cw == w && ch == h => {
                c.reset();
                c
            }
            _ => RenderContext::new(w, h),
        };
        let mut resources = self.resources.take().unwrap_or_default();
        let (nodes_drawn, glyphs_drawn, bg) = {
            let mut sink = CpuCanvasSink {
                ctx: &mut ctx,
                resources: &mut resources,
            };
            self.record_tree_into_sink(&mut sink, tree, computed, w, h, sf)
        };

        ctx.flush();
        let mut pixmap = match self.cached_pixmap.take() {
            Some((pw, ph, p)) if pw == w && ph == h => p,
            _ => Pixmap::new(w, h),
        };
        ctx.render(&mut pixmap, &mut resources);
        self.resources = Some(resources);
        self.cached_ctx = Some((w, h, ctx));

        let src = pixmap.data_as_u8_slice();
        out_rgba8.resize(src.len(), 0);
        if bg[3] == 255 {
            out_rgba8.copy_from_slice(src);
        } else {
            let (src_chunks, _) = src.as_chunks::<4>();
            let (dst_chunks, _) = out_rgba8.as_chunks_mut::<4>();
            for (d, p) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
                let a = p[3];
                if a == 255 {
                    *d = *p;
                } else if a == 0 {
                    *d = [0, 0, 0, 0];
                } else {
                    let inv = 255.0 / (a as f32);
                    *d = [
                        ((p[0] as f32 * inv + 0.5) as u32).min(255) as u8,
                        ((p[1] as f32 * inv + 0.5) as u32).min(255) as u8,
                        ((p[2] as f32 * inv + 0.5) as u32).min(255) as u8,
                        a,
                    ];
                }
            }
        }
        self.cached_pixmap = Some((w, h, pixmap));
        (nodes_drawn, glyphs_drawn, t0.elapsed().as_secs_f64() * 1000.0)
    }

    /// Renders `tree` into separate compositor layers for the `wgpu 30` 4-pass compositor
    /// (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`).
    pub fn render_compositor_layers_scaled(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
        scale_factor: f32,
    ) -> CompositorLayersFrame {
        let t0 = Instant::now();
        let w = width.clamp(1, MAX_RENDER_DIM);
        let h = height.clamp(1, MAX_RENDER_DIM);
        let sf = if scale_factor.is_finite() && scale_factor > 0.0 {
            (scale_factor as f64).clamp(0.25, 8.0)
        } else {
            1.0
        };
        let logical_w = (w as f64) / sf;
        let logical_h = (h as f64) / sf;
        let vp_clip = LayoutRect {
            x: 0.0,
            y: 0.0,
            w: logical_w as f32,
            h: logical_h as f32,
        };

        let mut splat_viewports = Vec::new();
        for &nid in &computed.normal_paint_order {
            if let Some(node) = tree.get(nid)
                && node.visible
                && matches!(node.kind, UiNodeKind::SplatViewport { .. })
                && let Some(&rect) = computed.rects.get(&nid)
                && rect.is_finite()
            {
                let eff = match computed.clip_rects.get(&nid) {
                    Some(c) => rect.intersect(c),
                    None => rect,
                };
                let x0 = ((eff.x as f64 * sf).floor().max(0.0) as u32).min(w as u32);
                let y0 = ((eff.y as f64 * sf).floor().max(0.0) as u32).min(h as u32);
                let x1 = (((eff.x + eff.w) as f64 * sf).ceil().max(0.0) as u32).min(w as u32);
                let y1 = (((eff.y + eff.h) as f64 * sf).ceil().max(0.0) as u32).min(h as u32);
                let pw = x1.saturating_sub(x0);
                let ph = y1.saturating_sub(y0);
                if pw > 0 && ph > 0 {
                    splat_viewports.push(SplatViewportRect {
                        node_id: nid,
                        logical_rect: eff,
                        physical_rect: [x0, y0, pw, ph],
                    });
                }
            }
        }

        let mut nodes_drawn = 0usize;
        let mut glyphs_drawn = 0usize;

        let mut ctx = match self.cached_ctx.take() {
            Some((cw, ch, mut c)) if cw == w && ch == h => {
                c.reset();
                c
            }
            _ => RenderContext::new(w, h),
        };
        let mut resources = self.resources.take().unwrap_or_default();
        let base_xf = Affine::scale(sf);
        {
            let mut sink = CpuCanvasSink {
                ctx: &mut ctx,
                resources: &mut resources,
            };
            sink.set_transform(base_xf);
            let mut visited = BTreeSet::new();
            self.render_subtree(
                &mut sink,
                tree,
                computed,
                tree.root,
                false,
                true,
                vp_clip,
                base_xf,
                &mut visited,
                &mut nodes_drawn,
                &mut glyphs_drawn,
            );
            self.draw_floating_overlays(
                &mut sink,
                tree,
                computed,
                logical_w as f32,
                logical_h as f32,
                &mut nodes_drawn,
                &mut glyphs_drawn,
            );
        }
        ctx.flush();
        let mut normal_pixmap = Pixmap::new(w, h);
        ctx.render(&mut normal_pixmap, &mut resources);
        let mut normal_layer_rgba8 = premul_pixmap_to_straight_rgba8(&normal_pixmap);

        for sv in &splat_viewports {
            let [rx, ry, rw, rh] = sv.physical_rect;
            for py in ry..(ry + rh) {
                let row = (py as usize) * (w as usize);
                for px in rx..(rx + rw) {
                    let o = (row + (px as usize)) * 4;
                    normal_layer_rgba8[o] = 0;
                    normal_layer_rgba8[o + 1] = 0;
                    normal_layer_rgba8[o + 2] = 0;
                    normal_layer_rgba8[o + 3] = 0;
                }
            }
        }

        if !splat_viewports.is_empty() {
            ctx.reset();
            {
                let mut sink = CpuCanvasSink {
                    ctx: &mut ctx,
                    resources: &mut resources,
                };
                sink.set_transform(base_xf);
                for sv in &splat_viewports {
                    let mut sv_visited = BTreeSet::new();
                    self.render_subtree(
                        &mut sink,
                        tree,
                        computed,
                        sv.node_id,
                        false,
                        false,
                        vp_clip,
                        base_xf,
                        &mut sv_visited,
                        &mut nodes_drawn,
                        &mut glyphs_drawn,
                    );
                }
            }
            ctx.flush();
            let mut overlay_pixmap = Pixmap::new(w, h);
            ctx.render(&mut overlay_pixmap, &mut resources);
            let overlay_rgba8 = premul_pixmap_to_straight_rgba8(&overlay_pixmap);
            alpha_over_straight_rgba8(&mut normal_layer_rgba8, &overlay_rgba8);
        }

        let live_modals: BTreeSet<UiNodeId> = tree.open_modal_roots().into_iter().collect();
        let mut has_open_modals = false;
        let mut modal_layer_rgba8 = vec![0u8; (w as usize) * (h as usize) * 4];
        if !live_modals.is_empty() {
            ctx.reset();
            {
                let mut sink = CpuCanvasSink {
                    ctx: &mut ctx,
                    resources: &mut resources,
                };
                sink.set_transform(base_xf);
                for &modal_id in &computed.modal_roots {
                    if !live_modals.contains(&modal_id)
                        || !computed.rects.get(&modal_id).is_some_and(|r| r.is_finite())
                    {
                        continue;
                    }
                    if let Some(m) = tree.get(modal_id)
                        && m.visible
                        && let UiNodeKind::Modal {
                            open: true,
                            scrim_color,
                            ..
                        } = m.kind
                    {
                        has_open_modals = true;
                        sink.set_paint(rgba_color(scrim_color));
                        sink.fill_rect(&Rect::new(0.0, 0.0, logical_w, logical_h));
                        let mut m_visited = BTreeSet::new();
                        self.render_subtree(
                            &mut sink,
                            tree,
                            computed,
                            modal_id,
                            true,
                            false,
                            vp_clip,
                            base_xf,
                            &mut m_visited,
                            &mut nodes_drawn,
                            &mut glyphs_drawn,
                        );
                    }
                }
            }
            if has_open_modals {
                ctx.flush();
                let mut modal_pixmap = Pixmap::new(w, h);
                ctx.render(&mut modal_pixmap, &mut resources);
                modal_layer_rgba8 = premul_pixmap_to_straight_rgba8(&modal_pixmap);
            }
        }

        self.resources = Some(resources);
        self.cached_ctx = Some((w, h, ctx));

        CompositorLayersFrame {
            width: w,
            height: h,
            scale_factor: sf as f32,
            normal_layer_rgba8,
            modal_layer_rgba8,
            has_open_modals,
            splat_viewports,
            render_time_ms: t0.elapsed().as_secs_f64() * 1000.0,
            nodes_drawn,
            glyphs_drawn,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_subtree<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        tree: &UiTree,
        computed: &ComputedLayout,
        node_id: UiNodeId,
        allow_modal: bool,
        skip_splat_viewports: bool,
        active_clip: LayoutRect,
        parent_xf: Affine,
        visited: &mut BTreeSet<UiNodeId>,
        nodes_drawn: &mut usize,
        glyphs_drawn: &mut usize,
    ) {
        if !visited.insert(node_id) {
            return;
        }
        let Some(node) = tree.get(node_id) else {
            return;
        };
        if !node.visible {
            return;
        }
        if !allow_modal && matches!(node.kind, UiNodeKind::Modal { .. }) {
            return;
        }
        if matches!(
            node.kind,
            UiNodeKind::ContextMenu { .. }
                | UiNodeKind::Popover { .. }
                | UiNodeKind::Tooltip { .. }
                | UiNodeKind::ToastStack { .. }
        ) {
            return;
        }
        let is_splat_vp = matches!(node.kind, UiNodeKind::SplatViewport { .. });
        if skip_splat_viewports && is_splat_vp {
            return;
        }
        let Some(&rect) = computed.rects.get(&node_id) else {
            return;
        };
        if !rect.is_finite() {
            return;
        }

        let is_vector_canvas = matches!(node.kind, UiNodeKind::VectorCanvas { .. });
        let pushes_clip = node.layout.clip_overflow
            || matches!(
                node.kind,
                UiNodeKind::ScrollView { .. }
                    | UiNodeKind::Table { .. }
                    | UiNodeKind::TreeView { .. }
                    | UiNodeKind::FileBrowser { .. }
                    | UiNodeKind::Textarea { .. }
                    | UiNodeKind::VectorCanvas { .. }
                    | UiNodeKind::SplatViewport { .. }
            );
        // Viewport & scroll-clip culling: O(visible) rendering even for 10,000-node ScrollViews!
        let sub_bounds = computed.subtree_bounds.get(&node_id).copied().unwrap_or(rect);
        let node_xf_spec = tree
            .node_transforms
            .get(&node_id)
            .copied()
            .map(|t| t.sanitized());
        let has_affine_motion = node_xf_spec.is_some_and(|t| !t.is_identity());
        if !has_affine_motion && !sub_bounds.intersects_strict(&active_clip, 0.0) {
            return;
        }
        let visible_in_clip = has_affine_motion || rect.intersects_strict(&active_clip, 0.0);
        if !visible_in_clip && (node.children.is_empty() || pushes_clip) {
            return;
        }

        let local_xf = if let Some(t) = node_xf_spec
            && !t.is_identity()
        {
            let cx = rect.x as f64 + rect.w as f64 * 0.5;
            let cy = rect.y as f64 + rect.h as f64 * 0.5;
            let local = Affine::translate((cx + t.tx as f64, cy + t.ty as f64))
                * Affine::scale_non_uniform(t.sx as f64, t.sy as f64)
                * Affine::translate((-cx, -cy));
            let combined = parent_xf * local;
            ctx.set_transform(combined);
            combined
        } else {
            parent_xf
        };

        let base_op = if node.paint.opacity.is_finite() {
            node.paint.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let xf_op = node_xf_spec.map_or(1.0, |t| t.opacity);
        let perm_op = if node.permission.is_denied() { 0.62 } else { 1.0 };
        let op = (base_op * xf_op * perm_op).clamp(0.0, 1.0);
        let pushed_opacity = op < 0.999;
        if pushed_opacity {
            ctx.push_opacity_layer(op);
        }

        if visible_in_clip {
            if is_splat_vp {
                self.draw_node_border_only(ctx, local_xf, tree, node, rect);
            } else {
                self.draw_node_chrome(ctx, local_xf, tree, node, rect);
            }
            *nodes_drawn += 1;
        }

        let next_clip = if pushes_clip {
            let inset = if is_vector_canvas || is_splat_vp {
                let bw = if node.paint.border_width.is_finite() {
                    node.paint.border_width.max(1.0)
                } else {
                    1.0
                };
                (bw + 0.5).min(rect.w * 0.25).min(rect.h * 0.25).max(0.0)
            } else {
                0.0
            };
            let clip_r = LayoutRect {
                x: rect.x + inset,
                y: rect.y + inset,
                w: (rect.w - 2.0 * inset).max(0.0),
                h: (rect.h - 2.0 * inset).max(0.0),
            };
            ctx.push_clip_rect(&Rect::new(
                clip_r.x as f64,
                clip_r.y as f64,
                (clip_r.x + clip_r.w) as f64,
                (clip_r.y + clip_r.h) as f64,
            ));
            active_clip.intersect(&clip_r)
        } else {
            active_clip
        };

        if visible_in_clip {
            // Draw selection highlight strictly BEFORE text glyphs so glyphs remain crisp
            if matches!(
                node.kind,
                UiNodeKind::Input { .. } | UiNodeKind::Textarea { .. }
            ) && let Some(pl) = computed.text_layouts.get(&node_id)
            {
                self.draw_text_selection_and_ime(ctx, tree, node, rect, pl);
            }

            if !is_splat_vp && let Some(pl) = computed.text_layouts.get(&node_id) {
                self.draw_node_text(ctx, tree, node, rect, pl, glyphs_drawn);
            }

            self.draw_widget_details(
                ctx,
                local_xf,
                tree,
                computed,
                node,
                rect,
                computed.text_layouts.get(&node_id),
                glyphs_drawn,
            );
        }

        let skip_children = matches!(
            node.kind,
            UiNodeKind::Accordion {
                expanded: false,
                ..
            }
        );
        if !skip_children {
            let can_bsearch_y = computed.monotonic_y_scrollviews.contains(&node_id)
                && !tree
                    .node_transforms
                    .keys()
                    .any(|k| computed.clip_rects.contains_key(k));
            if can_bsearch_y {
                let clip_top = next_clip.y;
                let clip_bot = next_clip.y + next_clip.h;
                let start = node.children.partition_point(|&cid| {
                    computed
                        .subtree_bounds
                        .get(&cid)
                        .is_some_and(|sb| sb.y + sb.h <= clip_top)
                });
                for &cid in &node.children[start..] {
                    if computed
                        .subtree_bounds
                        .get(&cid)
                        .is_some_and(|sb| sb.y >= clip_bot)
                    {
                        break;
                    }
                    self.render_subtree(
                        ctx,
                        tree,
                        computed,
                        cid,
                        false,
                        skip_splat_viewports,
                        next_clip,
                        local_xf,
                        visited,
                        nodes_drawn,
                        glyphs_drawn,
                    );
                }
            } else {
                for &cid in &node.children {
                    self.render_subtree(
                        ctx,
                        tree,
                        computed,
                        cid,
                        false,
                        skip_splat_viewports,
                        next_clip,
                        local_xf,
                        visited,
                        nodes_drawn,
                        glyphs_drawn,
                    );
                }
            }
        }

        // Pass 3: Pure-vector scrollbar overlays on top of clipped ScrollView content
        if visible_in_clip && let UiNodeKind::ScrollView { scroll_y } = node.kind {
            let max_y = computed.scroll_max_y.get(&node_id).copied().unwrap_or(0.0);
            let max_x = computed.scroll_max_x.get(&node_id).copied().unwrap_or(0.0);
            self.draw_vector_scrollbars(ctx, rect, scroll_y, max_y, tree.scroll_x(node_id), max_x);
        }

        if pushes_clip {
            ctx.pop_clip();
            if visible_in_clip && (is_vector_canvas || is_splat_vp) {
                // Re-stroke container frame on top so inner geometry never overpaints rounded borders.
                self.draw_node_border_only(ctx, local_xf, tree, node, rect);
            }
        }
        if pushed_opacity {
            ctx.pop_layer();
        }
        if has_affine_motion {
            ctx.set_transform(parent_xf);
        }
    }

    fn draw_node_chrome<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        cur_xf: Affine,
        tree: &UiTree,
        node: &UiNode,
        r: LayoutRect,
    ) {
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        let cr_raw = if node.paint.corner_radius.is_finite() {
            node.paint.corner_radius.max(0.0)
        } else {
            0.0
        };
        let rad = (cr_raw as f64).min((r.w.min(r.h).max(0.0) * 0.5) as f64);
        let feather_px = if node.paint.feather_px.is_finite() {
            node.paint.feather_px.max(0.0)
        } else {
            0.0
        };

        if self.render_mode == RenderMode::Wireframe {
            let col = if node.a11y.focused || tree.active_node == Some(node.id) {
                [255, 196, 64, 255]
            } else if node.is_interactive() {
                [72, 224, 255, 235]
            } else {
                [112, 168, 220, 130]
            };
            let w = if node.a11y.focused { 1.8 } else { 1.0 };
            ctx.set_paint(rgba_color(col));
            ctx.set_stroke(Stroke::new(w));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
            if feather_px > 0.5 {
                let env = kr.inflate(f64::from(feather_px * 2.0), f64::from(feather_px * 2.0));
                ctx.set_paint(rgba_color([96, 230, 255, 120]));
                ctx.set_stroke(Stroke::new(0.8));
                self.stroke_rounded_cached(ctx, cur_xf, env, rad + f64::from(feather_px));
            }
            return;
        }

        // 1. Real Gaussian-blurred drop shadow
        if let Some(sc) = node.paint.shadow_color
            && node.paint.shadow_blur.is_finite()
            && node.paint.shadow_blur > 0.5
        {
            let oy = if node.paint.shadow_offset_y.is_finite() {
                node.paint.shadow_offset_y as f64
            } else {
                0.0
            };
            let sr = Rect::new(kr.x0, kr.y0 + oy, kr.x1, kr.y1 + oy);
            ctx.set_paint(rgba_color(sc));
            ctx.fill_blurred_rounded_rect(&sr, rad as f32, node.paint.shadow_blur);
        }

        // 2. Gradient or solid fill
        if let Some(grad) = node.paint.gradient {
            let angle_deg = if grad.angle_deg.is_finite() {
                grad.angle_deg as f64
            } else {
                0.0
            };
            let angle = angle_deg.to_radians();
            let half_dx = (kr.width() * 0.5) * angle.cos();
            let half_dy = (kr.height() * 0.5) * angle.sin();
            if rad <= 0.25 {
                let cx = (kr.x0 + kr.x1) * 0.5;
                let cy = (kr.y0 + kr.y1) * 0.5;
                let gradient = Gradient {
                    kind: LinearGradientPosition {
                        start: Point::new(cx - half_dx, cy - half_dy),
                        end: Point::new(cx + half_dx, cy + half_dy),
                    }
                    .into(),
                    stops: ColorStops::from(
                        &[
                            ColorStop::from((0.0f32, rgba_color(grad.start))),
                            ColorStop::from((1.0f32, rgba_color(grad.end))),
                        ][..],
                    ),
                    extend: Extend::Pad,
                    ..Default::default()
                };
                ctx.set_paint(gradient);
                ctx.fill_rect(&kr);
            } else {
                let cx = kr.width() * 0.5;
                let cy = kr.height() * 0.5;
                let gradient = Gradient {
                    kind: LinearGradientPosition {
                        start: Point::new(cx - half_dx, cy - half_dy),
                        end: Point::new(cx + half_dx, cy + half_dy),
                    }
                    .into(),
                    stops: ColorStops::from(
                        &[
                            ColorStop::from((0.0f32, rgba_color(grad.start))),
                            ColorStop::from((1.0f32, rgba_color(grad.end))),
                        ][..],
                    ),
                    extend: Extend::Pad,
                    ..Default::default()
                };
                ctx.set_paint(gradient);
                self.fill_rounded_cached(ctx, cur_xf, kr, rad);
            }
        } else if let Some(bg) = node.paint.background {
            ctx.set_paint(rgba_color(bg));
            if feather_px > 0.25 {
                ctx.fill_blurred_rounded_rect(&kr, rad as f32, feather_px);
            } else {
                self.fill_rounded_cached(ctx, cur_xf, kr, rad);
            }
        }

        // Subtle interactive hover highlight sheen
        if tree.hovered_node == Some(node.id) && node.is_interactive() && !node.a11y.disabled {
            ctx.set_paint(rgba_color([255, 255, 255, 18]));
            self.fill_rounded_cached(ctx, cur_xf, kr, rad);
        }

        // 3. Crisp vector border stroke (or visible keyboard focus ring)
        let bw = if node.paint.border_width.is_finite() {
            node.paint.border_width.max(0.0)
        } else {
            0.0
        };
        if let Some(bc) = node.paint.border_color
            && bw > 0.0
        {
            let stroke_col = if node.a11y.focused {
                [108, 168, 255, 255]
            } else {
                bc
            };
            ctx.set_paint(rgba_color(stroke_col));
            ctx.set_stroke(Stroke::new(bw as f64));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
        } else if node.a11y.focused && node.is_interactive() {
            ctx.set_paint(rgba_color([108, 168, 255, 255]));
            ctx.set_stroke(Stroke::new(2.0));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
        }

        // Pure-vector RBAC lock indicator painted strictly inside existing bounds (0.0 px layout delta)
        if !node.permission.allows_mutation() && node.is_interactive() && r.w >= 24.0 && r.h >= 24.0 {
            let lx = (r.x + r.w - 13.0) as f64;
            let ly = (r.y + 6.0) as f64;
            let col = if node.permission.is_denied() {
                [235, 118, 128, 225]
            } else {
                [172, 192, 224, 215]
            };
            let mut shackle = BezPath::new();
            shackle.move_to((lx + 2.0, ly + 4.0));
            shackle.quad_to((lx + 4.5, ly - 0.5), (lx + 7.0, ly + 4.0));
            ctx.set_paint(rgba_color(col));
            ctx.set_stroke(Stroke::new(1.3).with_caps(Cap::Round));
            ctx.stroke_path(&shackle);
            let body = Rect::new(lx + 1.0, ly + 4.0, lx + 8.0, ly + 9.5);
            if self.render_mode == RenderMode::Wireframe {
                self.stroke_rounded_cached(ctx, cur_xf, body, 1.5);
            } else {
                self.fill_rounded_cached(ctx, cur_xf, body, 1.5);
            }
        }
    }

    fn draw_node_border_only<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        cur_xf: Affine,
        tree: &UiTree,
        node: &UiNode,
        r: LayoutRect,
    ) {
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        let cr_raw = if node.paint.corner_radius.is_finite() {
            node.paint.corner_radius.max(0.0)
        } else {
            0.0
        };
        let rad = (cr_raw as f64).min((r.w.min(r.h).max(0.0) * 0.5) as f64);
        if self.render_mode == RenderMode::Wireframe {
            ctx.set_paint(rgba_color([120, 255, 180, 220]));
            ctx.set_stroke(Stroke::new(1.5));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
            return;
        }
        let bw = if node.paint.border_width.is_finite() {
            node.paint.border_width.max(0.0)
        } else {
            0.0
        };
        if let Some(bc) = node.paint.border_color
            && bw > 0.0
        {
            let stroke_col = if node.a11y.focused || tree.hovered_node == Some(node.id) {
                [108, 168, 255, 255]
            } else {
                bc
            };
            ctx.set_paint(rgba_color(stroke_col));
            ctx.set_stroke(Stroke::new(bw as f64));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
        } else if node.a11y.focused {
            ctx.set_paint(rgba_color([108, 168, 255, 255]));
            ctx.set_stroke(Stroke::new(2.0));
            self.stroke_rounded_cached(ctx, cur_xf, kr, rad);
        }
    }

    fn text_origin_for_node(
        &self,
        tree: &UiTree,
        node: &UiNode,
        rect: LayoutRect,
        pl: &parley::Layout<[u8; 4]>,
    ) -> (f32, f32) {
        let pad_left_raw = if node.layout.padding[3].is_finite() {
            node.layout.padding[3].max(0.0)
        } else {
            0.0
        };
        let pad_right_raw = if node.layout.padding[1].is_finite() {
            node.layout.padding[1].max(0.0)
        } else {
            0.0
        };
        let pad_top_raw = if node.layout.padding[0].is_finite() {
            node.layout.padding[0].max(0.0)
        } else {
            0.0
        };
        let pad_left = pad_left_raw
            + match node.kind {
                UiNodeKind::Checkbox { .. } => 26.0,
                UiNodeKind::Switch { .. } => 46.0,
                UiNodeKind::Accordion { .. } => 22.0,
                _ => 0.0,
            };
        let inner_w = (rect.w - pad_left - pad_right_raw).max(0.0);
        let align_dx = if !node.text_style.wrap {
            match node.text_style.align {
                TextAlignMode::Start => 0.0,
                TextAlignMode::Center => ((inner_w - pl.width()) * 0.5).max(0.0),
                TextAlignMode::End => (inner_w - pl.width()).max(0.0),
            }
        } else {
            0.0
        };
        let pad_top = match node.kind {
            UiNodeKind::Button { .. }
            | UiNodeKind::Input { .. }
            | UiNodeKind::NumberInput { .. }
            | UiNodeKind::Select { .. }
            | UiNodeKind::Combobox { .. }
            | UiNodeKind::Spinner { .. }
            | UiNodeKind::Badge { .. }
            | UiNodeKind::Checkbox { .. }
            | UiNodeKind::Switch { .. }
            | UiNodeKind::SlideToConfirm { .. } => ((rect.h - pl.height()) * 0.5).max(pad_top_raw),
            UiNodeKind::Accordion { .. } => 9.0,
            _ => pad_top_raw,
        };
        let scroll_x = tree
            .text_buffer(node.id)
            .map_or(0.0, |b| if b.scroll_x.is_finite() { b.scroll_x.max(0.0) } else { 0.0 });
        let scroll_y = match &node.kind {
            UiNodeKind::Textarea { buffer, .. } if buffer.scroll_y.is_finite() => {
                buffer.scroll_y.max(0.0)
            }
            _ => 0.0,
        };
        (
            rect.x + pad_left + align_dx - scroll_x,
            rect.y + pad_top - scroll_y,
        )
    }

    fn draw_text_selection_and_ime<S: VectorCanvasSink>(
        &self,
        ctx: &mut S,
        tree: &UiTree,
        node: &UiNode,
        rect: LayoutRect,
        pl: &parley::Layout<[u8; 4]>,
    ) {
        let Some(buf) = tree.text_buffer(node.id) else {
            return;
        };
        let (ox, oy) = self.text_origin_for_node(tree, node, rect, pl);
        // 1. Selection highlight rectangle(s) via Parley Cursor geometry
        if buf.has_selection() && !buf.value.is_empty() {
            let (sel_a, sel_b) = buf.selection_range();
            let va = buf.value_byte_to_visual_byte(sel_a);
            let vb = buf.value_byte_to_visual_byte(sel_b);
            let ca = parley::Cursor::from_byte_index(pl, va, parley::Affinity::Downstream);
            let cb = parley::Cursor::from_byte_index(pl, vb, parley::Affinity::Upstream);
            let ga = ca.geometry(pl, 1.5);
            let gb = cb.geometry(pl, 1.5);
            if ga.x0.is_finite() && gb.x0.is_finite() {
                if (ga.y0 - gb.y0).abs() <= 4.0 {
                    let x0 = (ox as f64) + ga.x0.min(gb.x0);
                    let x1 = (ox as f64) + ga.x0.max(gb.x0).max(ga.x0.min(gb.x0) + 4.0);
                    let y0 = (oy as f64) + ga.y0;
                    let y1 = (oy as f64) + ga.y1.max(ga.y0 + 16.0);
                    let sr = Rect::new(x0, y0, x1, y1);
                    if self.render_mode == RenderMode::Wireframe {
                        ctx.set_paint(rgba_color([255, 196, 64, 240]));
                        ctx.set_stroke(Stroke::new(1.0));
                        ctx.stroke_rect(&sr);
                    } else {
                        ctx.set_paint(rgba_color([82, 148, 255, 110]));
                        ctx.fill_rect(&sr);
                    }
                } else {
                    // Multiline selection band spanning from start line through end line
                    let top_y = ga.y0.min(gb.y0);
                    let bot_y = ga.y1.max(gb.y1);
                    let sr = Rect::new(
                        (ox as f64).max(rect.x as f64 + 6.0),
                        (oy as f64) + top_y,
                        (rect.x + rect.w - 8.0) as f64,
                        (oy as f64) + bot_y,
                    );
                    ctx.set_paint(rgba_color([82, 148, 255, 92]));
                    ctx.fill_rect(&sr);
                }
            }
        }
        // 2. Pure-vector analytical wavy Bezier underline under active OS IME preedit span
        let (_, preedit_span) = buf.visual_text_and_preedit_span();
        if let Some((ps, pe)) = preedit_span
            && pe > ps
        {
            let cs = parley::Cursor::from_byte_index(pl, ps, parley::Affinity::Downstream);
            let ce = parley::Cursor::from_byte_index(pl, pe, parley::Affinity::Upstream);
            let gs = cs.geometry(pl, 1.5);
            let ge = ce.geometry(pl, 1.5);
            if gs.x0.is_finite() && ge.x0.is_finite() {
                let x0 = (ox as f64) + gs.x0.min(ge.x0);
                let x1 = (ox as f64) + gs.x0.max(ge.x0).max(gs.x0.min(ge.x0) + 12.0);
                let uy = (oy as f64) + gs.y1 + 1.5;
                let wave = build_ime_wavy_underline(x0, x1, uy);
                ctx.set_paint(rgba_color([255, 200, 74, 255]));
                ctx.set_stroke(Stroke::new(1.6).with_caps(Cap::Round));
                ctx.stroke_path(&wave);
            }
        }
    }

    fn draw_node_text<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        tree: &UiTree,
        node: &UiNode,
        rect: LayoutRect,
        pl: &parley::Layout<[u8; 4]>,
        glyphs_drawn: &mut usize,
    ) {
        let (ox, oy) = self.text_origin_for_node(tree, node, rect, pl);
        self.draw_parley_layout(ctx, pl, ox, oy, glyphs_drawn);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_widget_details<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        cur_xf: Affine,
        tree: &UiTree,
        computed: &ComputedLayout,
        node: &UiNode,
        r: LayoutRect,
        text_layout: Option<&parley::Layout<[u8; 4]>>,
        glyphs_drawn: &mut usize,
    ) {
        let wf = self.render_mode == RenderMode::Wireframe;
        match &node.kind {
            UiNodeKind::Checkbox { checked, .. } => {
                let indet = tree.indeterminate_checkboxes.contains(&node.id);
                let bx = (r.x + r.w.min(8.0)) as f64;
                let by = (r.y + (r.h - 18.0) * 0.5) as f64;
                let box_rect = Rect::new(bx, by, bx + 18.0, by + 18.0);
                if !wf {
                    ctx.set_paint(rgba_color(if *checked || indet {
                        [58, 134, 255, 255]
                    } else {
                        [28, 36, 52, 255]
                    }));
                    fill_rounded(ctx, box_rect, 4.0);
                }
                ctx.set_paint(rgba_color(if wf {
                    [72, 224, 255, 240]
                } else {
                    [112, 136, 178, 255]
                }));
                ctx.set_stroke(Stroke::new(1.5));
                stroke_rounded(ctx, box_rect, 4.0);
                if indet {
                    let mut bar = BezPath::new();
                    bar.move_to((bx + 4.5, by + 9.0));
                    bar.line_to((bx + 13.5, by + 9.0));
                    ctx.set_paint(rgba_color([255, 255, 255, 255]));
                    ctx.set_stroke(Stroke::new(2.2).with_caps(Cap::Round));
                    ctx.stroke_path(&bar);
                } else if *checked {
                    let check = icon_to_bezpath(VectorIconName::Check, bx + 1.0, by + 1.0, 16.0);
                    ctx.set_paint(rgba_color([255, 255, 255, 255]));
                    ctx.set_stroke(Stroke::new(2.2).with_caps(Cap::Round).with_join(Join::Round));
                    ctx.stroke_path(&check);
                }
            }
            UiNodeKind::Switch { checked, .. } => {
                let sx = (r.x + 6.0) as f64;
                let sy = (r.y + (r.h - 20.0) * 0.5) as f64;
                let track = Rect::new(sx, sy, sx + 36.0, sy + 20.0);
                if wf {
                    ctx.set_paint(rgba_color([72, 224, 255, 230]));
                    ctx.set_stroke(Stroke::new(1.4));
                    stroke_rounded(ctx, track, 10.0);
                } else {
                    ctx.set_paint(rgba_color(if *checked {
                        [44, 184, 132, 255]
                    } else {
                        [54, 64, 86, 255]
                    }));
                    fill_rounded(ctx, track, 10.0);
                }
                let kx = if *checked { sx + 26.0 } else { sx + 10.0 };
                let knob = Circle::new((kx, sy + 10.0), 7.5).to_path(0.1);
                ctx.set_paint(rgba_color([255, 255, 255, 255]));
                if wf {
                    ctx.set_stroke(Stroke::new(1.5));
                    ctx.stroke_path(&knob);
                } else {
                    ctx.fill_path(&knob);
                }
            }
            UiNodeKind::Slider {
                value, min, max, ..
            } => {
                let t = if value.is_finite() && min.is_finite() && max.is_finite() && *max > *min {
                    ((*value - *min) / (*max - *min)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let tx0 = (r.x + 10.0) as f64;
                let tx1 = (r.x + r.w - 10.0).max(r.x + 20.0) as f64;
                let ty = (r.y + r.h - 9.0) as f64;
                let track = Rect::new(tx0, ty - 2.5, tx1, ty + 2.5);
                let fill_x = tx0 + (tx1 - tx0) * t;
                let active = Rect::new(tx0, ty - 2.5, fill_x, ty + 2.5);
                let thumb = Circle::new((fill_x, ty), 7.0).to_path(0.1);
                if wf {
                    ctx.set_paint(rgba_color([72, 224, 255, 220]));
                    ctx.set_stroke(Stroke::new(1.2));
                    stroke_rounded(ctx, track, 2.5);
                    ctx.set_paint(rgba_color([255, 196, 64, 255]));
                    ctx.stroke_path(&thumb);
                } else {
                    ctx.set_paint(rgba_color([48, 58, 78, 255]));
                    fill_rounded(ctx, track, 2.5);
                    ctx.set_paint(rgba_color([66, 146, 255, 255]));
                    fill_rounded(ctx, active, 2.5);
                    ctx.set_paint(rgba_color([245, 248, 255, 255]));
                    ctx.fill_path(&thumb);
                }
            }
            UiNodeKind::SlideToConfirm {
                progress,
                confirmed,
                ..
            } => {
                let p = if *confirmed {
                    1.0
                } else if progress.is_finite() {
                    progress.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let thumb_d = ((r.h - 8.0) as f64).clamp(36.0, (r.h as f64).max(36.0));
                let span = ((r.w as f64) - thumb_d - 8.0).max(1.0);
                let tx = (r.x as f64) + 4.0 + span * (p as f64);
                let ty = (r.y as f64) + ((r.h as f64) - thumb_d) * 0.5;
                let fill_col = if *confirmed {
                    [44, 184, 132, 255]
                } else {
                    [58, 134, 255, 255]
                };
                if p > 0.01 {
                    let fill_rect = Rect::new(
                        (r.x + 2.0) as f64,
                        (r.y + 2.0) as f64,
                        (tx + thumb_d * 0.5).min((r.x + r.w - 2.0) as f64),
                        (r.y + r.h - 2.0) as f64,
                    );
                    let frad = ((r.h - 4.0) * 0.5).max(4.0) as f64;
                    if wf {
                        ctx.set_paint(rgba_color([120, 255, 180, 220]));
                        ctx.set_stroke(Stroke::new(1.2));
                        stroke_rounded(ctx, fill_rect, frad);
                    } else {
                        ctx.set_paint(rgba_color([
                            fill_col[0],
                            fill_col[1],
                            fill_col[2],
                            140,
                        ]));
                        fill_rounded(ctx, fill_rect, frad);
                    }
                }
                let thumb_rect = Rect::new(tx, ty, tx + thumb_d, ty + thumb_d);
                let trad = thumb_d * 0.5;
                if wf {
                    ctx.set_paint(rgba_color([255, 196, 64, 255]));
                    ctx.set_stroke(Stroke::new(1.5));
                    stroke_rounded(ctx, thumb_rect, trad);
                } else {
                    ctx.set_paint(rgba_color([244, 248, 255, 255]));
                    fill_rounded(ctx, thumb_rect, trad);
                    ctx.set_paint(rgba_color(fill_col));
                    ctx.set_stroke(Stroke::new(1.6));
                    stroke_rounded(ctx, thumb_rect, trad);
                }
                let ico = if *confirmed {
                    VectorIconName::Check
                } else {
                    VectorIconName::ChevronRight
                };
                let ico_sz = (thumb_d * 0.5).clamp(14.0, 22.0);
                let ico_path = icon_to_bezpath(
                    ico,
                    tx + (thumb_d - ico_sz) * 0.5,
                    ty + (thumb_d - ico_sz) * 0.5,
                    ico_sz,
                );
                ctx.set_paint(rgba_color(if wf {
                    [255, 255, 255, 255]
                } else {
                    [22, 32, 52, 255]
                }));
                ctx.set_stroke(Stroke::new(2.0).with_caps(Cap::Round).with_join(Join::Round));
                ctx.stroke_path(&ico_path);
            }
            UiNodeKind::Progress { value, max } => {
                let t = if value.is_finite() && max.is_finite() && *max > 0.0 {
                    (*value / *max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let fill = Rect::new(
                    r.x as f64,
                    r.y as f64,
                    (r.x as f64) + (r.w as f64) * t,
                    (r.y + r.h) as f64,
                );
                let rad = (node.paint.corner_radius.max(0.0) as f64).min((r.h * 0.5) as f64);
                if wf {
                    ctx.set_paint(rgba_color([120, 255, 180, 230]));
                    ctx.set_stroke(Stroke::new(1.3));
                    stroke_rounded(ctx, fill, rad);
                } else {
                    ctx.set_paint(rgba_color([52, 199, 146, 255]));
                    fill_rounded(ctx, fill, rad);
                }
            }
            UiNodeKind::Spinner { phase_rad, .. } => {
                let cx = (r.x + 14.0) as f64;
                let cy = (r.y + r.h * 0.5) as f64;
                let rad = 8.5f64;
                let bg_circle = Circle::new((cx, cy), rad).to_path(0.1);
                ctx.set_paint(rgba_color([64, 78, 108, 160]));
                ctx.set_stroke(Stroke::new(2.0));
                ctx.stroke_path(&bg_circle);
                let start = if phase_rad.is_finite() {
                    *phase_rad as f64
                } else {
                    0.0
                };
                let arc = build_arc_path(cx, cy, rad, start, start + 4.1, 20);
                ctx.set_paint(rgba_color([92, 180, 255, 255]));
                ctx.set_stroke(Stroke::new(2.4).with_caps(Cap::Round));
                ctx.stroke_path(&arc);
            }
            UiNodeKind::NumberInput { .. } => {
                let btn_w = 30.0f64.min((r.w * 0.28) as f64);
                let x_l = r.x as f64;
                let x_r = (r.x + r.w) as f64 - btn_w;
                let y0 = r.y as f64;
                let y1 = (r.y + r.h) as f64;
                let mut sep = BezPath::new();
                sep.move_to((x_l + btn_w, y0 + 4.0));
                sep.line_to((x_l + btn_w, y1 - 4.0));
                sep.move_to((x_r, y0 + 4.0));
                sep.line_to((x_r, y1 - 4.0));
                ctx.set_paint(rgba_color([72, 86, 114, 210]));
                ctx.set_stroke(Stroke::new(1.0));
                ctx.stroke_path(&sep);
                let minus = icon_to_bezpath(
                    VectorIconName::Minus,
                    x_l + (btn_w - 14.0) * 0.5,
                    y0 + ((y1 - y0) - 14.0) * 0.5,
                    14.0,
                );
                let plus = icon_to_bezpath(
                    VectorIconName::Plus,
                    x_r + (btn_w - 14.0) * 0.5,
                    y0 + ((y1 - y0) - 14.0) * 0.5,
                    14.0,
                );
                ctx.set_paint(rgba_color(node.text_style.color));
                ctx.set_stroke(Stroke::new(1.8).with_caps(Cap::Round));
                ctx.stroke_path(&minus);
                ctx.stroke_path(&plus);
            }
            UiNodeKind::RadioGroup {
                options,
                selected,
                horizontal,
                ..
            } => {
                let n = options.len().max(1);
                for (i, opt) in options.iter().enumerate() {
                    let (cx, cy, lx, ly) = if *horizontal {
                        let seg = r.w / (n as f32);
                        let bx = r.x + (i as f32) * seg + 12.0;
                        let by = r.y + r.h * 0.5;
                        (bx as f64, by as f64, bx + 14.0, by - 8.5)
                    } else {
                        let seg = r.h / (n as f32);
                        let bx = r.x + 14.0;
                        let by = r.y + (i as f32 + 0.5) * seg;
                        (bx as f64, by as f64, bx + 14.0, by - 8.5)
                    };
                    let outer = Circle::new((cx, cy), 7.5).to_path(0.1);
                    ctx.set_paint(rgba_color(if *selected == i {
                        [76, 152, 255, 255]
                    } else {
                        [116, 134, 168, 255]
                    }));
                    ctx.set_stroke(Stroke::new(1.8));
                    ctx.stroke_path(&outer);
                    if *selected == i {
                        let dot = Circle::new((cx, cy), 3.8).to_path(0.1);
                        if wf {
                            ctx.stroke_path(&dot);
                        } else {
                            ctx.fill_path(&dot);
                        }
                    }
                    self.draw_inline_label(
                        ctx,
                        opt,
                        lx,
                        ly,
                        13.5,
                        500.0,
                        node.text_style.color,
                        None,
                        glyphs_drawn,
                    );
                }
            }
            UiNodeKind::Select { open, .. } | UiNodeKind::Combobox { open, .. } => {
                let icon = if *open {
                    VectorIconName::ChevronUp
                } else {
                    VectorIconName::ChevronDown
                };
                let p = icon_to_bezpath(
                    icon,
                    (r.x + r.w - 24.0) as f64,
                    (r.y + (r.h - 16.0) * 0.5) as f64,
                    16.0,
                );
                ctx.set_paint(rgba_color(node.text_style.color));
                ctx.set_stroke(Stroke::new(1.8).with_caps(Cap::Round).with_join(Join::Round));
                ctx.stroke_path(&p);
            }
            UiNodeKind::ColorPicker {
                label,
                l,
                c,
                h_deg,
                alpha,
            } => {
                let rgba = oklch_to_srgb_u8(OklchColor::new(*l, *c, h_deg.to_radians(), *alpha));
                let swatch = Rect::new(
                    (r.x + 10.0) as f64,
                    (r.y + 8.0) as f64,
                    (r.x + 36.0) as f64,
                    (r.y + 34.0) as f64,
                );
                if wf {
                    ctx.set_paint(rgba_color([255, 196, 64, 240]));
                    ctx.set_stroke(Stroke::new(1.5));
                    stroke_rounded(ctx, swatch, 6.0);
                } else {
                    ctx.set_paint(rgba_color(rgba));
                    fill_rounded(ctx, swatch, 6.0);
                    ctx.set_paint(rgba_color([160, 178, 212, 220]));
                    ctx.set_stroke(Stroke::new(1.0));
                    stroke_rounded(ctx, swatch, 6.0);
                }
                let readout = format!(
                    "{}  #{:02X}{:02X}{:02X}  L:{:.2} C:{:.2} H:{:.0}",
                    label, rgba[0], rgba[1], rgba[2], l, c, h_deg
                );
                self.draw_inline_label(
                    ctx,
                    &readout,
                    r.x + 44.0,
                    r.y + 12.0,
                    12.5,
                    600.0,
                    node.text_style.color,
                    Some((r.w - 54.0).max(40.0)),
                    glyphs_drawn,
                );
                // 3 analytical OKLCH vector bars: L, C, H
                let bx0 = (r.x + 12.0) as f64;
                let bx1 = (r.x + r.w - 12.0).max(r.x + 40.0) as f64;
                let span = (bx1 - bx0).max(1.0);
                let bars = [
                    (
                        r.y + 48.0,
                        ((*l - 0.15) / 0.80).clamp(0.0, 1.0),
                        [28, 32, 42, 255],
                        [242, 246, 255, 255],
                    ),
                    (
                        r.y + 72.0,
                        (*c / 0.32).clamp(0.0, 1.0),
                        oklch_to_srgb_u8(OklchColor::new(*l, 0.0, h_deg.to_radians(), 1.0)),
                        oklch_to_srgb_u8(OklchColor::new(*l, 0.30, h_deg.to_radians(), 1.0)),
                    ),
                    (
                        r.y + 96.0,
                        (*h_deg / 360.0).clamp(0.0, 1.0),
                        oklch_to_srgb_u8(OklchColor::new(0.72, 0.19, 0.0, 1.0)),
                        oklch_to_srgb_u8(OklchColor::new(0.72, 0.19, 4.2, 1.0)),
                    ),
                ];
                for (bi, (by, norm, s_col, e_col)) in bars.iter().enumerate() {
                    let br = Rect::new(bx0, (*by - 5.0) as f64, bx1, (*by + 5.0) as f64);
                    if wf {
                        ctx.set_paint(rgba_color([72, 224, 255, 210]));
                        ctx.set_stroke(Stroke::new(1.1));
                        stroke_rounded(ctx, br, 5.0);
                    } else if bi == 2 {
                        // Analytical 6-segment OKLCH hue strip
                        let segs = 12usize;
                        let sw = span / (segs as f64);
                        for s in 0..segs {
                            let h0 = ((s as f64 + 0.5) / (segs as f64)) * core::f64::consts::TAU;
                            let col = oklch_to_srgb_u8(OklchColor::new(0.72, 0.20, h0, 1.0));
                            ctx.set_paint(rgba_color(col));
                            ctx.fill_rect(&Rect::new(
                                bx0 + (s as f64) * sw,
                                (*by - 5.0) as f64,
                                bx0 + ((s + 1) as f64) * sw + 0.5,
                                (*by + 5.0) as f64,
                            ));
                        }
                    } else {
                        let grad = Gradient {
                            kind: LinearGradientPosition {
                                start: Point::new(bx0, *by as f64),
                                end: Point::new(bx1, *by as f64),
                            }
                            .into(),
                            stops: ColorStops::from(
                                &[
                                    ColorStop::from((0.0f32, rgba_color(*s_col))),
                                    ColorStop::from((1.0f32, rgba_color(*e_col))),
                                ][..],
                            ),
                            extend: Extend::Pad,
                            ..Default::default()
                        };
                        ctx.set_paint(grad);
                        fill_rounded(ctx, br, 5.0);
                    }
                    let hx = bx0 + span * norm;
                    let knob = Circle::new((hx, *by as f64), 6.5).to_path(0.1);
                    ctx.set_paint(rgba_color([255, 255, 255, 255]));
                    if wf {
                        ctx.set_stroke(Stroke::new(1.5));
                        ctx.stroke_path(&knob);
                    } else {
                        ctx.fill_path(&knob);
                        ctx.set_paint(rgba_color([20, 26, 40, 255]));
                        ctx.set_stroke(Stroke::new(1.4));
                        ctx.stroke_path(&knob);
                    }
                }
            }
            UiNodeKind::Tabs { tabs, active } => {
                if !tabs.is_empty() {
                    let seg_w = r.w / (tabs.len() as f32);
                    for (i, tab) in tabs.iter().enumerate() {
                        let tx = r.x + (i as f32) * seg_w;
                        let is_act = i == *active;
                        if is_act {
                            if !wf {
                                ctx.set_paint(rgba_color([42, 62, 102, 120]));
                                ctx.fill_rect(&Rect::new(
                                    tx as f64,
                                    r.y as f64,
                                    (tx + seg_w) as f64,
                                    (r.y + r.h) as f64,
                                ));
                            }
                            let bar = Rect::new(
                                (tx + 6.0) as f64,
                                (r.y + r.h - 3.0) as f64,
                                (tx + seg_w - 6.0).max(tx + 10.0) as f64,
                                (r.y + r.h) as f64,
                            );
                            ctx.set_paint(rgba_color([86, 162, 255, 255]));
                            if wf {
                                ctx.set_stroke(Stroke::new(1.5));
                                ctx.stroke_rect(&bar);
                            } else {
                                ctx.fill_rect(&bar);
                            }
                        }
                        self.draw_inline_label(
                            ctx,
                            tab,
                            tx + 12.0,
                            r.y + 10.0,
                            13.5,
                            if is_act { 700.0 } else { 500.0 },
                            if is_act {
                                [248, 251, 255, 255]
                            } else {
                                [172, 184, 210, 255]
                            },
                            Some((seg_w - 20.0).max(24.0)),
                            glyphs_drawn,
                        );
                    }
                }
            }
            UiNodeKind::Table {
                columns,
                rows,
                sort_col,
                sort_asc,
                selected_row,
                scroll_y,
                row_height,
                selected_rows,
                focused_cell,
                editing_cell,
                edit_buffer,
                col_width_overrides,
                filter_query,
                ..
            } => {
                let header_h = 32.0f32;
                let rh = if row_height.is_finite() && *row_height >= 18.0 {
                    *row_height
                } else {
                    28.0
                };
                // Sticky header
                let hr = Rect::new(
                    r.x as f64,
                    r.y as f64,
                    (r.x + r.w) as f64,
                    (r.y + header_h) as f64,
                );
                if wf {
                    ctx.set_paint(rgba_color([72, 224, 255, 220]));
                    ctx.set_stroke(Stroke::new(1.1));
                    ctx.stroke_rect(&hr);
                } else {
                    ctx.set_paint(rgba_color([26, 34, 52, 255]));
                    ctx.fill_rect(&hr);
                }
                let widths = effective_table_col_widths(columns, col_width_overrides, r.w);
                let mut col_x = Vec::with_capacity(columns.len());
                let mut cx = r.x;
                for (ci, col) in columns.iter().enumerate() {
                    let cw = widths.get(ci).copied().unwrap_or(100.0);
                    col_x.push((cx, cw));
                    self.draw_inline_label(
                        ctx,
                        &col.title,
                        cx + 10.0,
                        r.y + 8.0,
                        12.5,
                        700.0,
                        [224, 234, 250, 255],
                        Some((cw - 28.0).max(20.0)),
                        glyphs_drawn,
                    );
                    if *sort_col == Some(ci) {
                        let ico = if *sort_asc {
                            VectorIconName::ChevronUp
                        } else {
                            VectorIconName::ChevronDown
                        };
                        let p = icon_to_bezpath(ico, (cx + cw - 20.0) as f64, (r.y + 9.0) as f64, 14.0);
                        ctx.set_paint(rgba_color([98, 178, 255, 255]));
                        ctx.set_stroke(Stroke::new(1.8).with_caps(Cap::Round));
                        ctx.stroke_path(&p);
                    }
                    // Column divider grip line
                    let div_x = (cx + cw) as f64;
                    let mut dpath = BezPath::new();
                    dpath.move_to((div_x, (r.y + 6.0) as f64));
                    dpath.line_to((div_x, (r.y + header_h - 6.0) as f64));
                    ctx.set_paint(rgba_color([72, 88, 120, 180]));
                    ctx.set_stroke(Stroke::new(1.0));
                    ctx.stroke_path(&dpath);
                    cx += cw;
                }
                // Virtualized visible rows O(visible_rows) honoring filter_query!
                let visible_indices = table_visible_row_indices(rows, filter_query);
                let body_h = (r.h - header_h).max(0.0);
                let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                let first_vis = ((sy / rh).floor() as usize).min(visible_indices.len());
                let visible_count = ((body_h / rh).ceil() as usize) + 2;
                let last_vis = (first_vis + visible_count).min(visible_indices.len());
                for (vis_idx, &orig_row) in visible_indices
                    .iter()
                    .enumerate()
                    .take(last_vis)
                    .skip(first_vis)
                {
                    let Some(row) = rows.get(orig_row) else {
                        continue;
                    };
                    let ry = r.y + header_h + (vis_idx as f32) * rh - sy;
                    if ry + rh < r.y + header_h || ry > r.y + r.h {
                        continue;
                    }
                    let row_rect = Rect::new(
                        r.x as f64,
                        ry as f64,
                        (r.x + r.w - 8.0) as f64,
                        (ry + rh) as f64,
                    );
                    let is_selected =
                        *selected_row == Some(orig_row) || selected_rows.contains(&orig_row);
                    if !wf {
                        if is_selected {
                            ctx.set_paint(rgba_color([46, 86, 158, 170]));
                            ctx.fill_rect(&row_rect);
                        } else if vis_idx % 2 == 1 {
                            ctx.set_paint(rgba_color([255, 255, 255, 10]));
                            ctx.fill_rect(&row_rect);
                        }
                    } else {
                        ctx.set_paint(rgba_color([92, 160, 210, 120]));
                        ctx.set_stroke(Stroke::new(0.8));
                        ctx.stroke_rect(&row_rect);
                    }
                    for (ci, &(ccx, ccw)) in col_x.iter().enumerate() {
                        let cell_rect = Rect::new(
                            (ccx + 2.0) as f64,
                            (ry + 2.0) as f64,
                            (ccx + ccw - 2.0).max(ccx + 6.0) as f64,
                            (ry + rh - 2.0).max(ry + 6.0) as f64,
                        );
                        let is_editing = *editing_cell == Some((orig_row, ci));
                        let is_focused = *focused_cell == Some((orig_row, ci));
                        if is_editing {
                            if !wf {
                                ctx.set_paint(rgba_color([16, 22, 36, 255]));
                                fill_rounded(ctx, cell_rect, 4.0);
                            }
                            ctx.set_paint(rgba_color([96, 174, 255, 255]));
                            ctx.set_stroke(Stroke::new(1.5));
                            stroke_rounded(ctx, cell_rect, 4.0);
                            let edit_txt = edit_buffer
                                .as_ref()
                                .map(|b| b.value.as_str())
                                .unwrap_or("");
                            self.draw_inline_label(
                                ctx,
                                edit_txt,
                                ccx + 8.0,
                                ry + (rh - 16.0) * 0.5,
                                13.0,
                                500.0,
                                [248, 251, 255, 255],
                                Some((ccw - 14.0).max(20.0)),
                                glyphs_drawn,
                            );
                        } else {
                            if is_focused {
                                ctx.set_paint(rgba_color([108, 168, 255, 220]));
                                ctx.set_stroke(Stroke::new(1.2));
                                stroke_rounded(ctx, cell_rect, 3.0);
                            }
                            if let Some(cell) = row.get(ci) {
                                self.draw_inline_label(
                                    ctx,
                                    cell,
                                    ccx + 10.0,
                                    ry + (rh - 16.0) * 0.5,
                                    13.0,
                                    400.0,
                                    node.text_style.color,
                                    Some((ccw - 16.0).max(20.0)),
                                    glyphs_drawn,
                                );
                            }
                        }
                    }
                }
                let max_y = computed.scroll_max_y.get(&node.id).copied().unwrap_or(0.0);
                self.draw_vector_scrollbars(ctx, r, sy, max_y, 0.0, 0.0);
            }
            UiNodeKind::TreeView {
                items,
                selected,
                scroll_y,
            } => {
                let rh = 26.0f32;
                let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                let first = ((sy / rh).floor() as usize).min(items.len());
                let count = ((r.h / rh).ceil() as usize) + 2;
                let last = (first + count).min(items.len());
                for (idx, item) in items.iter().enumerate().take(last).skip(first) {
                    let iy = r.y + 4.0 + (idx as f32) * rh - sy;
                    if iy + rh < r.y || iy > r.y + r.h {
                        continue;
                    }
                    let is_sel = selected.as_deref() == Some(item.id.as_str());
                    if is_sel && !wf {
                        ctx.set_paint(rgba_color([46, 86, 158, 175]));
                        ctx.fill_rect(&Rect::new(
                            (r.x + 2.0) as f64,
                            iy as f64,
                            (r.x + r.w - 10.0) as f64,
                            (iy + rh) as f64,
                        ));
                    }
                    let indent = r.x + 10.0 + (item.depth as f32) * 16.0;
                    if item.has_children {
                        let chev = if item.expanded {
                            VectorIconName::ChevronDown
                        } else {
                            VectorIconName::ChevronRight
                        };
                        let cp = icon_to_bezpath(chev, indent as f64, (iy + 6.0) as f64, 14.0);
                        ctx.set_paint(rgba_color([160, 180, 214, 255]));
                        ctx.set_stroke(Stroke::new(1.6).with_caps(Cap::Round));
                        ctx.stroke_path(&cp);
                    }
                    let icon = item.icon.unwrap_or(if item.has_children {
                        if item.expanded {
                            VectorIconName::FolderOpen
                        } else {
                            VectorIconName::Folder
                        }
                    } else {
                        VectorIconName::File
                    });
                    let ip = icon_to_bezpath(icon, (indent + 16.0) as f64, (iy + 5.0) as f64, 15.0);
                    ctx.set_paint(rgba_color(if item.has_children {
                        [112, 180, 255, 255]
                    } else {
                        [180, 194, 220, 255]
                    }));
                    ctx.set_stroke(Stroke::new(1.5).with_caps(Cap::Round).with_join(Join::Round));
                    ctx.stroke_path(&ip);
                    self.draw_inline_label(
                        ctx,
                        &item.label,
                        indent + 36.0,
                        iy + 5.0,
                        13.0,
                        if is_sel { 600.0 } else { 400.0 },
                        node.text_style.color,
                        Some((r.x + r.w - indent - 46.0).max(24.0)),
                        glyphs_drawn,
                    );
                }
                let max_y = computed.scroll_max_y.get(&node.id).copied().unwrap_or(0.0);
                self.draw_vector_scrollbars(ctx, r, sy, max_y, 0.0, 0.0);
            }
            UiNodeKind::Accordion { expanded, .. } => {
                let ico = if *expanded {
                    VectorIconName::ChevronDown
                } else {
                    VectorIconName::ChevronRight
                };
                let p = icon_to_bezpath(ico, (r.x + 10.0) as f64, (r.y + 10.0) as f64, 16.0);
                ctx.set_paint(rgba_color(node.text_style.color));
                ctx.set_stroke(Stroke::new(1.8).with_caps(Cap::Round).with_join(Join::Round));
                ctx.stroke_path(&p);
                if *expanded {
                    let mut div = BezPath::new();
                    div.move_to(((r.x + 10.0) as f64, (r.y + 34.0) as f64));
                    div.line_to(((r.x + r.w - 10.0) as f64, (r.y + 34.0) as f64));
                    ctx.set_paint(rgba_color([66, 80, 108, 180]));
                    ctx.set_stroke(Stroke::new(1.0));
                    ctx.stroke_path(&div);
                }
            }
            UiNodeKind::SplitPane {
                horizontal, ratio, ..
            } => {
                let frac = if ratio.is_finite() {
                    ratio.clamp(0.1, 0.9)
                } else {
                    0.5
                };
                if *horizontal {
                    let sx = (r.x + r.w * frac) as f64;
                    let mut line = BezPath::new();
                    line.move_to((sx, (r.y + 6.0) as f64));
                    line.line_to((sx, (r.y + r.h - 6.0) as f64));
                    ctx.set_paint(rgba_color([86, 114, 168, 220]));
                    ctx.set_stroke(Stroke::new(2.0));
                    ctx.stroke_path(&line);
                    for d in [-8.0, 0.0, 8.0] {
                        let dot = Circle::new((sx, (r.y + r.h * 0.5) as f64 + d), 1.8).to_path(0.1);
                        ctx.fill_path(&dot);
                    }
                } else {
                    let sy = (r.y + r.h * frac) as f64;
                    let mut line = BezPath::new();
                    line.move_to(((r.x + 6.0) as f64, sy));
                    line.line_to(((r.x + r.w - 6.0) as f64, sy));
                    ctx.set_paint(rgba_color([86, 114, 168, 220]));
                    ctx.set_stroke(Stroke::new(2.0));
                    ctx.stroke_path(&line);
                }
            }
            UiNodeKind::MenuBar { menus, open_menu } => {
                if !menus.is_empty() {
                    let seg = r.w / (menus.len() as f32);
                    for (i, m) in menus.iter().enumerate() {
                        let mx = r.x + (i as f32) * seg;
                        if *open_menu == Some(i) && !wf {
                            ctx.set_paint(rgba_color([46, 86, 162, 180]));
                            ctx.fill_rect(&Rect::new(
                                mx as f64,
                                r.y as f64,
                                (mx + seg) as f64,
                                (r.y + r.h) as f64,
                            ));
                        }
                        self.draw_inline_label(
                            ctx,
                            &m.title,
                            mx + 12.0,
                            r.y + 7.0,
                            13.0,
                            600.0,
                            node.text_style.color,
                            Some((seg - 16.0).max(24.0)),
                            glyphs_drawn,
                        );
                    }
                }
            }
            UiNodeKind::VectorIcon {
                icon,
                size,
                stroke_width,
                color,
                anim,
            } => {
                let s = (if size.is_finite() { *size } else { 20.0 })
                    .min(r.w.min(r.h))
                    .max(8.0) as f64;
                let ox = (r.x as f64) + ((r.w as f64) - s) * 0.5;
                let oy = (r.y as f64) + ((r.h as f64) - s) * 0.5;
                let col = if wf { [120, 255, 180, 255] } else { *color };
                ctx.set_paint(rgba_color(col));
                ctx.set_stroke(
                    Stroke::new((if stroke_width.is_finite() { *stroke_width } else { 1.8 }).clamp(0.5, 6.0) as f64)
                        .with_caps(Cap::Round)
                        .with_join(Join::Round),
                );
                if anim.kind == IconAnimKind::None {
                    let cached = self.cached_icon_path(*icon, s);
                    ctx.set_transform(cur_xf * Affine::translate((ox, oy)));
                    ctx.stroke_path(&cached);
                    ctx.set_transform(cur_xf);
                } else {
                    let path =
                        animated_icon_to_bezpath(*icon, *anim, ox, oy, s, self.motion_profile);
                    ctx.stroke_path(&path);
                }
            }
            UiNodeKind::VectorChart {
                kind,
                title,
                series,
                accent,
                ..
            } => {
                if !title.is_empty() {
                    self.draw_inline_label(
                        ctx,
                        title,
                        r.x + 10.0,
                        r.y + 7.0,
                        12.0,
                        600.0,
                        node.text_style.color,
                        Some((r.w - 20.0).max(24.0)),
                        glyphs_drawn,
                    );
                }
                let px0 = (r.x + 10.0) as f64;
                let py0 = (r.y + 26.0) as f64;
                let pw = (r.w - 20.0).max(16.0) as f64;
                let ph = (r.h - 36.0).max(16.0) as f64;
                let col = if wf { [120, 255, 180, 255] } else { *accent };
                let vals: Vec<f64> = series.iter().copied().filter(|v| v.is_finite()).collect();
                if vals.is_empty() {
                    return;
                }
                let min_v = vals.iter().copied().fold(f64::INFINITY, f64::min);
                let max_v = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let range = (max_v - min_v).abs().max(1e-6);
                match kind {
                    VectorChartKind::Sparkline | VectorChartKind::Line => {
                        if *kind == VectorChartKind::Line {
                            let mut grid = BezPath::new();
                            for g in 0..=2 {
                                let gy = py0 + (g as f64 / 2.0) * ph;
                                grid.move_to((px0, gy));
                                grid.line_to((px0 + pw, gy));
                            }
                            ctx.set_paint(rgba_color([72, 86, 114, 120]));
                            ctx.set_stroke(Stroke::new(0.8));
                            ctx.stroke_path(&grid);
                        }
                        let mut line = BezPath::new();
                        let denom = (vals.len().saturating_sub(1)).max(1) as f64;
                        for (i, &v) in vals.iter().enumerate() {
                            let x = px0 + (i as f64 / denom) * pw;
                            let y = py0 + ph - ((v - min_v) / range) * ph;
                            if i == 0 {
                                line.move_to((x, y));
                            } else {
                                line.line_to((x, y));
                            }
                        }
                        ctx.set_paint(rgba_color(col));
                        ctx.set_stroke(Stroke::new(2.0).with_caps(Cap::Round).with_join(Join::Round));
                        ctx.stroke_path(&line);
                    }
                    VectorChartKind::Bar => {
                        let gap = 4.0;
                        let bw = ((pw - gap * (vals.len().saturating_sub(1) as f64))
                            / (vals.len() as f64))
                            .max(3.0);
                        for (i, &v) in vals.iter().enumerate() {
                            let norm = ((v - min_v.min(0.0)) / (max_v - min_v.min(0.0)).max(1e-6))
                                .clamp(0.05, 1.0);
                            let bh = norm * ph;
                            let bx = px0 + (i as f64) * (bw + gap);
                            let br = Rect::new(bx, py0 + ph - bh, bx + bw, py0 + ph);
                            ctx.set_paint(rgba_color(col));
                            if wf {
                                ctx.set_stroke(Stroke::new(1.2));
                                stroke_rounded(ctx, br, 2.5);
                            } else {
                                fill_rounded(ctx, br, 2.5);
                            }
                        }
                    }
                    VectorChartKind::Gauge => {
                        let norm = (vals[0] / 100.0).clamp(0.0, 1.0);
                        let cx = px0 + pw * 0.5;
                        let cy = py0 + ph * 0.62;
                        let rad = (pw.min(ph) * 0.44).max(12.0);
                        let bg_arc = build_arc_path(cx, cy, rad, 2.5, 6.9, 28);
                        ctx.set_paint(rgba_color([56, 70, 96, 200]));
                        ctx.set_stroke(Stroke::new(6.0).with_caps(Cap::Round));
                        ctx.stroke_path(&bg_arc);
                        let fg_arc = build_arc_path(cx, cy, rad, 2.5, 2.5 + 4.4 * norm, 28);
                        ctx.set_paint(rgba_color(col));
                        ctx.set_stroke(Stroke::new(6.0).with_caps(Cap::Round));
                        ctx.stroke_path(&fg_arc);
                        self.draw_inline_label(
                            ctx,
                            &format!("{:.0}%", vals[0].clamp(0.0, 100.0)),
                            (cx - 18.0) as f32,
                            (cy - 8.0) as f32,
                            13.0,
                            700.0,
                            node.text_style.color,
                            None,
                            glyphs_drawn,
                        );
                    }
                }
            }
            UiNodeKind::VectorCanvas { commands } => {
                let ox = r.x as f64;
                let oy = r.y as f64;
                for cmd in commands {
                    match cmd {
                        VectorDrawCmd::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            color,
                            width,
                        } => {
                            let mut p = BezPath::new();
                            p.move_to((ox + *x0 as f64, oy + *y0 as f64));
                            p.line_to((ox + *x1 as f64, oy + *y1 as f64));
                            ctx.set_paint(rgba_color(if wf { [120, 255, 180, 255] } else { *color }));
                            ctx.set_stroke(Stroke::new((*width).max(0.5) as f64));
                            ctx.stroke_path(&p);
                        }
                        VectorDrawCmd::Rect {
                            x,
                            y,
                            w,
                            h,
                            radius,
                            fill,
                            stroke,
                            stroke_width,
                        } => {
                            let rr = Rect::new(
                                ox + *x as f64,
                                oy + *y as f64,
                                ox + (*x + *w) as f64,
                                oy + (*y + *h) as f64,
                            );
                            if !wf && let Some(fc) = fill {
                                ctx.set_paint(rgba_color(*fc));
                                fill_rounded(ctx, rr, (*radius).max(0.0) as f64);
                            }
                            if let Some(sc) = stroke {
                                ctx.set_paint(rgba_color(if wf { [72, 224, 255, 255] } else { *sc }));
                                ctx.set_stroke(Stroke::new((*stroke_width).max(0.5) as f64));
                                stroke_rounded(ctx, rr, (*radius).max(0.0) as f64);
                            } else if wf {
                                ctx.set_paint(rgba_color([72, 224, 255, 220]));
                                ctx.set_stroke(Stroke::new(1.0));
                                stroke_rounded(ctx, rr, (*radius).max(0.0) as f64);
                            }
                        }
                        VectorDrawCmd::Circle {
                            cx,
                            cy,
                            r: rad,
                            fill,
                            stroke,
                            stroke_width,
                        } => {
                            let cp = Circle::new((ox + *cx as f64, oy + *cy as f64), (*rad).max(0.5) as f64)
                                .to_path(0.1);
                            if !wf && let Some(fc) = fill {
                                ctx.set_paint(rgba_color(*fc));
                                ctx.fill_path(&cp);
                            }
                            if let Some(sc) = stroke {
                                ctx.set_paint(rgba_color(if wf { [255, 196, 64, 255] } else { *sc }));
                                ctx.set_stroke(Stroke::new((*stroke_width).max(0.5) as f64));
                                ctx.stroke_path(&cp);
                            } else if wf {
                                ctx.set_paint(rgba_color([255, 196, 64, 220]));
                                ctx.set_stroke(Stroke::new(1.0));
                                ctx.stroke_path(&cp);
                            }
                        }
                        VectorDrawCmd::Polyline {
                            points,
                            color,
                            width,
                            closed,
                        } => {
                            if points.len() >= 2 {
                                let mut p = BezPath::new();
                                p.move_to((ox + points[0][0] as f64, oy + points[0][1] as f64));
                                for pt in &points[1..] {
                                    p.line_to((ox + pt[0] as f64, oy + pt[1] as f64));
                                }
                                if *closed {
                                    p.close_path();
                                }
                                ctx.set_paint(rgba_color(if wf { [120, 255, 180, 255] } else { *color }));
                                ctx.set_stroke(Stroke::new((*width).max(0.5) as f64));
                                ctx.stroke_path(&p);
                            }
                        }
                        VectorDrawCmd::CubicBezier {
                            p0,
                            p1,
                            p2,
                            p3,
                            color,
                            width,
                        } => {
                            let mut p = BezPath::new();
                            p.move_to((ox + p0[0] as f64, oy + p0[1] as f64));
                            p.curve_to(
                                (ox + p1[0] as f64, oy + p1[1] as f64),
                                (ox + p2[0] as f64, oy + p2[1] as f64),
                                (ox + p3[0] as f64, oy + p3[1] as f64),
                            );
                            ctx.set_paint(rgba_color(if wf { [255, 140, 240, 255] } else { *color }));
                            ctx.set_stroke(Stroke::new((*width).max(0.5) as f64));
                            ctx.stroke_path(&p);
                        }
                        VectorDrawCmd::Polygon {
                            points,
                            fill,
                            stroke,
                            stroke_width,
                        } => {
                            if points.len() >= 3
                                && points.iter().all(|pt| pt[0].is_finite() && pt[1].is_finite())
                            {
                                let mut p = BezPath::new();
                                p.move_to((ox + points[0][0] as f64, oy + points[0][1] as f64));
                                for pt in &points[1..] {
                                    p.line_to((ox + pt[0] as f64, oy + pt[1] as f64));
                                }
                                p.close_path();
                                if !wf && let Some(fc) = fill {
                                    ctx.set_paint(rgba_color(*fc));
                                    ctx.fill_path(&p);
                                }
                                if let Some(sc) = stroke {
                                    ctx.set_paint(rgba_color(if wf {
                                        [92, 232, 255, 255]
                                    } else {
                                        *sc
                                    }));
                                    ctx.set_stroke(Stroke::new((*stroke_width).max(0.5) as f64));
                                    ctx.stroke_path(&p);
                                } else if wf {
                                    ctx.set_paint(rgba_color([92, 232, 255, 200]));
                                    ctx.set_stroke(Stroke::new(1.0));
                                    ctx.stroke_path(&p);
                                }
                            }
                        }
                        VectorDrawCmd::Text {
                            x,
                            y,
                            text,
                            font_size,
                            color,
                            align_center,
                        } => {
                            if x.is_finite() && y.is_finite() && !text.is_empty() {
                                let col = if wf { [180, 245, 255, 255] } else { *color };
                                self.draw_inline_label_aligned(
                                    ctx,
                                    text,
                                    r.x + *x,
                                    r.y + *y,
                                    font_size.clamp(8.0, 48.0),
                                    600.0,
                                    col,
                                    None,
                                    *align_center,
                                    glyphs_drawn,
                                );
                            }
                        }
                    }
                }
            }
            UiNodeKind::SplatViewport {
                source,
                mode,
                camera,
                wireframe: vp_wf,
                wireframe_budget,
                ..
            } => {
                self.draw_splat_viewport_cpu(
                    ctx,
                    r,
                    source,
                    *mode,
                    *camera,
                    wf || *vp_wf,
                    *wireframe_budget,
                    glyphs_drawn,
                );
            }
            UiNodeKind::FileBrowser {
                current_dir,
                entries,
                selected,
                scroll_y,
                ..
            } => {
                let header_h = 34.0f32;
                let hr = Rect::new(
                    r.x as f64,
                    r.y as f64,
                    (r.x + r.w) as f64,
                    (r.y + header_h) as f64,
                );
                if wf {
                    ctx.set_paint(rgba_color([72, 224, 255, 220]));
                    ctx.set_stroke(Stroke::new(1.0));
                    ctx.stroke_rect(&hr);
                } else {
                    ctx.set_paint(rgba_color([26, 34, 52, 255]));
                    ctx.fill_rect(&hr);
                }
                let fico = icon_to_bezpath(
                    VectorIconName::FolderOpen,
                    (r.x + 10.0) as f64,
                    (r.y + 9.0) as f64,
                    16.0,
                );
                ctx.set_paint(rgba_color([108, 178, 255, 255]));
                ctx.set_stroke(Stroke::new(1.6).with_caps(Cap::Round));
                ctx.stroke_path(&fico);
                self.draw_inline_label(
                    ctx,
                    current_dir,
                    r.x + 32.0,
                    r.y + 9.0,
                    12.5,
                    600.0,
                    [224, 234, 250, 255],
                    Some((r.w - 44.0).max(40.0)),
                    glyphs_drawn,
                );
                let rh = 28.0f32;
                let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                let body_h = (r.h - header_h).max(0.0);
                let first = ((sy / rh).floor() as usize).min(entries.len());
                let count = ((body_h / rh).ceil() as usize) + 2;
                let last = (first + count).min(entries.len());
                for (idx, ent) in entries.iter().enumerate().take(last).skip(first) {
                    let ey = r.y + header_h + (idx as f32) * rh - sy;
                    if ey + rh < r.y + header_h || ey > r.y + r.h {
                        continue;
                    }
                    if *selected == Some(idx) && !wf {
                        ctx.set_paint(rgba_color([46, 86, 158, 175]));
                        ctx.fill_rect(&Rect::new(
                            (r.x + 2.0) as f64,
                            ey as f64,
                            (r.x + r.w - 10.0) as f64,
                            (ey + rh) as f64,
                        ));
                    }
                    let icon = if ent.is_dir {
                        VectorIconName::Folder
                    } else {
                        VectorIconName::File
                    };
                    let ip = icon_to_bezpath(icon, (r.x + 12.0) as f64, (ey + 6.0) as f64, 15.0);
                    ctx.set_paint(rgba_color(if ent.is_dir {
                        [112, 184, 255, 255]
                    } else {
                        [184, 198, 224, 255]
                    }));
                    ctx.set_stroke(Stroke::new(1.5).with_caps(Cap::Round));
                    ctx.stroke_path(&ip);
                    self.draw_inline_label(
                        ctx,
                        &ent.name,
                        r.x + 34.0,
                        ey + 6.0,
                        13.0,
                        if ent.is_dir { 600.0 } else { 400.0 },
                        node.text_style.color,
                        Some((r.w - 110.0).max(40.0)),
                        glyphs_drawn,
                    );
                    if !ent.is_dir {
                        let sz_str = format_size_bytes(ent.size_bytes);
                        self.draw_inline_label(
                            ctx,
                            &sz_str,
                            (r.x + r.w - 72.0).max(r.x + 40.0),
                            ey + 6.0,
                            11.5,
                            400.0,
                            [150, 166, 196, 255],
                            Some(60.0),
                            glyphs_drawn,
                        );
                    }
                }
                let max_y = computed.scroll_max_y.get(&node.id).copied().unwrap_or(0.0);
                self.draw_vector_scrollbars(ctx, r, sy, max_y, 0.0, 0.0);
            }
            UiNodeKind::Input {
                value,
                caret,
                focused: true,
                ..
            } => {
                let is_empty_no_preedit = value.is_empty()
                    && tree
                        .text_buffer(node.id)
                        .is_none_or(|b| b.preedit.is_none());
                let (ox, oy) = if is_empty_no_preedit {
                    let pad_l = if node.layout.padding[3].is_finite() {
                        node.layout.padding[3].max(0.0)
                    } else {
                        0.0
                    };
                    let pad_r = if node.layout.padding[1].is_finite() {
                        node.layout.padding[1].max(0.0)
                    } else {
                        0.0
                    };
                    let inner_w = (r.w - pad_l - pad_r).max(0.0);
                    let align_dx = match node.text_style.align {
                        TextAlignMode::Start => 0.0,
                        TextAlignMode::Center => inner_w * 0.5,
                        TextAlignMode::End => inner_w,
                    };
                    (r.x + pad_l + align_dx, r.y + 8.0)
                } else if let Some(pl) = text_layout {
                    self.text_origin_for_node(tree, node, r, pl)
                } else {
                    (r.x + node.layout.padding[3].max(0.0), r.y + 8.0)
                };
                let caret_dx = if is_empty_no_preedit {
                    0.0
                } else if let Some(layout) = text_layout {
                    let char_len = value.chars().count();
                    let clamped = (*caret).min(char_len);
                    let val_byte = value
                        .char_indices()
                        .nth(clamped)
                        .map_or(value.len(), |(i, _)| i);
                    let byte_target = if let Some(buf) = tree.text_buffer(node.id)
                        && buf.value == *value
                    {
                        buf.value_byte_to_visual_byte(val_byte)
                    } else {
                        val_byte
                    };
                    caret_advance_at_byte(layout, byte_target, layout.full_width(), clamped, char_len)
                } else {
                    0.0
                };
                let cx = (ox + caret_dx + 1.0).clamp(r.x, (r.x + r.w - 2.0).max(r.x)) as f64;
                let y0 = (r.y + 7.0).max(oy - 1.0) as f64;
                let y1 = ((r.y + r.h - 7.0).max(r.y + 8.0)) as f64;
                let caret_rect = Rect::new(cx, y0, cx + 1.8, y1);
                ctx.set_paint(rgba_color([112, 182, 255, 255]));
                ctx.fill_rect(&caret_rect);
            }
            UiNodeKind::Textarea {
                buffer,
                focused: true,
                ..
            } => {
                let (cx, y0, y1) = if let Some(pl) = text_layout {
                    let (ox, oy) = self.text_origin_for_node(tree, node, r, pl);
                    let vb = buffer.value_byte_to_visual_byte(buffer.focus);
                    let cursor = parley::Cursor::from_byte_index(pl, vb, parley::Affinity::Downstream);
                    let geom = cursor.geometry(pl, 1.8);
                    let cx = ((ox as f64) + if geom.x0.is_finite() { geom.x0 } else { 0.0 })
                        .clamp(r.x as f64, (r.x + r.w - 2.0) as f64);
                    let y0 = ((oy as f64) + if geom.y0.is_finite() { geom.y0 } else { 0.0 })
                        .clamp(r.y as f64, (r.y + r.h - 2.0) as f64);
                    let y1 = ((oy as f64) + if geom.y1.is_finite() { geom.y1 } else { 18.0 })
                        .clamp(y0 + 12.0, (r.y + r.h - 2.0) as f64);
                    (cx, y0, y1)
                } else {
                    let pad_l = if node.layout.padding[3].is_finite() {
                        node.layout.padding[3].max(0.0)
                    } else {
                        0.0
                    };
                    let pad_r = if node.layout.padding[1].is_finite() {
                        node.layout.padding[1].max(0.0)
                    } else {
                        0.0
                    };
                    let pad_t = if node.layout.padding[0].is_finite() {
                        node.layout.padding[0].max(0.0)
                    } else {
                        0.0
                    };
                    let inner_w = (r.w - pad_l - pad_r).max(0.0);
                    let align_dx = match node.text_style.align {
                        TextAlignMode::Start => 0.0,
                        TextAlignMode::Center => inner_w * 0.5,
                        TextAlignMode::End => inner_w,
                    };
                    let cx = ((r.x + pad_l + align_dx + 1.0) as f64)
                        .clamp(r.x as f64, (r.x + r.w - 2.0) as f64);
                    let y0 = (r.y + pad_t).clamp(r.y, (r.y + r.h - 2.0).max(r.y)) as f64;
                    let y1 = (y0 + 18.0).min((r.y + r.h - 2.0).max(r.y) as f64);
                    (cx, y0, y1)
                };
                ctx.set_paint(rgba_color([112, 182, 255, 255]));
                ctx.fill_rect(&Rect::new(cx, y0, cx + 1.8, y1));
            }
            _ => {}
        }
    }

    fn draw_vector_scrollbars<S: VectorCanvasSink>(
        &self,
        ctx: &mut S,
        r: LayoutRect,
        scroll_y: f32,
        max_y: f32,
        scroll_x: f32,
        max_x: f32,
    ) {
        let wf = self.render_mode == RenderMode::Wireframe;
        if max_y.is_finite() && max_y > 0.5 && r.h > 28.0 {
            let track_h = (r.h - 12.0).max(16.0);
            let total_h = r.h + max_y;
            let thumb_h = ((r.h / total_h) * track_h).clamp(20.0, track_h);
            let t = (scroll_y / max_y).clamp(0.0, 1.0);
            let ty = r.y + 6.0 + t * (track_h - thumb_h);
            let track = Rect::new(
                (r.x + r.w - 8.0) as f64,
                (r.y + 6.0) as f64,
                (r.x + r.w - 2.0) as f64,
                (r.y + r.h - 6.0) as f64,
            );
            let thumb = Rect::new(
                (r.x + r.w - 7.5) as f64,
                ty as f64,
                (r.x + r.w - 2.5) as f64,
                (ty + thumb_h) as f64,
            );
            if wf {
                ctx.set_paint(rgba_color([72, 224, 255, 200]));
                ctx.set_stroke(Stroke::new(1.0));
                stroke_rounded(ctx, thumb, 2.5);
            } else {
                ctx.set_paint(rgba_color([255, 255, 255, 18]));
                fill_rounded(ctx, track, 3.0);
                ctx.set_paint(rgba_color([126, 152, 198, 170]));
                fill_rounded(ctx, thumb, 2.5);
            }
        }
        if max_x.is_finite() && max_x > 0.5 && r.w > 28.0 {
            let track_w = (r.w - 16.0).max(16.0);
            let total_w = r.w + max_x;
            let thumb_w = ((r.w / total_w) * track_w).clamp(20.0, track_w);
            let t = (scroll_x / max_x).clamp(0.0, 1.0);
            let tx = r.x + 6.0 + t * (track_w - thumb_w);
            let thumb = Rect::new(
                tx as f64,
                (r.y + r.h - 7.5) as f64,
                (tx + thumb_w) as f64,
                (r.y + r.h - 2.5) as f64,
            );
            ctx.set_paint(rgba_color([126, 152, 198, 170]));
            if wf {
                ctx.set_stroke(Stroke::new(1.0));
                stroke_rounded(ctx, thumb, 2.5);
            } else {
                fill_rounded(ctx, thumb, 2.5);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_floating_overlays<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        tree: &UiTree,
        computed: &ComputedLayout,
        vw: f32,
        vh: f32,
        nodes_drawn: &mut usize,
        glyphs_drawn: &mut usize,
    ) {
        let wf = self.render_mode == RenderMode::Wireframe;
        for oid in tree.active_overlay_nodes() {
            let Some(node) = tree.get(oid) else {
                continue;
            };
            match &node.kind {
                UiNodeKind::Select {
                    options,
                    selected,
                    open: true,
                    ..
                } => {
                    if let Some(&anchor) = computed.rects.get(&oid) {
                        let r = select_overlay_rect(anchor, options.len(), vh);
                        self.draw_popup_panel(ctx, r);
                        *nodes_drawn += 1;
                        for (i, opt) in options.iter().take(8).enumerate() {
                            let oy = r.y + 4.0 + (i as f32) * 30.0;
                            if *selected == Some(i) && !wf {
                                ctx.set_paint(rgba_color([52, 102, 192, 190]));
                                fill_rounded(
                                    ctx,
                                    Rect::new(
                                        (r.x + 4.0) as f64,
                                        oy as f64,
                                        (r.x + r.w - 4.0) as f64,
                                        (oy + 28.0) as f64,
                                    ),
                                    4.0,
                                );
                            }
                            self.draw_inline_label(
                                ctx,
                                opt,
                                r.x + 12.0,
                                oy + 6.0,
                                13.5,
                                if *selected == Some(i) { 600.0 } else { 400.0 },
                                [240, 245, 255, 255],
                                Some((r.w - 24.0).max(24.0)),
                                glyphs_drawn,
                            );
                        }
                    }
                }
                UiNodeKind::Combobox {
                    options,
                    selected,
                    query,
                    open: true,
                    ..
                } => {
                    if let Some(&anchor) = computed.rects.get(&oid) {
                        let q = query.trim().to_ascii_lowercase();
                        let filtered: Vec<(usize, &String)> = options
                            .iter()
                            .enumerate()
                            .filter(|(_, o)| q.is_empty() || o.to_ascii_lowercase().contains(&q))
                            .take(8)
                            .collect();
                        let r = select_overlay_rect(anchor, filtered.len(), vh);
                        self.draw_popup_panel(ctx, r);
                        *nodes_drawn += 1;
                        for (row_i, &(orig_i, opt)) in filtered.iter().enumerate() {
                            let oy = r.y + 4.0 + (row_i as f32) * 30.0;
                            if *selected == Some(orig_i) && !wf {
                                ctx.set_paint(rgba_color([52, 102, 192, 190]));
                                fill_rounded(
                                    ctx,
                                    Rect::new(
                                        (r.x + 4.0) as f64,
                                        oy as f64,
                                        (r.x + r.w - 4.0) as f64,
                                        (oy + 28.0) as f64,
                                    ),
                                    4.0,
                                );
                            }
                            self.draw_inline_label(
                                ctx,
                                opt,
                                r.x + 12.0,
                                oy + 6.0,
                                13.5,
                                500.0,
                                [240, 245, 255, 255],
                                Some((r.w - 24.0).max(24.0)),
                                glyphs_drawn,
                            );
                        }
                    }
                }
                UiNodeKind::MenuBar {
                    menus,
                    open_menu: Some(midx),
                } => {
                    if let (Some(&bar_r), Some(menu)) = (computed.rects.get(&oid), menus.get(*midx)) {
                        let r = menubar_overlay_rect(bar_r, *midx, menus.len(), menu.items.len(), vw, vh);
                        self.draw_menu_items_popup(ctx, r, &menu.items, glyphs_drawn);
                        *nodes_drawn += 1;
                    }
                }
                UiNodeKind::ContextMenu {
                    items,
                    open: true,
                    anchor_x,
                    anchor_y,
                } => {
                    let r = context_menu_overlay_rect(*anchor_x, *anchor_y, items.len(), vw, vh);
                    self.draw_menu_items_popup(ctx, r, items, glyphs_drawn);
                    *nodes_drawn += 1;
                }
                UiNodeKind::Popover {
                    title,
                    open: true,
                    anchor_x,
                    anchor_y,
                } => {
                    let w = 220.0f32.min((vw - 16.0).max(120.0));
                    let h = 88.0f32;
                    let r = LayoutRect {
                        x: anchor_x.clamp(8.0, (vw - w - 8.0).max(8.0)),
                        y: anchor_y.clamp(8.0, (vh - h - 8.0).max(8.0)),
                        w,
                        h,
                    };
                    self.draw_popup_panel(ctx, r);
                    *nodes_drawn += 1;
                    self.draw_inline_label(
                        ctx,
                        title,
                        r.x + 12.0,
                        r.y + 10.0,
                        13.5,
                        600.0,
                        [240, 245, 255, 255],
                        Some((r.w - 24.0).max(24.0)),
                        glyphs_drawn,
                    );
                }
                UiNodeKind::Tooltip {
                    text,
                    visible: true,
                    anchor_x,
                    anchor_y,
                } => {
                    self.draw_tooltip_bubble(ctx, text, *anchor_x, *anchor_y, vw, vh, glyphs_drawn);
                    *nodes_drawn += 1;
                }
                UiNodeKind::ToastStack { toasts } => {
                    for (idx, t) in toasts.iter().take(5).enumerate() {
                        let r = toast_overlay_rect(vw, vh, idx);
                        let (accent, icon) = match t.level {
                            ToastLevel::Info => ([88, 162, 255, 255], VectorIconName::Info),
                            ToastLevel::Success => ([56, 206, 146, 255], VectorIconName::CheckCircle),
                            ToastLevel::Warning => ([242, 184, 62, 255], VectorIconName::AlertTriangle),
                            ToastLevel::Error => ([242, 96, 108, 255], VectorIconName::AlertCircle),
                        };
                        self.draw_popup_panel(ctx, r);
                        let strip = Rect::new(
                            r.x as f64,
                            r.y as f64,
                            (r.x + 4.0) as f64,
                            (r.y + r.h) as f64,
                        );
                        ctx.set_paint(rgba_color(accent));
                        if wf {
                            ctx.set_stroke(Stroke::new(1.5));
                            ctx.stroke_rect(&strip);
                        } else {
                            fill_rounded(ctx, strip, 2.0);
                        }
                        let ip = icon_to_bezpath(icon, (r.x + 12.0) as f64, (r.y + 18.0) as f64, 18.0);
                        ctx.set_paint(rgba_color(accent));
                        ctx.set_stroke(Stroke::new(1.8).with_caps(Cap::Round));
                        ctx.stroke_path(&ip);
                        self.draw_inline_label(
                            ctx,
                            &t.title,
                            r.x + 38.0,
                            r.y + 10.0,
                            13.0,
                            700.0,
                            [244, 248, 255, 255],
                            Some((r.w - 64.0).max(40.0)),
                            glyphs_drawn,
                        );
                        self.draw_inline_label(
                            ctx,
                            &t.message,
                            r.x + 38.0,
                            r.y + 29.0,
                            11.5,
                            400.0,
                            [180, 194, 220, 255],
                            Some((r.w - 64.0).max(40.0)),
                            glyphs_drawn,
                        );
                        if t.dismissible {
                            let cp = icon_to_bezpath(
                                VectorIconName::Close,
                                (r.x + r.w - 24.0) as f64,
                                (r.y + 10.0) as f64,
                                14.0,
                            );
                            ctx.set_paint(rgba_color([160, 174, 200, 255]));
                            ctx.set_stroke(Stroke::new(1.6).with_caps(Cap::Round));
                            ctx.stroke_path(&cp);
                        }
                        *nodes_drawn += 1;
                    }
                }
                _ => {}
            }
        }

        // Hovered node tooltip (if attached via `Element::tooltip(...)`)
        if let Some(hid) = tree.hovered_node
            && let Some(tip) = tree.node_tooltips.get(&hid)
            && let Some(&hr) = computed.rects.get(&hid)
        {
            self.draw_tooltip_bubble(ctx, tip, hr.x, hr.y + hr.h + 6.0, vw, vh, glyphs_drawn);
            *nodes_drawn += 1;
        }
    }

    fn draw_popup_panel<S: VectorCanvasSink>(&self, ctx: &mut S, r: LayoutRect) {
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        if self.render_mode == RenderMode::Wireframe {
            ctx.set_paint(rgba_color([10, 16, 28, 220]));
            fill_rounded(ctx, kr, 8.0);
            ctx.set_paint(rgba_color([255, 196, 64, 255]));
            ctx.set_stroke(Stroke::new(1.5));
            stroke_rounded(ctx, kr, 8.0);
            return;
        }
        let sr = Rect::new(kr.x0, kr.y0 + 6.0, kr.x1, kr.y1 + 6.0);
        ctx.set_paint(rgba_color([0, 0, 0, 150]));
        ctx.fill_blurred_rounded_rect(&sr, 8.0, 12.0);
        ctx.set_paint(rgba_color([22, 29, 44, 252]));
        fill_rounded(ctx, kr, 8.0);
        ctx.set_paint(rgba_color([86, 118, 178, 255]));
        ctx.set_stroke(Stroke::new(1.2));
        stroke_rounded(ctx, kr, 8.0);
    }

    fn draw_menu_items_popup<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        r: LayoutRect,
        items: &[crate::scene::MenuItemSpec],
        glyphs_drawn: &mut usize,
    ) {
        self.draw_popup_panel(ctx, r);
        for (i, item) in items.iter().take(14).enumerate() {
            let iy = r.y + 5.0 + (i as f32) * 28.0;
            if item.separator {
                let mut sep = BezPath::new();
                sep.move_to(((r.x + 8.0) as f64, (iy + 14.0) as f64));
                sep.line_to(((r.x + r.w - 8.0) as f64, (iy + 14.0) as f64));
                ctx.set_paint(rgba_color([72, 86, 114, 200]));
                ctx.set_stroke(Stroke::new(1.0));
                ctx.stroke_path(&sep);
                continue;
            }
            let text_col = if item.disabled {
                [112, 124, 148, 255]
            } else {
                [238, 244, 255, 255]
            };
            if let Some(icon) = item.icon {
                let p = icon_to_bezpath(icon, (r.x + 10.0) as f64, (iy + 6.0) as f64, 15.0);
                ctx.set_paint(rgba_color(text_col));
                ctx.set_stroke(Stroke::new(1.5).with_caps(Cap::Round));
                ctx.stroke_path(&p);
            }
            self.draw_inline_label(
                ctx,
                &item.label,
                r.x + if item.icon.is_some() { 32.0 } else { 12.0 },
                iy + 6.0,
                13.0,
                500.0,
                text_col,
                Some((r.w - 72.0).max(40.0)),
                glyphs_drawn,
            );
            if let Some(sc) = &item.shortcut {
                self.draw_inline_label(
                    ctx,
                    sc,
                    (r.x + r.w - 62.0).max(r.x + 60.0),
                    iy + 7.0,
                    11.5,
                    400.0,
                    [150, 166, 198, 255],
                    Some(54.0),
                    glyphs_drawn,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tooltip_bubble<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        text: &str,
        anchor_x: f32,
        anchor_y: f32,
        vw: f32,
        vh: f32,
        glyphs_drawn: &mut usize,
    ) {
        let w = ((text.chars().count() as f32) * 7.4 + 22.0).clamp(64.0, (vw - 16.0).max(80.0));
        let h = 28.0f32;
        let x = anchor_x.clamp(6.0, (vw - w - 6.0).max(6.0));
        let y = anchor_y.clamp(6.0, (vh - h - 6.0).max(6.0));
        let r = LayoutRect { x, y, w, h };
        self.draw_popup_panel(ctx, r);
        self.draw_inline_label(
            ctx,
            text,
            x + 9.0,
            y + 6.0,
            12.0,
            500.0,
            [240, 246, 255, 255],
            Some((w - 18.0).max(20.0)),
            glyphs_drawn,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inline_label<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        weight: f32,
        color: [u8; 4],
        max_w: Option<f32>,
        glyphs_drawn: &mut usize,
    ) {
        if text.is_empty() {
            return;
        }
        let key = InlineLabelKey {
            text: text.to_string(),
            size_q: (font_size * 10.0).round() as u16,
            weight_q: weight.round() as u16,
            color,
            max_w_q: max_w.filter(|v| v.is_finite()).map(|v| (v * 2.0).round() as u32),
        };
        if !self.inline_labels.contains_key(&key) {
            let mut b = self
                .inline_layout_cx
                .ranged_builder(&mut self.inline_font_cx, text, 1.0, true);
            b.push_default(StyleProperty::FontFamily(FontFamily::from("sans-serif")));
            b.push_default(StyleProperty::FontSize(font_size.clamp(8.0, 72.0)));
            b.push_default(StyleProperty::FontWeight(FontWeight::new(
                weight.clamp(100.0, 900.0),
            )));
            b.push_default(StyleProperty::LineHeight(
                parley::LineHeight::FontSizeRelative(1.25),
            ));
            b.push_default(StyleProperty::Brush(color));
            let mut layout = b.build(text);
            layout.set_alignment(Alignment::Start, AlignmentOptions::default());
            layout.break_all_lines(max_w.filter(|v| v.is_finite()));
            if self.inline_labels.len() >= MAX_INLINE_LABEL_CACHE {
                self.inline_labels.clear();
            }
            self.inline_labels.insert(key.clone(), layout);
        }
        if let Some(pl) = self.inline_labels.get(&key).cloned() {
            self.draw_parley_layout(ctx, &pl, x, y, glyphs_drawn);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inline_label_aligned<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        weight: f32,
        color: [u8; 4],
        max_w: Option<f32>,
        align_center: bool,
        glyphs_drawn: &mut usize,
    ) {
        if text.is_empty() {
            return;
        }
        let key = InlineLabelKey {
            text: text.to_string(),
            size_q: (font_size * 10.0).round() as u16,
            weight_q: weight.round() as u16,
            color,
            max_w_q: max_w.filter(|v| v.is_finite()).map(|v| (v * 2.0).round() as u32),
        };
        if !self.inline_labels.contains_key(&key) {
            let mut b = self
                .inline_layout_cx
                .ranged_builder(&mut self.inline_font_cx, text, 1.0, true);
            b.push_default(StyleProperty::FontFamily(FontFamily::from("sans-serif")));
            b.push_default(StyleProperty::FontSize(font_size.clamp(8.0, 72.0)));
            b.push_default(StyleProperty::FontWeight(FontWeight::new(
                weight.clamp(100.0, 900.0),
            )));
            b.push_default(StyleProperty::LineHeight(
                parley::LineHeight::FontSizeRelative(1.25),
            ));
            b.push_default(StyleProperty::Brush(color));
            let mut layout = b.build(text);
            layout.set_alignment(Alignment::Start, AlignmentOptions::default());
            layout.break_all_lines(max_w.filter(|v| v.is_finite()));
            if self.inline_labels.len() >= MAX_INLINE_LABEL_CACHE {
                self.inline_labels.clear();
            }
            self.inline_labels.insert(key.clone(), layout);
        }
        if let Some(pl) = self.inline_labels.get(&key).cloned() {
            let draw_x = if align_center {
                x - pl.width() * 0.5
            } else {
                x
            };
            self.draw_parley_layout(ctx, &pl, draw_x, y, glyphs_drawn);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_splat_viewport_cpu<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        r: LayoutRect,
        source: &SplatSourceRef,
        mode: vux_math::SplatRenderMode,
        camera: SplatCamera,
        wireframe: bool,
        wireframe_budget: u32,
        glyphs_drawn: &mut usize,
    ) {
        if !r.is_finite() || r.w <= 4.0 || r.h <= 4.0 {
            return;
        }
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        if !wireframe {
            ctx.set_paint(rgba_color([11, 16, 28, 255]));
            ctx.fill_rect(&kr);
        }
        // Subtle analytical coordinate grid inside CPU splat fallback viewport
        let grid_col = if wireframe {
            [56, 130, 170, 90]
        } else {
            [36, 48, 72, 110]
        };
        ctx.set_paint(rgba_color(grid_col));
        ctx.set_stroke(Stroke::new(0.8));
        for i in 1..4 {
            let t = i as f64 / 4.0;
            let gx = r.x as f64 + r.w as f64 * t;
            let gy = r.y as f64 + r.h as f64 * t;
            let mut p = BezPath::new();
            p.move_to((gx, r.y as f64));
            p.line_to((gx, (r.y + r.h) as f64));
            p.move_to((r.x as f64, gy));
            p.line_to(((r.x + r.w) as f64, gy));
            ctx.stroke_path(&p);
        }

        let count_rendered: usize = match source {
            SplatSourceRef::Procedural(splats) => {
                let eye = vux_math::Vec3::new(camera.eye[0], camera.eye[1], camera.eye[2]);
                let target = vux_math::Vec3::new(camera.target[0], camera.target[1], camera.target[2]);
                let up_hint = vux_math::Vec3::new(camera.up[0], camera.up[1], camera.up[2]);
                let fwd = (target - eye).normalized_or(vux_math::Vec3::new(0.0, 0.0, -1.0));
                let right = fwd
                    .cross(up_hint)
                    .normalized_or(vux_math::Vec3::new(1.0, 0.0, 0.0));
                let up = right.cross(fwd).normalized_or(vux_math::Vec3::Y);
                let half_fov = (camera.fov_y_rad.clamp(0.2, 2.4)) * 0.5;
                let tan_half = vux_math::det_f64::tan_f64(half_fov).max(0.05);
                let f = (r.h as f64 * 0.5) / tan_half;
                let cx = r.x as f64 + r.w as f64 * 0.5;
                let cy = r.y as f64 + r.h as f64 * 0.5;
                let z_near = camera.z_near.max(0.05);
                let z_far = camera.z_far.max(z_near + 1.0);

                // Select nearest splats up to budget first, then draw back-to-front painter order.
                let cap = (wireframe_budget as usize).clamp(128, 2048);
                let mut visible: Vec<(f64, f64, f64, f64, [u8; 4])> =
                    Vec::with_capacity(splats.len().min(cap));
                for sp in splats {
                    let rel = sp.center - eye;
                    let z = rel.dot(fwd);
                    if z <= z_near || z >= z_far {
                        continue;
                    }
                    let rx = rel.dot(right);
                    let ry = rel.dot(up);
                    let (sx, sy, rad) = if camera.orthographic {
                        let scale = r.h as f64 * 0.14;
                        let s_avg = (sp.scale.x + sp.scale.y + sp.scale.z) / 3.0;
                        (cx + rx * scale, cy - ry * scale, (s_avg * scale).clamp(1.6, 26.0))
                    } else {
                        let inv_z = 1.0 / z;
                        let s_avg = (sp.scale.x + sp.scale.y + sp.scale.z) / 3.0;
                        (
                            cx + rx * f * inv_z,
                            cy - ry * f * inv_z,
                            (s_avg * f * inv_z).clamp(1.8, 28.0),
                        )
                    };
                    if sx + rad < r.x as f64
                        || sx - rad > (r.x + r.w) as f64
                        || sy + rad < r.y as f64
                        || sy - rad > (r.y + r.h) as f64
                    {
                        continue;
                    }
                    let mut col = oklch_to_srgb_u8(sp.color);
                    let alpha = (sp.opacity.clamp(0.15, 1.0) * 230.0).round() as u8;
                    col[3] = alpha;
                    visible.push((z, sx, sy, rad, col));
                }
                // Nearest first -> keep closest `cap` splats
                visible.sort_by(|a, b| a.0.total_cmp(&b.0));
                if visible.len() > cap {
                    visible.truncate(cap);
                }
                // Painter order: farthest -> nearest
                for &(_z, sx, sy, rad, col) in visible.iter().rev() {
                    if wireframe {
                        let cp = Circle::new((sx, sy), rad.max(1.5)).to_path(0.15);
                        ctx.set_paint(rgba_color([110, 240, 210, 220]));
                        ctx.set_stroke(Stroke::new(0.9));
                        ctx.stroke_path(&cp);
                    } else {
                        // Analytical 2-ring Gaussian kernel approximation (halo + bright core)
                        let halo_alpha = (col[3] as f32 * 0.28).round().clamp(14.0, 96.0) as u8;
                        let halo_p = Circle::new((sx, sy), rad * 1.75).to_path(0.18);
                        ctx.set_paint(rgba_color([col[0], col[1], col[2], halo_alpha]));
                        ctx.fill_path(&halo_p);
                        let core_p = Circle::new((sx, sy), (rad * 0.85).max(1.2)).to_path(0.18);
                        ctx.set_paint(rgba_color(col));
                        ctx.fill_path(&core_p);
                    }
                }
                visible.len()
            }
            SplatSourceRef::Procedural2D(splats) => {
                let cap = (wireframe_budget as usize).clamp(128, 2048);
                let mut drawn = 0usize;
                for sp in splats.iter().take(cap) {
                    let sx = r.x as f64 + (sp.center.x * 0.5 + 0.5) * r.w as f64;
                    let sy = r.y as f64 + (0.5 - sp.center.y * 0.5) * r.h as f64;
                    let rad = (1.0 / sp.inv_cov_upper[0].max(0.01).sqrt() * 14.0).clamp(2.0, 22.0);
                    let mut col = oklch_to_srgb_u8(sp.color);
                    col[3] = (sp.opacity.clamp(0.15, 1.0) * 230.0).round() as u8;
                    let cp = Circle::new((sx, sy), rad).to_path(0.15);
                    if wireframe {
                        ctx.set_paint(rgba_color([110, 240, 210, 220]));
                        ctx.set_stroke(Stroke::new(1.0));
                        ctx.stroke_path(&cp);
                    } else {
                        ctx.set_paint(rgba_color(col));
                        ctx.fill_path(&cp);
                    }
                    drawn += 1;
                }
                drawn
            }
            SplatSourceRef::AssetUri(_) => 0,
        };

        let caption = format!(
            "SplatViewport ({}) · {} analytical splats",
            mode.as_str(),
            count_rendered
        );
        self.draw_inline_label(
            ctx,
            &caption,
            r.x + 10.0,
            r.y + 8.0,
            11.0,
            600.0,
            if wireframe {
                [120, 255, 196, 240]
            } else {
                [172, 204, 248, 230]
            },
            Some((r.w - 20.0).max(40.0)),
            glyphs_drawn,
        );
    }

    fn draw_parley_layout<S: VectorCanvasSink>(
        &mut self,
        ctx: &mut S,
        layout: &parley::Layout<[u8; 4]>,
        origin_x: f32,
        origin_y: f32,
        glyphs_drawn: &mut usize,
    ) {
        let wf = self.render_mode == RenderMode::Wireframe;
        if wf {
            let w = layout.width().max(2.0);
            let h = layout.height().max(8.0);
            let frame = Rect::new(
                origin_x as f64,
                origin_y as f64,
                (origin_x + w) as f64,
                (origin_y + h) as f64,
            );
            ctx.set_paint(rgba_color([120, 255, 180, 140]));
            ctx.set_stroke(Stroke::new(0.8));
            ctx.stroke_rect(&frame);
        }
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    let font = run.font();
                    let font_size = run.font_size();
                    let style_col = if wf {
                        [150, 240, 255, 255]
                    } else {
                        glyph_run.style().brush
                    };
                    let mut x = origin_x + glyph_run.offset();
                    let y = origin_y + glyph_run.baseline();

                    let glyphs: Vec<Glyph> = glyph_run
                        .glyphs()
                        .map(|g| {
                            let gx = x + g.x;
                            let gy = y - g.y;
                            x += g.advance;
                            Glyph {
                                id: g.id,
                                x: gx,
                                y: gy,
                            }
                        })
                        .collect();

                    *glyphs_drawn += glyphs.len();
                    let coords: Vec<i16> = run
                        .normalized_coords()
                        .iter()
                        .map(|c| c.to_bits())
                        .collect();
                    ctx.set_paint(rgba_color(style_col));
                    ctx.draw_glyph_run(font, font_size, &coords, glyphs, wf);
                }
            }
        }
    }
}

fn build_arc_path(
    cx: f64,
    cy: f64,
    radius: f64,
    start_rad: f64,
    end_rad: f64,
    segments: usize,
) -> BezPath {
    let mut path = BezPath::new();
    let n = segments.max(4);
    for i in 0..=n {
        let t = (i as f64) / (n as f64);
        let a = start_rad + (end_rad - start_rad) * t;
        let pt = (cx + radius * a.cos(), cy + radius * a.sin());
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path
}

fn format_size_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn caret_advance_at_byte(
    layout: &parley::Layout<[u8; 4]>,
    byte_target: usize,
    full_w: f32,
    clamped_char: usize,
    char_len: usize,
) -> f32 {
    let cursor = parley::Cursor::from_byte_index(layout, byte_target, parley::Affinity::Downstream);
    let geom = cursor.geometry(layout, 1.8);
    if geom.x0.is_finite() {
        return geom.x0 as f32;
    }
    full_w * (clamped_char as f32 / char_len.max(1) as f32)
}

fn rgba_color(c: [u8; 4]) -> AlphaColor<vello_cpu::color::Srgb> {
    AlphaColor::from_rgba8(c[0], c[1], c[2], c[3])
}

fn fill_rounded<S: VectorCanvasSink>(ctx: &mut S, r: Rect, rad: f64) {
    if rad <= 0.25 {
        ctx.fill_rect(&r);
    } else {
        let path = RoundedRect::from_rect(r, rad).to_path(0.1);
        ctx.fill_path(&path);
    }
}

fn stroke_rounded<S: VectorCanvasSink>(ctx: &mut S, r: Rect, rad: f64) {
    if rad <= 0.25 {
        ctx.stroke_rect(&r);
    } else {
        let path = RoundedRect::from_rect(r, rad).to_path(0.1);
        ctx.stroke_path(&path);
    }
}

fn premul_pixmap_to_straight_rgba8(pixmap: &Pixmap) -> Vec<u8> {
    let src = pixmap.data_as_u8_slice();
    let mut out = vec![0u8; src.len()];
    let (src_chunks, _) = src.as_chunks::<4>();
    let (dst_chunks, _) = out.as_chunks_mut::<4>();
    for (d, p) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
        let a = p[3];
        if a == 255 {
            *d = *p;
        } else if a == 0 {
            *d = [0, 0, 0, 0];
        } else {
            let inv = 255.0 / (a as f32);
            *d = [
                ((p[0] as f32 * inv + 0.5) as u32).min(255) as u8,
                ((p[1] as f32 * inv + 0.5) as u32).min(255) as u8,
                ((p[2] as f32 * inv + 0.5) as u32).min(255) as u8,
                a,
            ];
        }
    }
    out
}

fn alpha_over_straight_rgba8(dst: &mut [u8], src: &[u8]) {
    let (dst_chunks, _) = dst.as_chunks_mut::<4>();
    let (src_chunks, _) = src.as_chunks::<4>();
    for (d, s) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
        let sa = s[3] as f32 / 255.0;
        if sa <= 0.0 {
            continue;
        }
        if sa >= 1.0 {
            d.copy_from_slice(s);
            continue;
        }
        let da = d[3] as f32 / 255.0;
        let out_a = (sa + da * (1.0 - sa)).clamp(0.0, 1.0);
        if out_a <= 1.0e-6 {
            d.copy_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        let inv_out = 1.0 / out_a;
        let dw = da * (1.0 - sa);
        d[0] = (((s[0] as f32 * sa + d[0] as f32 * dw) * inv_out).round()).clamp(0.0, 255.0) as u8;
        d[1] = (((s[1] as f32 * sa + d[1] as f32 * dw) * inv_out).round()).clamp(0.0, 255.0) as u8;
        d[2] = (((s[2] as f32 * sa + d[2] as f32 * dw) * inv_out).round()).clamp(0.0, 255.0) as u8;
        d[3] = ((out_a * 255.0).round()).clamp(0.0, 255.0) as u8;
    }
}
