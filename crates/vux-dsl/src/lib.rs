//! `vux-dsl` — Comprehensive VectorUX UX-Oriented DSL, Compiler, Real-Time jQuery/Unity
//! Entity Runtime, Non-Blocking Correlation-ID Event System, Global Viewport Navigation FSM,
//! 5-Tier Hierarchical Scoped Contexts, Headless Equation-Based Testing VM, VSCode-Grade
//! IntelliSense Engine & Pure-Vector WebGL2 Live IDE (`VUX-SPEC-08`, `ADR-18`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `extern crate alloc;` and `#![forbid(unsafe_code)]`.
//! - Strictly zero third-party runtime dependencies (`core`/`alloc` + workspace crates only).
//! - 100.0% cross-ISA bit-exact SHA-256 parity across `x86_64` and zero-import `wasm32-unknown-unknown`.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(any(test, feature = "std"))]
extern crate std;

pub mod ast;
pub mod ast_patch;
pub mod compiler;
pub mod diagnostics;
pub mod editor;
pub mod events;
pub mod intellisense;
pub mod lexer;
pub mod navigation;
pub mod parser;
pub mod query;
pub mod runtime;
pub mod scope;
pub mod studio_ide;
pub mod vm;

pub use ast::{
    ActionStmt, BinOp, ComponentDecl, ContextDecl, ContextMenuItemDef, DslDocument, DslEvalEnv,
    DslValue, EventHandlerDef, Expr, ImportDecl, JourneyDecl, MAX_EXPR_DEPTH, NavTransitionDef,
    NavigationDecl, NodeDecl, PropAssign, SaltCell, ScopeLevel, ScreenDecl, SourceNodeId,
    SourceOrigin, TestStep, ThemeDecl, TokensDecl, UnOp, ViewportDecl, evaluate_dsl_expr,
    interpolate_dsl_template, parse_hex_color,
};
pub use ast_patch::{AstEditOp, apply_ast_edit, plan_ast_edit, screen_has_ast_node};
pub use compiler::{
    CompiledDslBundle, CompiledScreen, EntityBlueprint, KNOWN_NODE_PROPS, MAX_COMPONENT_DEPTH,
    MAX_DSL_IMPORT_DEPTH, MAX_DSL_IMPORT_FILES, ResolvedTheme, compile_dsl, compile_dsl_with_imports,
    compile_dsl_with_mode, compute_node_rect_2d, normalize_import_path, parse_svg_path_d,
};
pub use diagnostics::{
    DslDiagCode, DslDiagnostic, DslSeverity, Span, SuggestedFix, TextEdit,
    apply_all_suggested_fixes, apply_suggested_fix, byte_offset_to_line_col, levenshtein_ci,
    line_col_to_byte_offset, push_json_escaped, suggest_closest,
};
pub use editor::{
    DSL_PRESET_COUNT, DslEditorSession, KEY_ARROW_DOWN, KEY_ARROW_LEFT, KEY_ARROW_RIGHT,
    KEY_ARROW_UP, KEY_BACKSPACE, KEY_CTRL_DOT, KEY_CTRL_SPACE, KEY_CTRL_Y, KEY_CTRL_Z, KEY_DELETE,
    KEY_END, KEY_ENTER, KEY_ESCAPE, KEY_HOME, KEY_TAB, PRESET_3D_SPATIAL_SPLAT,
    PRESET_LCARS_BRIDGE, PRESET_MISSION_DASHBOARD, PRESET_QUICKFIX_LAB, PRESET_REACTIVE_WIZARD,
    PRESET_SALT_COMPONENTS, PRESET_TACTICAL_HUD, dsl_preset_badge, dsl_preset_name,
    dsl_preset_source, format_dsl_source,
};
pub use events::{
    CorrelationId, CorrelationStatus, CorrelationTicket, DeliveryRecord, EventBus, EventEnvelope,
    EventKind, LegacyBlockingBridge, MAX_EVENT_LOG, MAX_EVENT_QUEUE, PendingEnvelope,
    PropagationPhase,
};
pub use intellisense::{
    CompletionItem, CompletionKind, CompletionResult, HoverDoc, ParamDoc, SignatureHelp,
    complete_dsl, expand_snippet, hover_at, score_fuzzy, signature_help,
};
pub use lexer::{
    CONSTRUCT_KEYWORDS, HighlightKind, HighlightSpan, LexOutput, TOP_KEYWORDS, Token, TokenKind,
    VM_STEP_KEYWORDS, lex_dsl,
};
pub use navigation::{
    AvailableNavigation, BreadcrumbItem, GlobalNavigationFsm, MAX_NAV_HISTORY,
    NavigationEnrichment, NavigationGraphAudit, NavigationOutcome, ViewportConfig, ViewportPointer,
};
pub use parser::{MAX_PARSE_DEPTH, ParseOutput, is_builtin_construct, parse_dsl};
pub use query::{MAX_SELECTOR_DEPTH, QuerySet, match_selector};
pub use runtime::{
    CallbackActions, Entity, HostActionCallback, MAX_PUMP_ITERATIONS, NativeEventCallback,
    RuntimeWorld, attach_field_to_entity, translate_primitive_geom,
};
pub use scope::{
    ResolvedContextMenuItem, ScopeBinding, ScopeKey, ScopePath, ScopeProvenance, ScopeStore,
};
pub use studio_ide::{
    DslIdeFrame, IDE_HIT_AC_ITEM_BASE, IDE_HIT_BREADCRUMB_BASE, IDE_HIT_CTX_ITEM_BASE,
    IDE_HIT_EDITOR_AREA, IDE_HIT_MOBILE_PANE_CODE, IDE_HIT_MOBILE_PANE_PREVIEW,
    IDE_HIT_MOBILE_PANE_SPLIT, IDE_HIT_MODE_SOLID, IDE_HIT_MODE_WIRE, IDE_HIT_MODE_XRAY,
    IDE_HIT_OPEN_AC, IDE_HIT_PRESET_BASE, IDE_HIT_PREVIEW_AREA, IDE_HIT_QUICKFIX_BASE,
    IDE_HIT_RUN_VM, IdeLayout, IdeSnapshotContext, WB_HIT_MODE_BASE, WB_HIT_PANE_BASE,
    WB_HIT_RENDER_BASE, WorkbenchFrameOutput, WorkbenchRenderInput, build_ide_snapshot_json,
    handle_ide_pointer_down, preview_stage_transform, render_dsl_ide_frame, render_workbench_frame,
    serialize_ide_vm_json,
};
pub use vm::{
    VectorUxTestVm, VmCaseReport, VmStepReport, VmSuiteReport, bytes_hex, finalize_suite_report,
};

