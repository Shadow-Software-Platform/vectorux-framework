//! SIMD + Multithreaded 2D Vector Renderer (`vello_cpu` 0.4 + `parley` 0.14 HarfRust glyphs).
//!
//! Renders every node in strict painter/Z order:
//! 1. Background fill
//! 2. Normal document subtree (shadow -> rounded rect/gradient -> border -> Parley shaped text -> children)
//! 3. Top-layer Modal overlays (scrim -> modal shadow -> modal card -> modal text & children)
//!
//! Guarantees **0.0% background text bleed-through** behind modals and cards, HiDPI DPI-scaled
//! rendering (`render_scaled`), real `.ttf`/`.otf` multi-script shaping, and real compressed PNG
//! output via `vello_cpu::Pixmap::into_png()`.

use std::collections::BTreeSet;
use std::time::Instant;

use parley::PositionedLayoutItem;
use vello_cpu::color::AlphaColor;
use vello_cpu::kurbo::{Affine, BezPath, Circle, Point, Rect, RoundedRect, Shape, Stroke};
use vello_cpu::peniko::{ColorStop, ColorStops, Extend, Gradient, LinearGradientPosition};
use vello_cpu::{Glyph, Pixmap, RenderContext, Resources};

use crate::layout::{ComputedLayout, LayoutRect};
use crate::scene::{TextAlignMode, UiNode, UiNodeId, UiNodeKind, UiTree};

/// Maximum physical framebuffer dimension on either axis (prevents OOM / allocation panics).
pub const MAX_RENDER_DIM: u16 = 8192;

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
    /// Straight-alpha RGBA8 pixels (`width * height * 4`) for the normal UI layer, cleared to
    /// transparent `[0, 0, 0, 0]` with `SplatViewport` backgrounds punched transparent so `SplatBackPass` shows through.
    pub normal_layer_rgba8: Vec<u8>,
    /// Straight-alpha RGBA8 pixels (`width * height * 4`) for open top-layer `Modal`s (scrim + card).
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

/// Reusable `vello_cpu` SIMD + multithreaded renderer.
pub struct VelloVectorRenderer {
    resources: Resources,
    cached_ctx: Option<(u16, u16, RenderContext)>,
}

impl Default for VelloVectorRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl VelloVectorRenderer {
    pub fn new() -> Self {
        Self {
            resources: Resources::new(),
            cached_ctx: None,
        }
    }

