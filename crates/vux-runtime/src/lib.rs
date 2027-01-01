//! `vux-runtime` — Tier-1 Production Pure-Vector UI Framework (`VUX-SPEC-09` + `VUX-SPEC-10`).
//!
//! Combines VectorUX's deterministic OKLCH color/equation model with 2026 production Rust
//! infrastructure while strictly preserving the **VectorUX Law** (`DIR-01`, `DIR-05`, `DIR-07`):
//! - **Ergonomics (`VUX-SPEC-10`):** Declarative `Element` builder (`prelude::*`), OKLCH `Theme`
//!   (`Obsidian`/`Porcelain`/`HighContrast`), $O(N)$ keyed reconciler, `VuxApp` MVU/Signal runtime,
//!   scoped `KeyMap`, bidirectional `DslApp`, and headless `AppTestHarness`.
//! - **Pure-Vector Widget Library (`28+` interactive widgets, `36` analytical icons):** Every pixel,
//!   glyph, icon, scrollbar, dropdown, context menu, tooltip, chart, OKLCH color picker, IME wavy
//!   Bezier underline, and pure-vector file browser renders in `Solid` AND `Wireframe` mode with
//!   `0 B` hardware Z-buffer and lowers cleanly to Tier-0 `vux-math::RenderPrimitive`s.
//! - **Real-World Pure-Data I/O Plumbing:** OS clipboard (`arboard`), IME composition, root-jailed
//!   filesystem, atomic JSON `AppStorage`, timers, bounded worker `TaskExecutor`, pure-Rust
//!   HTTP/1.1 + SSE streaming, and AccessKit OS accessibility.

#![forbid(unsafe_code)]

pub mod a11y;
pub mod a11y_web;
pub use a11y_web as a11y_delta;
pub mod app;
pub mod bounds_tree;
pub mod bridge_tier0;
pub mod builder;
pub mod enterprise;
#[cfg(feature = "native-window")]
pub mod gpu_cache;
#[cfg(feature = "gpu-sparse-strips")]
pub mod gpu_vector;
pub mod harness;
pub mod hot_reload;
pub mod http_sse;
pub mod icons;
pub mod io;
pub mod keymap;
pub mod layout;
pub mod mobile;
pub mod motion;
pub mod reactive;
pub mod reconcile;
pub mod renderer;
pub mod scene;
pub mod slug_wgsl;
#[cfg(feature = "native-window")]
pub mod splat_gpu;
pub mod text_edit;
pub mod theme;
pub mod vector_feather;
#[cfg(feature = "native-window")]
pub mod window;

