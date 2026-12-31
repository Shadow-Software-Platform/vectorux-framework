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
pub mod app;
pub mod bridge_tier0;
pub mod builder;
pub mod enterprise;
pub mod harness;
pub mod http_sse;
pub mod icons;
pub mod io;
pub mod keymap;
pub mod layout;
pub mod motion;
pub mod reconcile;
pub mod renderer;
pub mod scene;
#[cfg(feature = "native-window")]
pub mod splat_gpu;
pub mod text_edit;
pub mod theme;
#[cfg(feature = "native-window")]
pub mod window;

pub use a11y::{
    build_accesskit_tree_update, build_accesskit_tree_update_scaled, node_id_to_accesskit,
    splat_cluster_node_id,
};
pub use app::{
    Command, CommandQueue, DslApp, DslNativeHandler, MountedApp, Signal, Subscription, ViewContext,
    VuxApp,
};
pub use bridge_tier0::{Tier0VectorScene, lower_ui_tree_to_tier0};
pub use builder::Element;
pub use enterprise::{
    DEFAULT_OPTIMISTIC_TIMEOUT_MS, Optimistic, OptimisticRollback, PendingOptimistic,
    PermissionPolicy,
};
pub use harness::AppTestHarness;
pub use http_sse::{
    HttpMethod, HttpPort, HttpRequest, HttpResponse, MockHttpClient, SseEvent, SseParser,
    StdHttpClient,
};
pub use icons::{
    IconAnimKind, IconAnimation, IconCmd, VectorIconName, animated_icon_to_bezpath, icon_commands,
    icon_to_bezpath, trim_bezpath,
};
#[cfg(feature = "native-window")]
pub use io::NativeClipboard;
pub use io::{
    AppStorage, ClipboardPort, ClockPort, CloseDecision, FileSystemPort, LocalFileSystem,
    MemoryClipboard, MemoryFileSystem, SystemClock, TaskExecutor, TimerEntry, TimerScheduler,
    VirtualClock, WindowCommand,
};
pub use keymap::{CursorHint, KeyBinding, KeyChord, KeyCode, KeyMap, Modifiers};
pub use layout::{
    ComputedLayout, LayoutRect, LayoutStats, OverlayHitAction, StructuredHit, TaffyLayoutEngine,
    UxAuditReport, UxViolation, UxViolationKind,
};
pub use motion::{
    AnimProperty, MotionController, NodeEasingTransition, NodeSpringDriver, RenderTransform2D,
    RuntimeSpringSpec,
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
#[cfg(feature = "native-window")]
pub use splat_gpu::{
    GPU_RADIX_SORT_DISPATCHES, GPU_RADIX_SORT_PASSES, GpuSplatPacked, SplatAssetCache,
    SplatGpuCompositor, WarmSplatBenchReceipt, WgpuAdapterInfo, WgpuCompositorOutput,
    WgpuSplatRenderInput, WgpuSplatRenderOutput, gpu_sort_dispatch_count,
    render_compositor_wgpu_offscreen, render_splats_wgpu_offscreen,
};
pub use text_edit::{
    EditSnapshot, ImePreedit, MAX_UNDO_DEPTH, TextBuffer, build_ime_wavy_underline,
    byte_index_from_parley_point, byte_index_to_char, char_index_to_byte, clamp_char_boundary,
    next_char_boundary, prev_char_boundary,
};
pub use theme::{Theme, ThemeKind};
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
    pub use crate::http_sse::{HttpMethod, HttpPort, HttpRequest, HttpResponse, SseEvent};
    pub use crate::icons::{IconAnimKind, IconAnimation, VectorIconName};
    pub use crate::io::{
        AppStorage, ClipboardPort, CloseDecision, FileSystemPort, LocalFileSystem,
        MemoryFileSystem, WindowCommand,
    };
    pub use crate::keymap::{CursorHint, KeyChord, KeyCode, KeyMap, Modifiers};
    pub use crate::motion::{
        AnimProperty, MotionController, NodeEasingTransition, RenderTransform2D, RuntimeSpringSpec,
    };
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