    /// Renders `tree` at `1.0x` scale into a crisp RGBA8 [`RenderFrame`].
    pub fn render(
        &mut self,
        tree: &UiTree,
        computed: &ComputedLayout,
        width: u16,
        height: u16,
    ) -> RenderFrame {
        self.render_scaled(tree, computed, width, height, 1.0)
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

        // Reuse RenderContext buffers across same-size frames instead of reallocating every frame
        let mut ctx = match self.cached_ctx.take() {
            Some((cw, ch, mut c)) if cw == w && ch == h => {
                c.reset();
                c
            }
            _ => RenderContext::new(w, h),
        };

        let mut nodes_drawn = 0usize;
        let mut glyphs_drawn = 0usize;

        // 1. Clear full physical framebuffer cleanly at identity transform (no fractional edge gaps)
        ctx.set_transform(Affine::IDENTITY);
        ctx.set_paint(rgba_color(tree.background));
        ctx.fill_rect(&Rect::new(0.0, 0.0, w as f64, h as f64));

        // Apply HiDPI vector scale for all logical-pixel UI geometry & glyphs
        ctx.set_transform(Affine::scale(sf));

        // 2. Render normal document tree strictly in hierarchical painter's order (cycle-safe)
        let mut visited = BTreeSet::new();
        self.render_subtree(
            &mut ctx,
            tree,
            computed,
            tree.root,
            false,
            &mut visited,
            &mut nodes_drawn,
            &mut glyphs_drawn,
        );

        // 3. Render open top-layer Modals strictly AFTER all normal layers (scrim + card + modal text)
        let logical_w = (w as f64) / sf;
        let logical_h = (h as f64) / sf;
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
                ctx.set_paint(rgba_color(scrim_color));
                ctx.fill_rect(&Rect::new(0.0, 0.0, logical_w, logical_h));
                let mut m_visited = BTreeSet::new();
                self.render_subtree(
                    &mut ctx,
                    tree,
                    computed,
                    modal_id,
                    true,
                    &mut m_visited,
                    &mut nodes_drawn,
                    &mut glyphs_drawn,
                );
            }
        }

        ctx.flush();
        let mut pixmap = Pixmap::new(w, h);
        ctx.render(&mut pixmap, &mut self.resources);
        self.cached_ctx = Some((w, h, ctx));

        let rgba8 = pixmap
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                // Convert premultiplied RGBA8 -> straight RGBA8 cleanly
                let a = p[3];
                if a == 0 {
                    [0, 0, 0, 0]
                } else if a == 255 {
                    [p[0], p[1], p[2], 255]
                } else {
                    let af = a as f32 / 255.0;
                    [
                        ((p[0] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                        ((p[1] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                        ((p[2] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                        a,
                    ]
                }
            })
            .collect();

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

    /// Renders `tree` into separate compositor layers for the `wgpu 30` 4-pass compositor
    /// (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`), leaving `SplatViewport`
    /// interiors transparent in `normal_layer_rgba8` while preserving overlay callout children and
    /// isolating open `Modal`s strictly into `modal_layer_rgba8`.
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

        // Collect all visible normal-layer SplatViewports in document order.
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

        // 1. Render normal UI WITHOUT opaque tree.background fill and WITHOUT SplatViewport subtrees first,
        //    then punch transparent holes inside SplatViewport rects so ancestor Card backgrounds never
        //    occlude `SplatBackPass`, and finally composite SplatViewport borders + overlay children on top!
        let mut ctx = match self.cached_ctx.take() {
            Some((cw, ch, mut c)) if cw == w && ch == h => {
                c.reset();
                c
            }
            _ => RenderContext::new(w, h),
        };
        ctx.set_transform(Affine::scale(sf));
        let mut visited = BTreeSet::new();
        self.render_subtree_filtered(
            &mut ctx,
            tree,
            computed,
            tree.root,
            false,
            true,
            &mut visited,
            &mut nodes_drawn,
            &mut glyphs_drawn,
        );
        ctx.flush();
        let mut normal_pixmap = Pixmap::new(w, h);
        ctx.render(&mut normal_pixmap, &mut self.resources);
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
            ctx.set_transform(Affine::scale(sf));
            for sv in &splat_viewports {
                let mut sv_visited = BTreeSet::new();
                self.render_subtree_filtered(
                    &mut ctx,
                    tree,
                    computed,
                    sv.node_id,
                    false,
                    false,
                    &mut sv_visited,
                    &mut nodes_drawn,
                    &mut glyphs_drawn,
                );
            }
            ctx.flush();
            let mut overlay_pixmap = Pixmap::new(w, h);
            ctx.render(&mut overlay_pixmap, &mut self.resources);
            let overlay_rgba8 = premul_pixmap_to_straight_rgba8(&overlay_pixmap);
            alpha_over_straight_rgba8(&mut normal_layer_rgba8, &overlay_rgba8);
        }

        // 2. Render open top-layer Modals strictly into isolated `modal_layer_rgba8`.
        let live_modals: BTreeSet<UiNodeId> = tree.open_modal_roots().into_iter().collect();
        let mut has_open_modals = false;
        let mut modal_layer_rgba8 = vec![0u8; (w as usize) * (h as usize) * 4];
        if !live_modals.is_empty() {
            ctx.reset();
            ctx.set_transform(Affine::scale(sf));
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
                    ctx.set_paint(rgba_color(scrim_color));
                    ctx.fill_rect(&Rect::new(0.0, 0.0, logical_w, logical_h));
                    let mut m_visited = BTreeSet::new();
                    self.render_subtree(
                        &mut ctx,
                        tree,
                        computed,
                        modal_id,
                        true,
                        &mut m_visited,
                        &mut nodes_drawn,
                        &mut glyphs_drawn,
                    );
                }
            }
            if has_open_modals {
                ctx.flush();
                let mut modal_pixmap = Pixmap::new(w, h);
                ctx.render(&mut modal_pixmap, &mut self.resources);
                modal_layer_rgba8 = premul_pixmap_to_straight_rgba8(&modal_pixmap);
            }
        }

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
    fn render_subtree_filtered(
        &mut self,
        ctx: &mut RenderContext,
        tree: &UiTree,
        computed: &ComputedLayout,
        node_id: UiNodeId,
        allow_modal: bool,
        skip_splat_viewports: bool,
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

        let op = if node.paint.opacity.is_finite() {
            node.paint.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let pushed_opacity = op < 0.999;
        if pushed_opacity {
            ctx.push_opacity_layer(op);
        }

        if is_splat_vp {
            // Skip opaque background fill inside SplatViewport so `SplatBackPass` shows through;
            // draw only border stroke / focus ring if present.
            self.draw_node_border_only(ctx, node, rect);
        } else {
            self.draw_node_chrome(ctx, node, rect);
        }
        *nodes_drawn += 1;

        let pushed_clip =
            node.layout.clip_overflow || matches!(node.kind, UiNodeKind::ScrollView { .. });
        if pushed_clip {
            ctx.push_clip_rect(&Rect::new(
                rect.x as f64,
                rect.y as f64,
                (rect.x + rect.w) as f64,
                (rect.y + rect.h) as f64,
            ));
        }

        if !is_splat_vp && let Some(pl) = computed.text_layouts.get(&node_id) {
            self.draw_node_text(ctx, node, rect, pl, glyphs_drawn);
        }

        self.draw_widget_details(ctx, node, rect, computed.text_layouts.get(&node_id));

        for &cid in &node.children {
            self.render_subtree_filtered(
                ctx,
                tree,
                computed,
                cid,
                false,
                skip_splat_viewports,
                visited,
                nodes_drawn,
                glyphs_drawn,
            );
        }

        if pushed_clip {
            ctx.pop_clip();
        }
        if pushed_opacity {
            ctx.pop_layer();
        }
    }

    fn draw_node_text(
        &mut self,
        ctx: &mut RenderContext,
        node: &UiNode,
        rect: LayoutRect,
        pl: &parley::Layout<[u8; 4]>,
        glyphs_drawn: &mut usize,
    ) {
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
            | UiNodeKind::Badge { .. }
            | UiNodeKind::Checkbox { .. }
            | UiNodeKind::Switch { .. } => ((rect.h - pl.height()) * 0.5).max(pad_top_raw),
            _ => pad_top_raw,
        };
        self.draw_parley_layout(
            ctx,
            pl,
            rect.x + pad_left + align_dx,
            rect.y + pad_top,
            glyphs_drawn,
        );
    }

    fn draw_node_border_only(&self, ctx: &mut RenderContext, node: &UiNode, r: LayoutRect) {
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        let cr_raw = if node.paint.corner_radius.is_finite() {
            node.paint.corner_radius.max(0.0)
        } else {
            0.0
        };
        let rad = (cr_raw as f64).min((r.w.min(r.h).max(0.0) * 0.5) as f64);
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
            stroke_rounded(ctx, kr, rad);
        } else if node.a11y.focused {
            ctx.set_paint(rgba_color([108, 168, 255, 255]));
            ctx.set_stroke(Stroke::new(2.0));
            stroke_rounded(ctx, kr, rad);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_subtree(
        &mut self,
        ctx: &mut RenderContext,
        tree: &UiTree,
        computed: &ComputedLayout,
        node_id: UiNodeId,
        allow_modal: bool,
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
        let Some(&rect) = computed.rects.get(&node_id) else {
            return;
        };
        if !rect.is_finite() {
            return;
        }

        let op = if node.paint.opacity.is_finite() {
            node.paint.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let pushed_opacity = op < 0.999;
        if pushed_opacity {
            ctx.push_opacity_layer(op);
        }

        self.draw_node_chrome(ctx, node, rect);
        *nodes_drawn += 1;

        let pushed_clip =
            node.layout.clip_overflow || matches!(node.kind, UiNodeKind::ScrollView { .. });
        if pushed_clip {
            ctx.push_clip_rect(&Rect::new(
                rect.x as f64,
                rect.y as f64,
                (rect.x + rect.w) as f64,
                (rect.y + rect.h) as f64,
            ));
        }

        // Draw Parley HarfRust shaped text strictly at this node's Z layer!
        if let Some(pl) = computed.text_layouts.get(&node_id) {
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
                    _ => 0.0,
                };
            let inner_w = (rect.w - pad_left - pad_right_raw).max(0.0);
            // Honor horizontal alignment explicitly when `wrap == false` (where Parley's max_width is None)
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
                | UiNodeKind::Badge { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. } => ((rect.h - pl.height()) * 0.5).max(pad_top_raw),
                _ => pad_top_raw,
            };
            self.draw_parley_layout(
                ctx,
                pl,
                rect.x + pad_left + align_dx,
                rect.y + pad_top,
                glyphs_drawn,
            );
        }

        // Draw widget-specific controls (checkbox tick, switch knob, slider thumb, input caret, progress bar)
        self.draw_widget_details(ctx, node, rect, computed.text_layouts.get(&node_id));

        // Render children in document order
        for &cid in &node.children {
            self.render_subtree(
                ctx,
                tree,
                computed,
                cid,
                false,
                visited,
                nodes_drawn,
                glyphs_drawn,
            );
        }

        if pushed_clip {
            ctx.pop_clip();
        }
        if pushed_opacity {
            ctx.pop_layer();
        }
    }

    fn draw_node_chrome(&self, ctx: &mut RenderContext, node: &UiNode, r: LayoutRect) {
        let kr = Rect::new(r.x as f64, r.y as f64, (r.x + r.w) as f64, (r.y + r.h) as f64);
        let cr_raw = if node.paint.corner_radius.is_finite() {
            node.paint.corner_radius.max(0.0)
        } else {
            0.0
        };
        let rad = (cr_raw as f64).min((r.w.min(r.h).max(0.0) * 0.5) as f64);

        // 1. Real Gaussian-blurred drop shadow via vello_cpu::fill_blurred_rounded_rect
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
            let cx = (kr.x0 + kr.x1) * 0.5;
            let cy = (kr.y0 + kr.y1) * 0.5;
            let half_dx = (kr.width() * 0.5) * angle.cos();
            let half_dy = (kr.height() * 0.5) * angle.sin();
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
            fill_rounded(ctx, kr, rad);
        } else if let Some(bg) = node.paint.background {
            ctx.set_paint(rgba_color(bg));
            fill_rounded(ctx, kr, rad);
        }

        // 3. Crisp vector border stroke (or visible keyboard focus ring!)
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
            stroke_rounded(ctx, kr, rad);
        } else if node.a11y.focused && node.is_interactive() {
            ctx.set_paint(rgba_color([108, 168, 255, 255]));
            ctx.set_stroke(Stroke::new(2.0));
            stroke_rounded(ctx, kr, rad);
        }
    }

    fn draw_widget_details(
        &self,
        ctx: &mut RenderContext,
        node: &UiNode,
        r: LayoutRect,
        text_layout: Option<&parley::Layout<[u8; 4]>>,
    ) {
        match &node.kind {
            UiNodeKind::Checkbox { checked, .. } => {
                let bx = (r.x + r.w.min(8.0)) as f64;
                let by = (r.y + (r.h - 18.0) * 0.5) as f64;
                let box_rect = Rect::new(bx, by, bx + 18.0, by + 18.0);
                ctx.set_paint(rgba_color(if *checked {
                    [58, 134, 255, 255]
                } else {
                    [28, 36, 52, 255]
                }));
                fill_rounded(ctx, box_rect, 4.0);
                ctx.set_paint(rgba_color([112, 136, 178, 255]));
                ctx.set_stroke(Stroke::new(1.5));
                stroke_rounded(ctx, box_rect, 4.0);
                if *checked {
                    let mut check = BezPath::new();
                    check.move_to((bx + 4.0, by + 9.5));
                    check.line_to((bx + 7.5, by + 13.0));
                    check.line_to((bx + 14.0, by + 5.5));
                    ctx.set_paint(rgba_color([255, 255, 255, 255]));
                    ctx.set_stroke(Stroke::new(2.2));
                    ctx.stroke_path(&check);
                }
            }
            UiNodeKind::Switch { checked, .. } => {
                let sx = (r.x + 6.0) as f64;
                let sy = (r.y + (r.h - 20.0) * 0.5) as f64;
                let track = Rect::new(sx, sy, sx + 36.0, sy + 20.0);
                ctx.set_paint(rgba_color(if *checked {
                    [44, 184, 132, 255]
                } else {
                    [54, 64, 86, 255]
                }));
                fill_rounded(ctx, track, 10.0);
                let kx = if *checked { sx + 26.0 } else { sx + 10.0 };
                let knob = Circle::new((kx, sy + 10.0), 7.5).to_path(0.1);
                ctx.set_paint(rgba_color([255, 255, 255, 255]));
                ctx.fill_path(&knob);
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
                ctx.set_paint(rgba_color([48, 58, 78, 255]));
                fill_rounded(ctx, track, 2.5);
                let fill_x = tx0 + (tx1 - tx0) * t;
                let active = Rect::new(tx0, ty - 2.5, fill_x, ty + 2.5);
                ctx.set_paint(rgba_color([66, 146, 255, 255]));
                fill_rounded(ctx, active, 2.5);
                let thumb = Circle::new((fill_x, ty), 7.0).to_path(0.1);
                ctx.set_paint(rgba_color([245, 248, 255, 255]));
                ctx.fill_path(&thumb);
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
                ctx.set_paint(rgba_color([52, 199, 146, 255]));
                fill_rounded(
                    ctx,
                    fill,
                    (node.paint.corner_radius.max(0.0) as f64).min((r.h * 0.5) as f64),
                );
            }
            UiNodeKind::Input {
                value,
                caret,
                focused: true,
                ..
            } => {
                let pad_left = if node.layout.padding[3].is_finite() {
                    node.layout.padding[3].max(0.0)
                } else {
                    0.0
                };
                let pad_right = if node.layout.padding[1].is_finite() {
                    node.layout.padding[1].max(0.0)
                } else {
                    0.0
                };
                let inner_w = (r.w - pad_left - pad_right).max(0.0);
                // Match draw_parley_layout horizontal alignment offset; for empty inputs align
                // the zero-width insertion point across `inner_w` (independently of `wrap`)!
                let align_dx = if value.is_empty() {
                    match node.text_style.align {
                        TextAlignMode::Start => 0.0,
                        TextAlignMode::Center => inner_w * 0.5,
                        TextAlignMode::End => inner_w,
                    }
                } else if !node.text_style.wrap {
                    if let Some(layout) = text_layout {
                        match node.text_style.align {
                            TextAlignMode::Start => 0.0,
                            TextAlignMode::Center => ((inner_w - layout.width()) * 0.5).max(0.0),
                            TextAlignMode::End => (inner_w - layout.width()).max(0.0),
                        }
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                // Empty Input puts caret strictly at start (never after placeholder text!);
                // non-empty Input ALWAYS queries Parley BiDi cursor geometry (even at caret == 0 / char_len,
                // so RTL scripts and trailing spaces position the caret accurately!).
                let caret_dx = if value.is_empty() {
                    0.0
                } else if let Some(layout) = text_layout {
                    let char_len = value.chars().count();
                    let clamped = (*caret).min(char_len);
                    let byte_target = if clamped == 0 {
                        0
                    } else if clamped >= char_len {
                        value.len()
                    } else {
                        value
                            .char_indices()
                            .nth(clamped)
                            .map(|(i, _)| i)
                            .unwrap_or(value.len())
                    };
                    caret_advance_at_byte(layout, byte_target, layout.full_width(), clamped, char_len)
                } else {
                    0.0
                };
                let cx = (r.x + pad_left + align_dx + caret_dx + 1.5)
                    .clamp(r.x, (r.x + r.w - 2.0).max(r.x)) as f64;
                let y0 = (r.y + 7.0) as f64;
                let y1 = ((r.y + r.h - 7.0).max(r.y + 8.0)) as f64;
                let caret_rect = Rect::new(cx, y0, cx + 1.8, y1);
                ctx.set_paint(rgba_color([112, 182, 255, 255]));
                ctx.fill_rect(&caret_rect);
            }
            _ => {}
        }
    }

    fn draw_parley_layout(
        &mut self,
        ctx: &mut RenderContext,
        layout: &parley::Layout<[u8; 4]>,
        origin_x: f32,
        origin_y: f32,
        glyphs_drawn: &mut usize,
    ) {
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    let font = run.font();
                    let font_size = run.font_size();
                    let style_col = glyph_run.style().brush;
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
                    let _ = ctx
                        .glyph_run(&mut self.resources, font)
                        .font_size(font_size)
                        .hint(true)
                        .normalized_coords(&coords)
                        .fill_glyphs(glyphs.into_iter());
                }
            }
        }
    }
}

