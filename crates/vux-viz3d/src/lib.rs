//! `vux-viz3d` — Domain 2: Native Pure-Vector 3D Visualization (`VUX-SPEC-11`, R3.2).
//!
//! Realizes 3D mathematical graphing, high-volume multidimensional big-data visualization
//! (`VUXB` + `bfos_prune_dp` + `StiefelFrame` + `SplatViewport`), and live 3D application
//! telemetry (`StreamingRingBuffer` + `IntervalHierarchySpan` + OKLCH health topology)
//! strictly atop `vux-semantic`, `vux-runtime`, `vux-math`, `vux-bsp`, and `vux-render`
//! with `#![forbid(unsafe_code)]`, `0` external dependencies, and `0 B` hardware Z-buffer.

#![forbid(unsafe_code)]

pub mod app;
pub mod bigdata;
pub mod math_plot;
pub mod telemetry;

pub use app::{Viz3dApp, Viz3dMode, Viz3dMsg};
pub use bigdata::{BigDataChartKind, BigDataPipeline};
pub use math_plot::{
    MathPlotConfig, MathPlotDiagnostics, MathPlotKind, MathPlotOutput, SurfaceFormula,
    VectorFieldPreset, build_explicit_surface_scene, build_helix3_curve,
    build_implicit_sdf_contours, build_math_plot_scene, build_parametric_curves_series,
    build_vector_field_series, catmull_rom_canonical, eval_blended_sdf_field,
    eval_surface_height, nurbs_canonical_ctrl, sample_custom_surface_guarded,
};
pub use telemetry::{AlertSeverity, TelemetrySample, TelemetryServiceNode, TelemetryStreamModel};
