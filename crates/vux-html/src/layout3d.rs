//! Right-handed `+Y UP` 3D volumetric Flow / Flex / Grid / Inline-Block layout engine,
//! deterministic Z-stratification allocator, `O(log R)` Fenwick tree for virtualized tables,
//! and ISO-8601 proleptic Gregorian calendar & 53-week math (`VUX-SPEC-03` §3.4.1).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{Aabb3D, Vec3, Viewport, VuxError, require_finite};

use crate::parser::{
    AlignItems, ComputedStyle3D, CssDisplay, CssVisibility, DomNodeKind, DomTree, FlexDirection,
    JustifyContent, NodeId,
};
use crate::tags::{HtmlTag, InputType};

/// Base Z plane for the root document surface.
pub const BASE_Z: f64 = 0.0;
/// Deterministic Z separation between parent and child surface layers (prevents Z-fighting).
pub const LAYER_STEP_Z: f64 = 0.5;
/// Z separation per CSS `z-index` unit.
pub const Z_INDEX_STEP: f64 = 1.0;
/// Z bias elevating vector glyphs cleanly above their hosting surface front plane.
pub const TEXT_Z_BIAS: f64 = 0.15;
/// Z bias elevating interactive controls above container backgrounds.
pub const CONTROL_Z_BIAS: f64 = 0.35;
/// Dedicated Z elevation for Top-Layer elements (`<dialog>`, `popover`).
pub const TOP_LAYER_Z_OFFSET: f64 = 100.0;

/// Maximum finite coordinate/extent magnitude emitted by the 3D layout engine (`DEF-RT-2A-01`, `DEF-RT-2A-09`).
const MAX_LAYOUT_COORD: f64 = 1.0e9;

#[inline]
fn clamp_layout_len(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, MAX_LAYOUT_COORD)
    } else if v.is_nan() || v.is_sign_negative() {
        0.0
    } else {
        MAX_LAYOUT_COORD
    }
}

#[inline]
fn clamp_layout_coord(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-MAX_LAYOUT_COORD, MAX_LAYOUT_COORD)
    } else if v.is_nan() {
        0.0
    } else if v.is_sign_negative() {
        -MAX_LAYOUT_COORD
    } else {
        MAX_LAYOUT_COORD
    }
}

#[inline]
fn safe_line_height(font_size: f64, line_height: f64, min_h: f64) -> f64 {
    let fs = clamp_layout_len(font_size);
    let lh = if line_height.is_finite() {
        line_height.clamp(0.0, 1.0e4)
    } else {
        1.25
    };
    clamp_layout_len(fs * lh).max(min_h)
}

/// Right-handed `+Y UP` 3D volumetric layout box (`VUX-SPEC-03` §3.4.1).
///
/// Coordinate invariants:
/// - `x` is the left edge; right edge is `x + width`.
/// - `y` is the bottom edge (`+Y UP`); top edge is `y + height`.
/// - `z` is the back face (`+Z` toward viewer); front face is `z + depth`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutBox3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    /// Inner content rect `[cx, cy, cw, ch]` in `+Y UP` world space.
    pub content_rect: [f64; 4],
    pub visible: bool,
}

impl Default for LayoutBox3D {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            width: 0.0,
            height: 0.0,
            depth: 0.0,
            content_rect: [0.0; 4],
            visible: false,
        }
    }
}

impl LayoutBox3D {
    /// Volumetric center of the 3D box.
    #[inline]
    pub fn center(&self) -> Vec3 {
        Vec3::new(
            self.x + 0.5 * self.width,
            self.y + 0.5 * self.height,
            self.z + 0.5 * self.depth,
        )
    }

    /// Top Y coordinate (`+Y UP`).
    #[inline]
    pub fn top(&self) -> f64 {
        self.y + self.height
    }

    /// Right X coordinate.
    #[inline]
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    /// Front Z coordinate (`+Z` toward viewer).
    #[inline]
    pub fn front_z(&self) -> f64 {
        self.z + self.depth
    }

    /// Exact 3D AABB of this layout box.
    #[inline]
    pub fn aabb(&self) -> Aabb3D {
        Aabb3D {
            min: Vec3::new(self.x, self.y, self.z),
            max: Vec3::new(
                self.x + self.width.max(0.0),
                self.y + self.height.max(0.0),
                self.z + self.depth.max(0.0),
            ),
        }
    }
}

/// Right-handed `+Y UP` flow / inline-block layout cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutCursor3D {
    pub origin_x: f64,
    pub cursor_x: f64,
    /// Current top baseline Y (decreases as lines/blocks progress downward in `+Y UP`).
    pub cursor_top_y: f64,
    pub base_z: f64,
    pub max_width: f64,
    pub current_line_height: f64,
}

impl LayoutCursor3D {
    #[inline]
    pub const fn new(origin_x: f64, top_y: f64, base_z: f64, max_width: f64) -> Self {
        Self {
            origin_x,
            cursor_x: origin_x,
            cursor_top_y: top_y,
            base_z,
            max_width,
            current_line_height: 0.0,
        }
    }

    /// Commits any pending inline line and advances `cursor_top_y` downward.
    #[inline]
    pub fn flush_line(&mut self) {
        if self.current_line_height > 0.0 {
            self.cursor_top_y -= self.current_line_height;
            self.cursor_x = self.origin_x;
            self.current_line_height = 0.0;
        }
    }

    /// Places a block box of `(w, h, depth)` with `[mt, mr, mb, ml]` margins and advances downward.
    pub fn place_block(&mut self, w: f64, h: f64, depth: f64, margin: [f64; 4]) -> (f64, f64, f64) {
        self.flush_line();
        let x = self.origin_x + margin[3];
        let top_y = self.cursor_top_y - margin[0];
        let y = top_y - h;
        self.cursor_top_y = y - margin[2];
        let _ = (w, depth);
        (x, y, self.base_z)
    }

