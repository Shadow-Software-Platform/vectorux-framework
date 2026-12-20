//! `vux-semantic` — Reusable Domain-Agnostic Semantic Abstraction Layers (`VUX-SPEC-11`, R2).
//!
//! Decouples UI semantics (responsive track layout, constraint forms & multi-step wizards,
//! analytical data visualization, multidimensional spatial navigation & UX primitives,
//! cinematic camera choreography, and pre-render verification gates) from domain realizations.
//!
//! Architectural guarantees:
//! - `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies in `Cargo.toml` (workspace path crates only).
//! - IEEE 754-2019 finite-input checks and signed-zero normalization (`-0.0 -> +0.0`).
//! - `0 B` hardware Z-buffer and `K-P-4` reduced-motion compliance.

#![forbid(unsafe_code)]

pub mod cinematics;
pub mod dataviz;
pub mod error;
pub mod forms;
pub mod gate;
pub mod layout;
pub mod navigation;

pub use cinematics::{
    CameraKeyframe, CameraPose3D, CameraTrajectory, CameraTrajectoryKind, ChoreographyClock,
    PerceptualFocusRig, TransitionTimeline, interpolate_up_shortest_arc,
};
pub use dataviz::{
    Analytical3DScene, CameraBasis, ColorRamp, DataSeriesSpec, IntervalHierarchySpan,
    LodCulledDataset, ScaleMapping, StreamingRingBuffer, lower_to_splat_viewport, oklch_to_rgba,
    project_scene_to_vector_canvas,
};
pub use error::{
    SemDiagCode, SemError, norm_zero_f32, norm_zero_f64, require_finite_f32, require_finite_f64,
};
pub use forms::{
    FieldRuntimeState, FieldSpec, FieldValue, FormModel, PatternSpec, SemanticFieldKind,
    TransitionGuard, ValidationRule, ValidityState, WizardCheckpoint, WizardFsm, WizardStepSpec,
    WizardStepStatus, WizardTransition, lower_form_to_element,
};
pub use gate::{
    SemanticGateReport, SemanticGateViolation, verify_semantic_dataviz,
    verify_semantic_focus_trap, verify_semantic_form, verify_semantic_grid,
    verify_semantic_motion, verify_semantic_navigation,
};
pub use layout::{
    BreakpointSpec, BreakpointTier, ContainerMaxWidth, GridItemSpec, GridSpec, GridTrackRect,
    ResponsiveValue, lower_grid_to_element, solve_responsive_grid,
};
pub use navigation::{
    CommandItem, CommandRegistry, EdgeKind, FocusTrapFrame, FocusTrapStack, Loadable,
    NavigationEdge, NavigatorState, SemanticCoord, SpatialGraph, SpatialNode, SpatialNodeId,
    SpatialReachabilityReport, UndoStack,
};