pub use a11y::{
    build_accesskit_tree_update, build_accesskit_tree_update_scaled, node_id_to_accesskit,
    splat_cluster_node_id,
};
pub use a11y_web::{
    A11yTreeDelta, A11yWebConsumer, AutocompleteHint, MAX_WEB_A11Y_NODES, WebA11yNode,
    virtual_table_row_node_id,
};
pub use app::{
    Command, CommandQueue, DslApp, DslNativeHandler, MountedApp, Signal, Subscription, ViewContext,
    VuxApp,
};
pub use bounds_tree::{
    BoundsTree, BoundsTreeStats, DrawBatch, DrawBatchKind, DrawCallItem, batch_draw_calls,
    verify_against_overlap_oracle,
};
pub use bridge_tier0::{Tier0VectorScene, lower_ui_tree_to_tier0};
pub use builder::Element;
pub use enterprise::{
    DEFAULT_OPTIMISTIC_TIMEOUT_MS, Optimistic, OptimisticRollback, PendingOptimistic,
    PermissionPolicy,
};
#[cfg(feature = "native-window")]
pub use gpu_cache::{
    PooledSplatBenchResult, ShaderManifestCache, ShaderModuleEntry, SharedOffscreenGpu,
};
#[cfg(feature = "gpu-sparse-strips")]
pub use gpu_vector::{GpuVectorBenchReceipt, GpuVectorFrame, VelloGpuSparseStripsBackend};
pub use harness::AppTestHarness;
pub use hot_reload::{DslHotReloadSession, HotReloadOutcome};
pub use http_sse::{
    HttpMethod, HttpPort, HttpRequest, HttpResponse, MockHttpClient, SseEvent, SseParser,
    StdHttpClient,
};
pub use icons::{
    IconAnimKind, IconAnimation, IconCmd, VectorIconName, animated_icon_to_bezpath, icon_commands,
    icon_to_bezpath, trim_bezpath,
};
#[cfg(all(
    feature = "native-window",
    not(any(target_os = "android", target_os = "ios"))
))]
pub use io::NativeClipboard;
pub use io::{
    AppStorage, ClipboardPort, ClockPort, CloseDecision, FileSystemPort, LocalFileSystem,
    MemoryClipboard, MemoryFileSystem, MobileClipboardBridge, SystemClock, TaskExecutor,
    TimerEntry, TimerScheduler, VirtualClock, WindowCommand,
};
pub use keymap::{
    ActionBinding, ActionDispatchResult, ActionRegistry, CursorHint, KeyBinding, KeyChord, KeyCode,
    KeyMap, Modifiers, Propagation, UiAction,
};
pub use layout::{
    ComputedLayout, LayoutRect, LayoutStats, OverlayHitAction, StructuredHit, TaffyLayoutEngine,
    UxAuditReport, UxViolation, UxViolationKind,
};
pub use mobile::{
    MobileImeState, MobileLifecycleEvent, MobilePlatform, MobileSafeAreaInsets,
    MobileSurfaceRunner, SafeAreaInsets, SoftKeyboardState, TouchGesture, TouchGestureRecognizer,
    TouchPhase, TouchPoint,
};
pub use motion::{
    AnimProperty, MotionController, NodeEasingTransition, NodeSpringDriver, RenderTransform2D,
    RuntimeSpringSpec,
};
pub use reactive::{
    FieldSignal, Memo, ReactiveGraph, SignalId, Store, SubtreeMemoCache, VersionedDep,
    next_signal_id,
};
pub use reconcile::reconcile_trees;
pub use renderer::{
    CompositorLayersFrame, RenderFrame, RenderMode, SplatViewportRect, VelloVectorRenderer,
};
pub use scene::{
    A11yProps, AlignMode, AriaLive, Direction, DslBridgeDiagnostic, FileBrowserEntry,
    GradientPaint, JustifyMode, LayoutStyle, MenuItemSpec, MenuSpec, PaintSpec, SizeLength,
    SplatAccessibilitySummary, SplatCamera, SplatClusterLandmark, SplatSourceRef, TableColumn,
    TextAlignMode, TextStyle, ToastItem, ToastLevel, TreeItem, UiEvent, UiNode, UiNodeId,
    UiNodeKind, UiTree, VectorChartKind, VectorDrawCmd, effective_table_col_widths,
    oklch_to_srgb_u8, table_visible_row_indices,
};
pub use slug_wgsl::{
    PackedSlugAtlas, SLUG_BAND_OVERLAP_EPS, SLUG_TEX_WIDTH, SlugGlyphInstance, SlugRenderOutput,
    compute_psnr_db, eval_slug_coverage_cpu, f16_bits_to_f32, f32_to_f16_bits, pack_slug_bezpath,
    pack_slug_contours, pack_slug_glyph_buffers, render_slug_reference_cpu, slug_dilate_vertex_cpu,
    slug_ortho_mvp, slug_perspective_tilted_mvp,
};
#[cfg(feature = "native-window")]
pub use slug_wgsl::{SLUG_WGSL, SlugWgpuRenderer};
#[cfg(feature = "native-window")]
pub use splat_gpu::{
    GPU_RADIX_SORT_DISPATCHES, GPU_RADIX_SORT_PASSES, GpuSplatPacked, MultiCloudRenderOutput,
    Splat4dSequence, SplatAssetCache, SplatCloudInstance, SplatDeltaEntry, SplatDeltaFrame,
    SplatGpuCompositor, WarmSplatBenchReceipt, WgpuAdapterInfo, WgpuCompositorOutput,
    WgpuSplatRenderInput, WgpuSplatRenderOutput, compose_multi_cloud_world,
    gpu_sort_dispatch_count, render_compositor_wgpu_offscreen, render_multi_cloud_wgpu_offscreen,
    render_splats_wgpu_offscreen,
};
pub use text_edit::{
    EditSnapshot, ImePreedit, MAX_UNDO_DEPTH, TextBuffer, build_ime_wavy_underline,
    byte_index_from_parley_point, byte_index_to_char, char_index_to_byte, clamp_char_boundary,
    next_char_boundary, prev_char_boundary,
};
pub use theme::{Theme, ThemeKind};
pub use vector_feather::{
    FeatherShape, MAX_FEATHER_QUAD_CURVES, VectorFeatherOutput, VectorFeatherSpec, erf_approx_f64,
    eval_feather_coverage_f64, eval_feather_shape_sdf_f64, max_channel_delta_u8,
    render_feathered_shape_cpu,
};
#[cfg(feature = "native-window")]
pub use vector_feather::{VECTOR_FEATHER_WGSL, VectorFeatherWgpuRenderer};
#[cfg(feature = "native-window")]
pub use window::{
    HeadlessGpuPresenter, NativeAppHandler, WindowConfig, run_native_window, run_vux_app,
};