    /// Places an inline or inline-block box, wrapping onto a new line when exceeding `max_width`.
    pub fn place_inline(
        &mut self,
        w: f64,
        h: f64,
        margin: [f64; 4],
    ) -> (f64, f64, f64) {
        let total_w = w + margin[1] + margin[3];
        if self.cursor_x > self.origin_x
            && self.max_width > 0.0
            && (self.cursor_x - self.origin_x) + total_w > self.max_width
        {
            self.flush_line();
        }
        let x = self.cursor_x + margin[3];
        let y = self.cursor_top_y - margin[0] - h;
        self.cursor_x += total_w;
        let line_h = h + margin[0] + margin[2];
        if line_h > self.current_line_height {
            self.current_line_height = line_h;
        }
        (x, y, self.base_z)
    }
}

/// Deterministic spatial Z-depth stratification allocator preventing Z-fighting across all layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZLayerAllocator {
    pub base_z: f64,
    pub layer_step: f64,
    pub z_index_step: f64,
    pub top_layer_offset: f64,
    pub top_layer_counter: u32,
}

impl Default for ZLayerAllocator {
    fn default() -> Self {
        Self {
            base_z: BASE_Z,
            layer_step: LAYER_STEP_Z,
            z_index_step: Z_INDEX_STEP,
            top_layer_offset: TOP_LAYER_Z_OFFSET,
            top_layer_counter: 0,
        }
    }
}

impl ZLayerAllocator {
    /// Computes deterministic world Z elevation:
    /// `z(depth, z_index, translate_z) = base_z + depth * layer_step + z_index * z_index_step + translate_z`.
    #[inline]
    pub fn eval_layer_z(&self, dom_depth: usize, z_index: i32, translate_z: f64) -> f64 {
        self.base_z
            + (dom_depth as f64) * self.layer_step
            + (z_index as f64) * self.z_index_step
            + translate_z
    }

    /// Computes child Z elevation relative to an explicit non-overlapping parent base Z plane.
    #[inline]
    pub fn eval_child_layer_z(&self, child_base_z: f64, z_index: i32, translate_z: f64) -> f64 {
        child_base_z + (z_index as f64) * self.z_index_step + translate_z
    }

    /// Allocates the next strictly increasing Top-Layer Z elevation for `<dialog>` / `popover`.
    #[inline]
    pub fn alloc_top_layer_z(&mut self) -> f64 {
        let z = self.top_layer_offset + (self.top_layer_counter as f64) * 2.0;
        self.top_layer_counter = self.top_layer_counter.saturating_add(1);
        z
    }
}

/// Computes 3D volumetric `+Y UP` layout boxes for every node in `dom` strictly iteratively
/// (zero recursion — survives depth-10,000 HTML documents!).
pub fn compute_layout_3d(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    viewport: Viewport,
) -> Vec<LayoutBox3D> {
    let n = dom.nodes.len();
    let mut boxes = vec![LayoutBox3D::default(); n];
    if n == 0 || viewport.is_degenerate_zero() {
        return boxes;
    }

    let vp_w = viewport.width as f64;
    let vp_h = viewport.height as f64;
    let z_alloc = ZLayerAllocator::default();

    // Iterative pre-order workstack storing (node_id, dom_depth, allocated_box)
    struct Frame {
        id: NodeId,
        depth: usize,
    }

    // Initialize root Document box to full viewport in +Y UP: x=0, y=0, top=vp_h
    boxes[dom.root.as_usize()] = LayoutBox3D {
        x: 0.0,
        y: 0.0,
        z: BASE_Z,
        width: vp_w,
        height: vp_h,
        depth: 0.5,
        content_rect: [0.0, 0.0, vp_w, vp_h],
        visible: true,
    };

    let mut stack: Vec<Frame> = Vec::with_capacity(64);
    stack.push(Frame {
        id: dom.root,
        depth: 0,
    });

    while let Some(frame) = stack.pop() {
        let Some(node) = dom.get(frame.id) else {
            continue;
        };
        let parent_box = boxes[frame.id.as_usize()];
        if !parent_box.visible {
            continue;
        }
        let parent_style = &styles[frame.id.as_usize()];
        let [cx, cy, cw, ch] = parent_box.content_rect;
        let top_y = cy + ch;
        let child_depth = frame.depth + 1;

        // Collect visible children indices in document order (ignoring inter-element
        // whitespace-only text nodes in Flex/Grid/Block/Table containers outside <pre>).
        let preserve_ws = node.html_tag() == Some(HtmlTag::Pre);
        let visible_children: Vec<NodeId> = node
            .children
            .iter()
            .copied()
            .filter(|&cid| {
                let s = &styles[cid.as_usize()];
                if s.display == CssDisplay::None {
                    return false;
                }
                if !preserve_ws
                    && matches!(
                        parent_style.display,
                        CssDisplay::Flex | CssDisplay::Grid | CssDisplay::Block | CssDisplay::Table
                    )
                    && let Some(DomNodeKind::Text(t)) = dom.get(cid).map(|n| &n.kind)
                    && t.trim().is_empty()
                {
                    return false;
                }
                true
            })
            .collect();

        if visible_children.is_empty() {
            continue;
        }

        let child_base_z = if frame.id == dom.root {
            z_alloc.eval_layer_z(child_depth, 0, 0.0)
        } else if node.html_tag() == Some(HtmlTag::Html) {
            BASE_Z + 2.0 * z_alloc.layer_step
        } else {
            parent_box.z + parent_box.depth.max(4.0) + z_alloc.layer_step + 0.5
        };

        match parent_style.display {
            CssDisplay::Flex => {
                layout_flex_children(
                    dom,
                    styles,
                    &mut boxes,
                    &visible_children,
                    parent_style,
                    [cx, cy, cw, ch],
                    child_base_z,
                    &z_alloc,
                );
            }
            CssDisplay::Grid => {
                layout_grid_children(
                    dom,
                    styles,
                    &mut boxes,
                    &visible_children,
                    parent_style,
                    [cx, cy, cw, ch],
                    child_base_z,
                    &z_alloc,
                );
            }
            _ => {
                layout_flow_children(
                    dom,
                    styles,
                    &mut boxes,
                    &visible_children,
                    [cx, top_y, cw, ch],
                    child_base_z,
                    &z_alloc,
                );
            }
        }

        // Push visible children in reverse order for deterministic pre-order descent
        for &cid in visible_children.iter().rev() {
            if boxes[cid.as_usize()].visible {
                stack.push(Frame {
                    id: cid,
                    depth: child_depth,
                });
            }
        }
    }

    boxes
}

