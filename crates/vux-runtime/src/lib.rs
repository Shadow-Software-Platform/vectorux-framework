//! `vux-runtime` — Tier-1 Production Native UI Runtime (`VUX-SPEC-09` ADR-20).
//!
//! Combines VectorUX's deterministic OKLCH color/equation model with 2026 production Rust
//! infrastructure:
//! - **Layout:** `taffy` 0.16 CSS Flexbox & CSS Grid with bottom-up `parley` text measurement.
//! - **Typography:** `parley` 0.14 (HarfRust/OpenType GSUB/GPOS, system `.ttf`/`.otf` fonts,
//!   Arabic contextual joining, full CJK, Emoji, UAX #9 BiDi, UAX #14 line wrapping).
//! - **Rendering:** `vello_cpu` 0.4 SIMD + multithreaded 2D vector renderer (shadows, gradients,
//!   rounded rects, clips, glyph runs, strict Z-layer modal occlusion) + compressed PNG export.
//! - **Accessibility:** `accesskit` 0.25 (+ `accesskit_winit` 0.34 live Windows UIA / macOS
//!   NSAccessibility / Linux AT-SPI bridge).
//! - **Native Windowing:** `winit` 0.30 + `wgpu` 30 cross-platform GPU presentation.

#![forbid(unsafe_code)]

pub mod a11y;
pub mod layout;
pub mod renderer;
pub mod scene;
#[cfg(feature = "native-window")]
pub mod splat_gpu;
#[cfg(feature = "native-window")]
pub mod window;

pub use a11y::{
    build_accesskit_tree_update, build_accesskit_tree_update_scaled, node_id_to_accesskit,
    splat_cluster_node_id,
};
pub use layout::{
    ComputedLayout, LayoutRect, TaffyLayoutEngine, UxAuditReport, UxViolation, UxViolationKind,
};
pub use renderer::{
    CompositorLayersFrame, RenderFrame, SplatViewportRect, VelloVectorRenderer,
};
pub use scene::{
    A11yProps, AlignMode, Direction, GradientPaint, JustifyMode, LayoutStyle, PaintSpec,
    SizeLength, SplatAccessibilitySummary, SplatCamera, SplatClusterLandmark, SplatSourceRef,
    TextAlignMode, TextStyle, UiEvent, UiNode, UiNodeId, UiNodeKind, UiTree, oklch_to_srgb_u8,
};
#[cfg(feature = "native-window")]
pub use splat_gpu::{
    GPU_RADIX_SORT_DISPATCHES, GPU_RADIX_SORT_PASSES, GpuSplatPacked, SplatAssetCache,
    SplatGpuCompositor, WgpuAdapterInfo, WgpuCompositorOutput, WgpuSplatRenderInput,
    WgpuSplatRenderOutput, gpu_sort_dispatch_count, render_compositor_wgpu_offscreen,
    render_splats_wgpu_offscreen,
};
#[cfg(feature = "native-window")]
pub use window::{NativeAppHandler, WindowConfig, run_native_window};