/// Ergonomic single-import prelude for building pure-vector VectorUX applications in minimal LOC.
pub mod prelude {
    pub use crate::app::{
        Command, CommandQueue, DslApp, MountedApp, Signal, Subscription, ViewContext, VuxApp,
    };
    pub use crate::builder::{
        Element, accordion, badge, button, button_danger, button_ghost, button_secondary, card,
        checkbox, col, color_picker, combobox, context_menu, divider, file_browser, grid, heading,
        input, menu_bar, modal, number_input, password_input, popover, progress, radio_group, row,
        scroll_view, select, slide_to_confirm, slider, spinner, splat_viewport, split_pane, switch,
        table, tabs, text, textarea, toast_stack, tooltip, tree_view, vector_canvas, vector_chart,
        vector_icon,
    };
    pub use crate::enterprise::{
        Optimistic, OptimisticRollback, PermissionPolicy,
    };
    pub use crate::harness::AppTestHarness;
    pub use crate::hot_reload::{DslHotReloadSession, HotReloadOutcome};
    pub use crate::http_sse::{HttpMethod, HttpPort, HttpRequest, HttpResponse, SseEvent};
    pub use crate::icons::{IconAnimKind, IconAnimation, VectorIconName};
    pub use crate::io::{
        AppStorage, ClipboardPort, CloseDecision, FileSystemPort, LocalFileSystem,
        MemoryFileSystem, WindowCommand,
    };
    pub use crate::keymap::{
        ActionBinding, ActionDispatchResult, ActionRegistry, CursorHint, KeyChord, KeyCode,
        KeyMap, Modifiers, Propagation, UiAction,
    };
    pub use crate::motion::{
        AnimProperty, MotionController, NodeEasingTransition, RenderTransform2D, RuntimeSpringSpec,
    };
    pub use crate::reactive::{FieldSignal, Memo, ReactiveGraph, Store, SubtreeMemoCache};
    pub use crate::renderer::RenderMode;
    pub use crate::scene::{
        AlignMode, Direction, FileBrowserEntry, JustifyMode, MenuItemSpec, MenuSpec, SizeLength,
        TableColumn, TextAlignMode, ToastItem, ToastLevel, TreeItem, UiEvent, UiNodeKind, UiTree,
        VectorChartKind, VectorDrawCmd,
    };
    pub use crate::theme::{Theme, ThemeKind};
    #[cfg(feature = "native-window")]
    pub use crate::window::{WindowConfig, run_native_window, run_vux_app};
}