fn intrinsic_box_size(
    dom: &DomTree,
    id: NodeId,
    style: &ComputedStyle3D,
    avail_w: f64,
    avail_h: f64,
) -> (f64, f64) {
    let Some(node) = dom.get(id) else {
        return (0.0, 0.0);
    };

    let pad_x = clamp_layout_len(
        clamp_layout_len(style.padding[1])
            + clamp_layout_len(style.padding[3])
            + 2.0 * clamp_layout_len(style.border_width),
    );
    let pad_y = clamp_layout_len(
        clamp_layout_len(style.padding[0])
            + clamp_layout_len(style.padding[2])
            + 2.0 * clamp_layout_len(style.border_width),
    );
    let line_h = safe_line_height(style.font_size, style.line_height, 8.0);
    let safe_fs = clamp_layout_len(style.font_size);

    let (mut w, mut h) = match &node.kind {
        DomNodeKind::Text(t) => {
            let trimmed = t.trim();
            if trimmed.is_empty() {
                (0.0, 0.0)
            } else {
                let est_w = clamp_layout_len((trimmed.chars().count() as f64) * safe_fs * 0.6);
                let clamped_w = if avail_w > 0.0 { est_w.min(avail_w) } else { est_w };
                let lines = if avail_w > 0.0 && est_w > avail_w {
                    ((est_w / avail_w).min(1.0e6) as usize + 1) as f64
                } else {
                    1.0
                };
                (clamped_w, clamp_layout_len(lines * line_h))
            }
        }
        DomNodeKind::Element { tag, attrs, .. } => match *tag {
            HtmlTag::Html | HtmlTag::Body => (avail_w, avail_h),
            HtmlTag::Hr => (avail_w.max(1.0), 2.0),
            HtmlTag::Br | HtmlTag::Wbr => (0.0, line_h),
            HtmlTag::Input => {
                let it = InputType::from_attr(attrs.get("type").map_or("text", String::as_str));
                match it {
                    InputType::Hidden => (0.0, 0.0),
                    InputType::Checkbox => {
                        if attrs.contains_key("switch") {
                            (44.0, 24.0)
                        } else {
                            (20.0, 20.0)
                        }
                    }
                    InputType::Radio => (20.0, 20.0),
                    InputType::Color => (48.0, 28.0),
                    InputType::Range => (160.0, 24.0),
                    InputType::Submit | InputType::Reset | InputType::Button => (96.0, 32.0),
                    InputType::Image => (64.0, 64.0),
                    _ => (180.0, 32.0),
                }
            }
            HtmlTag::Button => (104.0, 32.0),
            HtmlTag::Select => (160.0, 32.0),
            HtmlTag::Textarea => (240.0, 72.0),
            HtmlTag::Progress | HtmlTag::Meter => (160.0, 18.0),
            HtmlTag::Img | HtmlTag::Canvas | HtmlTag::Video | HtmlTag::Iframe | HtmlTag::Svg => {
                (300.0_f64.min(avail_w.max(64.0)), 150.0)
            }
            HtmlTag::Audio => (280.0_f64.min(avail_w.max(64.0)), 44.0),
            HtmlTag::Math => (160.0, 40.0),
            _ => {
                let default_w = match style.display {
                    CssDisplay::Inline | CssDisplay::InlineBlock => {
                        let txt_chars = direct_text_chars(dom, id);
                        if txt_chars > 0 {
                            clamp_layout_len((txt_chars as f64) * safe_fs * 0.6 + pad_x)
                                .min(avail_w.max(32.0))
                        } else {
                            (avail_w * 0.5).max(pad_x + 24.0).min(avail_w.max(24.0))
                        }
                    }
                    _ => {
                        let mx = clamp_layout_coord(style.margin[1])
                            + clamp_layout_coord(style.margin[3]);
                        clamp_layout_len(avail_w - mx)
                    }
                };
                let child_est = clamp_layout_len((node.children.len().max(1) as f64) * line_h);
                let default_h = clamp_layout_len(child_est + pad_y)
                    .min(clamp_layout_len(avail_h.max(line_h + pad_y)));
                (default_w, default_h)
            }
        },
        DomNodeKind::SvgElement { .. } | DomNodeKind::MathElement { .. } => (48.0, 32.0),
        DomNodeKind::Document => (avail_w, avail_h),
    };

    if let Some(pct_w) = style.size_pct[0] {
        w = clamp_layout_len((pct_w / 100.0) * avail_w);
    } else if let Some(sw) = style.size[0] {
        w = clamp_layout_len(sw);
    }
    if let Some(pct_h) = style.size_pct[1] {
        h = clamp_layout_len((pct_h / 100.0) * avail_h);
    } else if let Some(sh) = style.size[1] {
        h = clamp_layout_len(sh);
    }
    intrinsic_box_size_clamp(style, w, h, avail_w, avail_h)
}