/// Canonical cross-ISA determinism workload exercising ALL 6 pillars of `VUX-SPEC-08`
/// (`x86_64 -O0/-O3` == `wasm32-unknown-unknown` 100.0% SHA-256 parity!).
pub fn run_dsl_cross_isa_digest() -> [u8; 32] {
    use alloc::collections::BTreeMap;
    use vux_math::{OklchColor, Sha256Hasher};

    let mut h = Sha256Hasher::new();
    h.update(b"vux-dsl-cross-isa/1.0");

    // 1. Compile canonical multi-paradigm preset
    let bundle = compile_dsl(PRESET_MISSION_DASHBOARD);
    h.update(&bundle.bundle_sha256);

    // 2. Real-time jQuery + Unity entity manipulation
    let mut world = RuntimeWorld::from_bundle(bundle.clone());
    world
        .select("#btn_detail")
        .translate(4.0, 2.0, 1.0)
        .add_class("highlighted")
        .set_fill(OklchColor::new(0.60, 0.19, 4.35, 1.0));
    h.update(&world.state_sha256());

    // 3. Non-blocking correlation-ID legacy blocking envelope (out-of-order resolution!)
    let t1 = world.submit_legacy_blocking_request("fetch.a", None, BTreeMap::new(), 10);
    let t2 = world.submit_legacy_blocking_request("fetch.b", None, BTreeMap::new(), 10);
    let mut p2 = BTreeMap::new();
    p2.insert(alloc::string::String::from("val"), DslValue::Number(2.0));
    let mut p1 = BTreeMap::new();
    p1.insert(alloc::string::String::from("val"), DslValue::Number(1.0));
    world.send_correlated_response(t2.correlation_id.clone(), true, p2, 1);
    world.send_correlated_response(t1.correlation_id.clone(), true, p1, 3);
    let r2 = world.await_legacy_blocking(&t2, 0.016);
    let r1 = world.await_legacy_blocking(&t1, 0.016);
    h.update(&[u8::from(matches!(r2, CorrelationStatus::Completed { ok: true, .. }))]);
    h.update(&[u8::from(matches!(r1, CorrelationStatus::Completed { ok: true, .. }))]);
    h.update(&world.events.internal_blocking_stalls.to_le_bytes());

    // 4. Headless Equation Testing VM suite execution
    let vm_report = VectorUxTestVm::run_bundle_suites(&bundle);
    h.update(&vm_report.suite_sha256);

    // 5. VSCode-grade IntelliSense + QuickFix + Pure-Vector IDE frame
    let ac = complete_dsl("screen s { but", 14);
    if let Some(top) = ac.items.first() {
        h.update(top.label.as_bytes());
    }
    let fix_bundle = compile_dsl(PRESET_QUICKFIX_LAB);
    let (fixed_src, fixed_n) = apply_all_suggested_fixes(PRESET_QUICKFIX_LAB, &fix_bundle.diagnostics);
    h.update(&(fixed_n as u32).to_le_bytes());
    h.update(&compile_dsl(&fixed_src).bundle_sha256);

    let session = DslEditorSession::new_preset(0);
    let ide_frame = render_dsl_ide_frame(&session, 1280.0, 720.0, 0, 0.0);
    h.update(&ide_frame.frame_sha256);

    h.finalize()
}
