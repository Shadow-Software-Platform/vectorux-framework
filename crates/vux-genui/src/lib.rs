//! `vux-genui` — VectorUX v2.0 Verified GenUI Protocol Crate (`VUX-SPEC-09` ADR-21, `EPIC-V2-06`).
//!
//! Combines the 2026 GenUI protocol triad with VectorUX's unique **Pre-Render Equation
//! Verification Gate**:
//! - [`a2ui`]: Google **A2UI v1.0** declarative surface/component catalog + JSON-Pointer data model
//!   binding lowered into `vux_runtime::UiTree`.
//! - [`agui`]: CopilotKit **AG-UI** streaming event engine (`RUN_STARTED`, `STATE_SNAPSHOT`,
//!   RFC 6902 `STATE_DELTA` JSON-Patch, `CUSTOM` A2UI payloads, `TOOL_CALL_*`, `RUN_FINISHED`)
//!   with partial-stream tolerant chunk framing.
//! - [`mcp_apps`]: **MCP Apps (`ext-apps`)** `ui://` resource descriptors & strict Draft 2020-12
//!   JSON Schema constrained-decoding exporter.
//! - [`gate`]: **Pre-Render Equation Verification Gate** — audits every LLM-generated surface via
//!   Taffy + Parley layout & WCAG 2.1/2.2 contrast/touch-target/overlap equations BEFORE pixels are
//!   committed, emitting machine-readable LLM repair prompts on rejection!

#![forbid(unsafe_code)]

pub mod a2ui;
pub mod agui;
pub mod gate;
pub mod mcp_apps;
pub mod streaming;

pub use a2ui::{
    A2UI_LEGACY_VUX_MIME, A2UI_OFFICIAL_MIME, A2aCapabilityHandshake, A2uiAccessibilityOverride,
    A2uiCallArg, A2uiCallExpr, A2uiCatalogKind, A2uiCheckRule, A2uiComponent, A2uiEnvelope,
    A2uiError, A2uiMessage, A2uiSplat2D, A2uiSplat3D, A2uiSplatCamera, A2uiSurface,
    A2uiSurfaceRegistry, A2uiTableColumn, A2uiTextValue, A2uiTheme, A2uiTreeItem,
    A2uiV1WireMessage, A2uiV1WireOp, ALLOWED_A2UI_CALL_FUNCTIONS, MAX_A2UI_SELECT_OPTIONS,
    MAX_A2UI_TABLE_COLUMNS, MAX_A2UI_TABLE_ROWS, MAX_A2UI_TABS, MAX_A2UI_TREE_ITEMS,
    MAX_CALL_RECURSION_DEPTH, MAX_CHECKS_PER_COMPONENT, MAX_CLASS3_SPLATS, MAX_CLASS3_VRAM_BYTES,
    MAX_INLINE_A2UI_SPLATS, STANDARD_CATALOG_IDS, parse_a2ui_wire_or_envelope,
    resolve_json_pointer, to_a2ui_v1_wire,
};
pub use agui::{
    AguiChatMessage, AguiError, AguiEvent, AguiInterruptPayload, AguiResumeEnvelope,
    AguiRunOutcome, AguiRunState, AguiSessionTransaction, AguiStreamSession, AguiTransactionError,
    JsonPatchOp, MAX_MESSAGES_SNAPSHOT, MAX_TOOL_RESULT_BYTES, apply_json_patch,
};
pub use gate::{
    GenUiRepairDirective, GenUiRepairFeedback, GenUiVerificationGate, VerificationGateFailure,
    VerificationGateResult, VerifiedSurfaceReceipt, VerifiedUiSurface,
};
pub use mcp_apps::{
    MCP_APPS_PROTOCOL_VERSION, McpAppToolDescriptor, McpAppUiCapabilities, McpAppUiResource,
    McpAppsBridge, McpDisplayMode, McpSandboxCsp, McpToolUiMeta, McpUiInitializeResult,
    McpViewStateSnapshot, export_a2ui_json_schema, export_a2ui_v1_wire_json_schema,
    mcp_resource_for_surface,
};
pub use streaming::{
    CompactStreamParser, CompactVuxGenUiCodec, SpecStreamDecoder, SpecStreamEvent,
    auto_close_partial_json,
};