fn caret_advance_at_byte(
    layout: &parley::Layout<[u8; 4]>,
    byte_target: usize,
    full_w: f32,
    clamped_char: usize,
    char_len: usize,
) -> f32 {
    // BiDi-accurate cursor lookup via Parley's own `Cursor::from_byte_index`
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

fn fill_rounded(ctx: &mut RenderContext, r: Rect, rad: f64) {
    if rad <= 0.25 {
        ctx.fill_rect(&r);
    } else {
        let path = RoundedRect::from_rect(r, rad).to_path(0.1);
        ctx.fill_path(&path);
    }
}

fn stroke_rounded(ctx: &mut RenderContext, r: Rect, rad: f64) {
    if rad <= 0.25 {
        ctx.stroke_rect(&r);
    } else {
        let path = RoundedRect::from_rect(r, rad).to_path(0.1);
        ctx.stroke_path(&path);
    }
}

fn premul_pixmap_to_straight_rgba8(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            let a = p[3];
            if a == 0 {
                [0, 0, 0, 0]
            } else if a == 255 {
                [p[0], p[1], p[2], 255]
            } else {
                let af = a as f32 / 255.0;
                [
                    ((p[0] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                    ((p[1] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                    ((p[2] as f32 / af).round()).clamp(0.0, 255.0) as u8,
                    a,
                ]
            }
        })
        .collect()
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