/// Enforces CSS 2.1 §10.4 `min`/`max` clamping: applies `max` FIRST then `min` so `min` wins when `min > max`.
#[inline]
fn clamp_min_max(
    mut val: f64,
    avail: f64,
    min_px: Option<f64>,
    min_pct: Option<f64>,
    max_px: Option<f64>,
    max_pct: Option<f64>,
) -> f64 {
    if let Some(max_p) = max_pct {
        val = val.min(clamp_layout_len((max_p / 100.0) * avail));
    } else if let Some(max_v) = max_px {
        val = val.min(clamp_layout_len(max_v));
    }
    if let Some(min_p) = min_pct {
        val = val.max(clamp_layout_len((min_p / 100.0) * avail));
    } else if let Some(min_v) = min_px {
        val = val.max(clamp_layout_len(min_v));
    }
    clamp_layout_len(val)
}

fn intrinsic_box_size_clamp(style: &ComputedStyle3D, w: f64, h: f64, avail_w: f64, avail_h: f64) -> (f64, f64) {
    (
        clamp_min_max(
            w,
            avail_w,
            style.min_size[0],
            style.min_size_pct[0],
            style.max_size[0],
            style.max_size_pct[0],
        ),
        clamp_min_max(
            h,
            avail_h,
            style.min_size[1],
            style.min_size_pct[1],
            style.max_size[1],
            style.max_size_pct[1],
        ),
    )
}

fn direct_text_chars(dom: &DomTree, id: NodeId) -> usize {
    let Some(node) = dom.get(id) else {
        return 0;
    };
    let mut total = 0usize;
    for &cid in &node.children {
        if let Some(DomNodeKind::Text(t)) = dom.get(cid).map(|c| &c.kind) {
            total += t.trim().chars().count();
        }
    }
    total
}

fn make_box(
    x: f64,
    y: f64,
    z: f64,
    w: f64,
    h: f64,
    style: &ComputedStyle3D,
) -> LayoutBox3D {
    let x = clamp_layout_coord(x);
    let y = clamp_layout_coord(y);
    let z = clamp_layout_coord(z);
    let w = clamp_layout_len(w);
    let h = clamp_layout_len(h);
    let bw = clamp_layout_len(style.border_width);
    let p0 = clamp_layout_len(style.padding[0]);
    let p1 = clamp_layout_len(style.padding[1]);
    let p2 = clamp_layout_len(style.padding[2]);
    let p3 = clamp_layout_len(style.padding[3]);
    let cx = clamp_layout_coord(x + p3 + bw);
    let cy = clamp_layout_coord(y + p2 + bw);
    let cw = clamp_layout_len(w - p1 - p3 - 2.0 * bw);
    let ch = clamp_layout_len(h - p0 - p2 - 2.0 * bw);
    let depth = clamp_layout_len(style.depth.unwrap_or(style.vux_depth));
    LayoutBox3D {
        x,
        y,
        z,
        width: w,
        height: h,
        depth,
        content_rect: [cx, cy, cw, ch],
        visible: style.display != CssDisplay::None && style.visibility == CssVisibility::Visible,
    }
}

