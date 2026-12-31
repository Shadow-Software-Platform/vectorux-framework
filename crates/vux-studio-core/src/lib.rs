#![forbid(unsafe_code)]
//! `vux-studio-core` — Multi-Domain Studio Authoring Bridge, GenUI Inspector & 5-Target Exporter
//! (`VUX-SPEC-12` Phase `P2`, `R-09`).
//!
//! Tier 2/3 `std` crate bridging `vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`,
//! `vux-genui`, `vux-dsl`, and `vux-render` without touching Ring-0 `TIER0_KERNEL_CRATES`
//! or bare-metal ARMv6-M Flash budgets.

pub mod codegen_merge;
pub mod compat_bridge;
#[cfg(feature = "native_runtime")]
pub mod domain_pipeline;
#[cfg(feature = "native_runtime")]
pub mod genui_inspector;
pub mod sanitize;

pub use codegen_merge::{
    CODEGEN_SCHEMA_VERSION, CodegenReport, MergeOutcome, run_3way_codegen, three_way_merge_lines,
};
pub use compat_bridge::{
    CompatDeltaResponse, CompatDeltaStatus, process_compat_delta_json,
};
#[cfg(feature = "native_runtime")]
pub use domain_pipeline::{
    DomainExportArtifact, DomainTarget, EmbeddedExportKind, HardwareMatrixSummary,
    HardwareProfileSummary, MultiTargetExportBundle, Present3dVerificationSummary,
    export_all_5_targets, export_desktop_target, export_embedded_targets, export_present3d_target,
    export_viz3d_target, export_web_target, simulate_all_13_hardware_profiles,
    verify_present3d_graph,
};
#[cfg(feature = "native_runtime")]
pub use genui_inspector::{
    AguiTimelineEntry, GenUiComponentSummary, GenUiGateInspection, GenUiInspectorSession,
    GenUiMcpExport, GenUiRepairOutcome, GenUiSurfaceTreeSummary,
};
pub use sanitize::{
    SanitizeError, escape_c_comment, escape_c_string_literal, escape_js_string, escape_xml_attr,
    escape_xml_text, sanitize_c_identifier, validate_identifier,
};