fn layout_flow_children(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    boxes: &mut [LayoutBox3D],
    children: &[NodeId],
    rect: [f64; 4], // [origin_x, top_y, avail_w, avail_h]
    child_base_z: f64,
    z_alloc: &ZLayerAllocator,
) {
    let [ox, top_y, avail_w, avail_h] = rect;
    let mut cursor = LayoutCursor3D::new(ox, top_y, child_base_z, avail_w);

    for &cid in children {
        let st = &styles[cid.as_usize()];
        let (w, h) = intrinsic_box_size(dom, cid, st, avail_w, avail_h);
        let z = z_alloc.eval_child_layer_z(child_base_z, st.z_index, st.translate_z);
        let is_inline = matches!(st.display, CssDisplay::Inline | CssDisplay::InlineBlock);

        let (x, y, _) = if is_inline {
            cursor.place_inline(w, h, st.margin)
        } else {
            cursor.place_block(w, h, st.vux_depth, st.margin)
        };

        boxes[cid.as_usize()] = make_box(x, y, z, w, h, st);
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_flex_children(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    boxes: &mut [LayoutBox3D],
    children: &[NodeId],
    parent_style: &ComputedStyle3D,
    content_rect: [f64; 4],
    child_base_z: f64,
    z_alloc: &ZLayerAllocator,
) {
    let [cx, cy, cw, ch] = content_rect;
    let top_y = cy + ch;
    let count = children.len();
    let is_row = matches!(
        parent_style.flex_dir,
        FlexDirection::Row | FlexDirection::RowReverse
    );
    let is_rev = matches!(
        parent_style.flex_dir,
        FlexDirection::RowReverse | FlexDirection::ColumnReverse
    );
    let main_gap = if is_row {
        parent_style.gap[1]
    } else {
        parent_style.gap[0]
    };
    let total_gap = main_gap * (count.saturating_sub(1) as f64);

    let container_main = if is_row { cw } else { ch };
    let container_cross = if is_row { ch } else { cw };
    let (main_ax, cross_ax) = if is_row { (0, 1) } else { (1, 0) };

    let mut mains: Vec<f64> = Vec::with_capacity(count);
    let mut crosses: Vec<f64> = Vec::with_capacity(count);
    let mut frozen: Vec<bool> = Vec::with_capacity(count);
    let mut has_explicit_main: Vec<bool> = Vec::with_capacity(count);

    for &cid in children {
        let st = &styles[cid.as_usize()];
        let (w, h) = intrinsic_box_size(dom, cid, st, cw, ch);
        let has_w = st.size[0].is_some() || st.size_pct[0].is_some();
        let has_h = st.size[1].is_some() || st.size_pct[1].is_some();
        let raw_main = if is_row {
            if has_w {
                w
            } else {
                w.min((cw - total_gap).max(0.0) / (count as f64))
            }
        } else {
            h
        };
        // Enforce min/max main constraints BEFORE computing free_space so min-width items never
        // get shrunk below their floor before `sum_main` is calculated (CSS Flexbox §9.7).
        let base_main = clamp_min_max(
            raw_main,
            container_main,
            st.min_size[main_ax],
            st.min_size_pct[main_ax],
            st.max_size[main_ax],
            st.max_size_pct[main_ax],
        );
        let cross = if is_row { h } else { w };
        mains.push(base_main);
        crosses.push(cross);
        frozen.push(st.flex_grow <= 0.0);
        has_explicit_main.push(if is_row { has_w } else { has_h });
    }

    // CSS Flexbox §9.7 iterative freeze-and-redistribute resolution:
    // - Positive free space: grow unfrozen `flex-grow > 0` items up to their max-size.
    // - Negative free space (e.g. a sibling's `min-width` exceeds equal share): shrink auto-sized
    //   (`!has_explicit_main`) items down to their min-size without crushing explicit-width siblings!
    let base_mains = mains.clone();
    let initial_sum: f64 = mains.iter().copied().sum();
    let growing = (container_main - initial_sum - total_gap) >= 0.0;
    if !growing {
        for (i, &cid) in children.iter().enumerate() {
            let st = &styles[cid.as_usize()];
            frozen[i] = has_explicit_main[i] || st.flex_shrink <= 0.0 || base_mains[i] <= 0.0;
        }
    }
    for _ in 0..count {
        let sum_main: f64 = mains.iter().copied().sum();
        let free = container_main - sum_main - total_gap;
        if growing {
            if free <= 1.0e-9 {
                break;
            }
            let active_grow: f64 = children
                .iter()
                .enumerate()
                .filter(|(i, _)| !frozen[*i])
                .map(|(_, &cid)| styles[cid.as_usize()].flex_grow.max(0.0))
                .sum();
            if active_grow <= 0.0 {
                break;
            }
            let mut any_clamped = false;
            let mut proposed: Vec<Option<f64>> = vec![None; count];
            for (i, &cid) in children.iter().enumerate() {
                if frozen[i] {
                    continue;
                }
                let st = &styles[cid.as_usize()];
                let target = mains[i] + free * (st.flex_grow / active_grow);
                let clamped = clamp_min_max(
                    target,
                    container_main,
                    st.min_size[main_ax],
                    st.min_size_pct[main_ax],
                    st.max_size[main_ax],
                    st.max_size_pct[main_ax],
                );
                if (clamped - target).abs() > 1.0e-9 {
                    mains[i] = clamped;
                    frozen[i] = true;
                    any_clamped = true;
                } else {
                    proposed[i] = Some(clamped);
                }
            }
            if !any_clamped {
                for (i, p) in proposed.into_iter().enumerate() {
                    if let Some(v) = p {
                        mains[i] = v;
                    }
                }
                break;
            }
        } else {
            let overflow = -free;
            if overflow <= 1.0e-9 {
                break;
            }
            let active_scaled_shrink: f64 = children
                .iter()
                .enumerate()
                .filter(|(i, _)| !frozen[*i])
                .map(|(i, &cid)| styles[cid.as_usize()].flex_shrink.max(0.0) * base_mains[i])
                .sum();
            if active_scaled_shrink <= 0.0 {
                break;
            }
            let mut any_clamped = false;
            let mut proposed: Vec<Option<f64>> = vec![None; count];
            for (i, &cid) in children.iter().enumerate() {
                if frozen[i] {
                    continue;
                }
                let st = &styles[cid.as_usize()];
                let weight = st.flex_shrink.max(0.0) * base_mains[i];
                let target = mains[i] - overflow * (weight / active_scaled_shrink);
                let clamped = clamp_min_max(
                    target,
                    container_main,
                    st.min_size[main_ax],
                    st.min_size_pct[main_ax],
                    st.max_size[main_ax],
                    st.max_size_pct[main_ax],
                );
                if (clamped - target).abs() > 1.0e-9 {
                    mains[i] = clamped;
                    frozen[i] = true;
                    any_clamped = true;
                } else {
                    proposed[i] = Some(clamped);
                }
            }
            if !any_clamped {
                for (i, p) in proposed.into_iter().enumerate() {
                    if let Some(v) = p {
                        mains[i] = v;
                    }
                }
                break;
            }
        }
    }

    // Compute final (main, cross) with stretch and cross-axis min/max clamping
    let mut final_sizes: Vec<(f64, f64)> = Vec::with_capacity(count);
    let mut used_main = total_gap;
    for (i, &cid) in children.iter().enumerate() {
        let st = &styles[cid.as_usize()];
        let main = mains[i];
        let mut cross = crosses[i];
        let cross_is_auto = if is_row {
            st.size[1].is_none() && st.size_pct[1].is_none()
        } else {
            st.size[0].is_none() && st.size_pct[0].is_none()
        };
        if parent_style.align_items == AlignItems::Stretch && cross_is_auto {
            cross = container_cross;
        }
        cross = clamp_min_max(
            cross,
            container_cross,
            st.min_size[cross_ax],
            st.min_size_pct[cross_ax],
            st.max_size[cross_ax],
            st.max_size_pct[cross_ax],
        );
        used_main += main;
        final_sizes.push((main, cross));
    }

    let rem = (container_main - used_main).max(0.0);
    let (mut offset, extra_step) = match parent_style.justify_content {
        JustifyContent::FlexStart => (0.0, 0.0),
        JustifyContent::FlexEnd => (rem, 0.0),
        JustifyContent::Center => (0.5 * rem, 0.0),
        JustifyContent::SpaceBetween if count > 1 => (0.0, rem / ((count - 1) as f64)),
        JustifyContent::SpaceAround if count > 0 => {
            let s = rem / (count as f64);
            (0.5 * s, s)
        }
        JustifyContent::SpaceEvenly if count > 0 => {
            let s = rem / ((count + 1) as f64);
            (s, s)
        }
        _ => (0.0, 0.0),
    };

    for idx in 0..count {
        let i = if is_rev { count - 1 - idx } else { idx };
        let cid = children[i];
        let st = &styles[cid.as_usize()];
        let (main, cross) = final_sizes[i];
        let z = z_alloc.eval_child_layer_z(child_base_z, st.z_index, st.translate_z);

        let (x, y, w, h) = if is_row {
            let x = cx + offset;
            let y = match parent_style.align_items {
                AlignItems::FlexEnd => cy,
                AlignItems::Center => cy + 0.5 * (container_cross - cross),
                _ => top_y - cross,
            };
            (x, y, main, cross)
        } else {
            let y = top_y - offset - main;
            let x = match parent_style.align_items {
                AlignItems::FlexEnd => cx + (container_cross - cross),
                AlignItems::Center => cx + 0.5 * (container_cross - cross),
                _ => cx,
            };
            (x, y, cross, main)
        };

        boxes[cid.as_usize()] = make_box(x, y, z, w, h, st);
        offset += main + main_gap + extra_step;
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_grid_children(
    dom: &DomTree,
    styles: &[ComputedStyle3D],
    boxes: &mut [LayoutBox3D],
    children: &[NodeId],
    parent_style: &ComputedStyle3D,
    content_rect: [f64; 4],
    child_base_z: f64,
    z_alloc: &ZLayerAllocator,
) {
    let [cx, cy, cw, ch] = content_rect;
    let top_y = cy + ch;
    let row_gap = parent_style.gap[0];
    let col_gap = parent_style.gap[1];

    // Resolve column track widths (positive = fixed px, negative = -fr proportional)
    let col_specs: Vec<f64> = if parent_style.grid_template_cols.is_empty() {
        vec![-1.0]
    } else {
        parent_style.grid_template_cols.clone()
    };
    let num_cols = col_specs.len().max(1);
    let total_col_gap = col_gap * (num_cols.saturating_sub(1) as f64);

    let mut fixed_sum = 0.0f64;
    let mut fr_sum = 0.0f64;
    for &spec in &col_specs {
        if spec >= 0.0 {
            fixed_sum += spec;
        } else {
            fr_sum += -spec;
        }
    }
    let avail_fr = (cw - fixed_sum - total_col_gap).max(0.0);
    let col_widths: Vec<f64> = col_specs
        .iter()
        .map(|&spec| {
            if spec >= 0.0 {
                spec
            } else if fr_sum > 0.0 {
                avail_fr * ((-spec) / fr_sum)
            } else {
                0.0
            }
        })
        .collect();

    let num_rows = children.len().div_ceil(num_cols);
    let mut row_top = top_y;

    for r in 0..num_rows {
        let explicit_row_h = parent_style
            .grid_template_rows
            .get(r)
            .copied()
            .filter(|&v| v > 0.0);
        let mut row_h = explicit_row_h.unwrap_or(0.0);

        if row_h == 0.0 {
            for (c, &col_w) in col_widths.iter().enumerate() {
                let idx = r * num_cols + c;
                if idx >= children.len() {
                    break;
                }
                let cid = children[idx];
                let (_, h) = intrinsic_box_size(dom, cid, &styles[cid.as_usize()], col_w, ch);
                if h > row_h {
                    row_h = h;
                }
            }
            if row_h <= 0.0 {
                row_h = safe_line_height(parent_style.font_size, parent_style.line_height, 20.0);
            }
        }
        // Only resolve `%` min/max-height against `row_h` when `grid-template-rows` specified
        // a definite row height; auto rows use `ch` so `%` clamping never compounds on `row_h`.
        let row_pct_avail = if explicit_row_h.is_some() { row_h } else { ch };

        let mut col_x = cx;
        for (c, &col_w) in col_widths.iter().enumerate() {
            let idx = r * num_cols + c;
            if idx >= children.len() {
                break;
            }
            let cid = children[idx];
            let st = &styles[cid.as_usize()];
            let z = z_alloc.eval_child_layer_z(child_base_z, st.z_index, st.translate_z);
            let item_w = clamp_min_max(
                col_w,
                col_w,
                st.min_size[0],
                st.min_size_pct[0],
                st.max_size[0],
                st.max_size_pct[0],
            );
            let item_h = clamp_min_max(
                row_h,
                row_pct_avail,
                st.min_size[1],
                st.min_size_pct[1],
                st.max_size[1],
                st.max_size_pct[1],
            );
            let y = row_top - item_h;
            boxes[cid.as_usize()] = make_box(col_x, y, z, item_w, item_h, st);
            col_x += col_w + col_gap;
        }

        row_top -= row_h + row_gap;
    }
}

// ============================================================================
// O(log R) Fenwick Tree for Virtualized Variable-Height Tables
// ============================================================================

/// Binary Indexed Tree (Fenwick Tree) supporting `O(log R)` point updates, prefix sums,
/// and binary-lifting `lower_bound_row(scroll_y)` for `R >= 10^3` virtualized `<table>` rows
/// (`VUX-SPEC-03` §3.4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct FenwickTree {
    bit: Vec<f64>,
    len: usize,
}

impl FenwickTree {
    /// Creates a zero-initialized Fenwick tree of `len` rows.
    pub fn new(len: usize) -> Self {
        Self {
            bit: vec![0.0; len + 1],
            len,
        }
    }

    /// Builds a Fenwick tree directly from row heights in `O(R)` time, rejecting non-finite or
    /// negative heights.
    pub fn from_heights(heights: &[f64]) -> Result<Self, VuxError> {
        let len = heights.len();
        let mut bit = vec![0.0; len + 1];
        for (i, &h) in heights.iter().enumerate() {
            require_finite(h)?;
            if h < 0.0 {
                return Err(VuxError::InvalidDimension);
            }
            let idx = i + 1;
            bit[idx] += h;
            let parent = idx + (idx & idx.wrapping_neg());
            if parent <= len {
                bit[parent] += bit[idx];
            }
        }
        Ok(Self { bit, len })
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Adds `delta` to 0-based row `idx` in `O(log R)` time (ignores OOB or non-finite delta).
    pub fn add(&mut self, idx: usize, delta: f64) {
        if idx >= self.len || !delta.is_finite() {
            return;
        }
        let mut i = idx + 1;
        while i <= self.len {
            self.bit[i] += delta;
            match i.checked_add(i & i.wrapping_neg()) {
                Some(next) => i = next,
                None => break,
            }
        }
    }

    /// Returns the inclusive prefix sum `sum_{k=0..=idx} height[k]` in `O(log R)` time.
    pub fn prefix_sum(&self, idx: usize) -> f64 {
        if self.len == 0 {
            return 0.0;
        }
        let mut i = idx.saturating_add(1).min(self.len);
        let mut acc = 0.0;
        while i > 0 {
            acc += self.bit[i];
            i -= i & i.wrapping_neg();
        }
        acc
    }

    /// Returns the exclusive prefix sum `sum_{k=0..idx} height[k]` (`y_start` of row `idx`).
    #[inline]
    pub fn prefix_sum_exclusive(&self, idx: usize) -> f64 {
        if idx == 0 {
            0.0
        } else {
            self.prefix_sum(idx - 1)
        }
    }

    /// Returns the exact individual height of 0-based row `idx`.
    #[inline]
    pub fn row_value(&self, idx: usize) -> f64 {
        if idx >= self.len {
            return 0.0;
        }
        self.prefix_sum(idx) - self.prefix_sum_exclusive(idx)
    }

    /// Sets 0-based row `idx` to `value` in `O(log R)` time.
    #[inline]
    pub fn set(&mut self, idx: usize, value: f64) {
        if idx < self.len && value.is_finite() && value >= 0.0 {
            let cur = self.row_value(idx);
            self.add(idx, value - cur);
        }
    }

    /// Total sum of all row heights in `O(log R)` time.
    #[inline]
    pub fn total_sum(&self) -> f64 {
        if self.len == 0 {
            0.0
        } else {
            self.prefix_sum(self.len - 1)
        }
    }

    /// Returns the smallest 0-based row index `r` whose bottom edge `prefix_sum(r) > scroll_y`
    /// in `O(log R)` binary-lifting steps (`len` if `scroll_y >= total_sum()`).
    pub fn lower_bound_row(&self, scroll_y: f64) -> usize {
        if self.len == 0 || !scroll_y.is_finite() {
            return 0;
        }
        if scroll_y < 0.0 {
            return 0;
        }
        // Highest power of two <= self.len (overflow-free for any `self.len`)
        let mut step = 1usize;
        while step <= self.len / 2 {
            step <<= 1;
        }
        let mut pos = 0usize; // 1-based prefix whose sum <= scroll_y
        let mut acc = 0.0f64;
        while step > 0 {
            let next = pos.saturating_add(step);
            if next <= self.len && acc + self.bit[next] <= scroll_y {
                acc += self.bit[next];
                pos = next;
            }
            step >>= 1;
        }
        pos
    }

    /// Computes the visible `[start_row, end_row_exclusive)` slice for scroll offset `scroll_y`
    /// and viewport height `viewport_h` in `O(log R)` time.
    pub fn visible_row_range(&self, scroll_y: f64, viewport_h: f64) -> (usize, usize) {
        if self.len == 0 || viewport_h <= 0.0 || !scroll_y.is_finite() || !viewport_h.is_finite() {
            return (0, 0);
        }
        let start = self.lower_bound_row(scroll_y).min(self.len);
        let bottom = scroll_y + viewport_h;
        let end_inclusive = if bottom.is_finite() {
            self.lower_bound_row(bottom)
        } else {
            self.len
        };
        let end = end_inclusive.saturating_add(1).min(self.len);
        (start, end.max(start))
    }
}

// ============================================================================
// ISO-8601 Proleptic Gregorian Calendar & 53-Week Helper (for w4_forms_inputs)
// ============================================================================

/// ISO-8601 proleptic Gregorian calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IsoDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

/// ISO-8601 week date (`YYYY-Www-D`, where `weekday` is `1` = Monday .. `7` = Sunday).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IsoWeekDate {
    pub week_year: i32,
    pub week: u8,
    pub weekday: u8,
}

/// Exact proleptic Gregorian leap-year predicate (`2000` = true, `2020` = true, `2026` = false, `2100` = false).
#[inline]
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Number of days in `(year, month)` (`1..=12`), returning `0` for invalid month.
#[inline]
pub const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Number of days in `year` (`365` or `366`).
#[inline]
pub const fn days_in_year(year: i32) -> u16 {
    if is_leap_year(year) { 366 } else { 365 }
}

/// Converts a valid proleptic Gregorian date to days since `1970-01-01` (Howard Hinnant's exact algorithm).
pub const fn civil_to_days(year: i32, month: u8, day: u8) -> Option<i64> {
    if month < 1 || month > 12 {
        return None;
    }
    let dim = days_in_month(year, month);
    if day < 1 || day > dim {
        return None;
    }
    let y = (year as i64) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let m = month as i64;
    let d = day as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    Some(era * 146_097 + doe - 719_468)
}

/// Minimum day offset representable as an `i32` Gregorian year (`i32::MIN-01-01`).
const MIN_CIVIL_DAYS: i64 = match civil_to_days(i32::MIN, 1, 1) {
    Some(d) => d,
    None => 0,
};

/// Maximum day offset representable as an `i32` Gregorian year (`i32::MAX-12-31`).
const MAX_CIVIL_DAYS: i64 = match civil_to_days(i32::MAX, 12, 31) {
    Some(d) => d,
    None => 0,
};

/// Inverse of `civil_to_days`: converts days since `1970-01-01` to exact `IsoDate`.
///
/// Clamps extreme out-of-range `i64` day counts (including `i64::MIN`/`i64::MAX`) to the
/// representable `i32` proleptic Gregorian bounds without integer overflow (`DEF-RT-2A-02`).
pub const fn days_to_civil(z: i64) -> IsoDate {
    let z_clamped = if z < MIN_CIVIL_DAYS {
        MIN_CIVIL_DAYS
    } else if z > MAX_CIVIL_DAYS {
        MAX_CIVIL_DAYS
    } else {
        z
    };
    let z = z_clamped + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = mp + if mp < 10 { 3 } else { -9 }; // [1, 12]
    let year = y + if m <= 2 { 1 } else { 0 };
    IsoDate {
        year: year as i32,
        month: m as u8,
        day: d as u8,
    }
}

/// Returns the ISO-8601 weekday (`1` = Monday .. `7` = Sunday) for a valid date.
pub const fn iso_weekday(year: i32, month: u8, day: u8) -> Option<u8> {
    let Some(z) = civil_to_days(year, month, day) else {
        return None;
    };
    Some(((z + 3).rem_euclid(7) + 1) as u8)
}

/// Returns the exact number of ISO-8601 weeks in `year` (`52` or `53`).
///
/// An ISO year has 53 weeks iff Jan 1 falls on Thursday (`4`), OR it is a leap year
/// and Jan 1 falls on Wednesday (`3`). (e.g., `2015`, `2020`, `2026` have 53 weeks).
pub const fn iso_weeks_in_year(year: i32) -> u8 {
    let Some(jan1_wd) = iso_weekday(year, 1, 1) else {
        return 52;
    };
    if jan1_wd == 4 || (is_leap_year(year) && jan1_wd == 3) {
        53
    } else {
        52
    }
}

/// Converts a calendar date into its exact ISO-8601 week date `(week_year, week, weekday)`.
///
/// Uses checked `i32` year arithmetic (`DEF-RT-2A-02`) so boundary dates such as
/// `2147483647-12-31` or `-2147483648-01-01` return `None` cleanly instead of overflowing.
pub const fn date_to_iso_week(year: i32, month: u8, day: u8) -> Option<IsoWeekDate> {
    let Some(z) = civil_to_days(year, month, day) else {
        return None;
    };
    let Some(jan1) = civil_to_days(year, 1, 1) else {
        return None;
    };
    let weekday = (z + 3).rem_euclid(7) + 1; // 1..=7
    let ordinal = z - jan1 + 1; // 1..=366
    let raw_week = (ordinal - weekday + 10) / 7;

    if raw_week < 1 {
        let Some(prev_year) = year.checked_sub(1) else {
            return None;
        };
        Some(IsoWeekDate {
            week_year: prev_year,
            week: iso_weeks_in_year(prev_year),
            weekday: weekday as u8,
        })
    } else if raw_week > (iso_weeks_in_year(year) as i64) {
        let Some(next_year) = year.checked_add(1) else {
            return None;
        };
        Some(IsoWeekDate {
            week_year: next_year,
            week: 1,
            weekday: weekday as u8,
        })
    } else {
        Some(IsoWeekDate {
            week_year: year,
            week: raw_week as u8,
            weekday: weekday as u8,
        })
    }
}

/// Returns the Monday `IsoDate` starting ISO week `(week_year, week)`.
pub const fn iso_week_to_monday(week_year: i32, week: u8) -> Option<IsoDate> {
    let max_w = iso_weeks_in_year(week_year);
    if week < 1 || week > max_w {
        return None;
    }
    let Some(jan4) = civil_to_days(week_year, 1, 4) else {
        return None;
    };
    let jan4_wd = (jan4 + 3).rem_euclid(7) + 1; // 1..=7
    let week1_mon = jan4 - (jan4_wd - 1);
    let mon_days = week1_mon + ((week as i64) - 1) * 7;
    if mon_days < MIN_CIVIL_DAYS || mon_days > MAX_CIVIL_DAYS {
        return None;
    }
    Some(days_to_civil(mon_days))
}

/// Parses an HTML `<input type="date">` value string (`YYYY-MM-DD`).
pub fn parse_iso_date(s: &str) -> Option<IsoDate> {
    let mut parts = s.trim().split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u8>().ok()?;
    let day = parts.next()?.parse::<u8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    civil_to_days(year, month, day)?;
    Some(IsoDate { year, month, day })
}

/// Parses an HTML `<input type="week">` value string (`YYYY-Www`).
pub fn parse_iso_week(s: &str) -> Option<(i32, u8)> {
    let (y_str, w_str) = s.trim().split_once("-W").or_else(|| s.trim().split_once("-w"))?;
    let year = y_str.parse::<i32>().ok()?;
    let week = w_str.parse::<u8>().ok()?;
    if week >= 1 && week <= iso_weeks_in_year(year) {
        Some((year, week))
    } else {
        None
    }
}

/// Builds a 6x7 Monday-first ISO-8601 month grid (`col 0 = Mon .. col 6 = Sun`) for `<input type="date">`.
pub fn month_calendar_grid(year: i32, month: u8) -> Option<[[Option<u8>; 7]; 6]> {
    let dim = days_in_month(year, month);
    if dim == 0 {
        return None;
    }
    let first_wd = iso_weekday(year, month, 1)?; // 1..=7
    let start_col = (first_wd - 1) as usize;
    let mut grid = [[None; 7]; 6];
    for day in 1..=dim {
        let slot = start_col + (day as usize) - 1;
        let row = slot / 7;
        let col = slot % 7;
        if row < 6 {
            grid[row][col] = Some(day);
        }
    }
    Some(grid)
}
