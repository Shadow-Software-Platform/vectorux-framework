//! `vux-render` — Layer 2B Multi-Display "Vector Law" Rendering Engine.
//!
//! Proves *"If it has a display it can render vectors"* across 7 independent display backends
//! consuming the exact same analytical VectorUX Equation IR with **0 bytes of hardware Z-buffer**:
//! 1. **Class 0 (`braille_tty`)** — `#![no_std]` zero-`f64`, zero-`alloc` Unicode Braille (`U+2800..U+28FF`) & 7-bit ASCII terminal renderer (`80x24 = 5,784 B <= 8,192 B`).
//! 2. **Class 1A (`mono_1bit`)** — `#![no_std]` zero-`f64`, zero-`alloc` pure-integer Q16.16/Q30 packed 1-bit/2-bit/4-bit OLED & E-Ink framebuffer (`inner_loop_64bit_ops == 0`, `<= 2.0e6` ARMv6-M cycles/frame).
//! 3. **Class 1B (`rgb_raster` + `png_encoder`)** — Pure-Rust software RGBA8 analytical SDF + 3D perspective Phong/Lambert rasterizer + RFC 2083 PNG encoder.
//! 4. **Class 2 (`svg_path`)** — Exact resolution-independent SVG 2.0 parametric path serializer (`0` `<text>` tags; all glyphs emitted as `<path d="..."/>`).
//! 5. **Class 2 (`plotter_hpgl`)** — HPGL-2 pen plotter & XY analog oscilloscope DAC beam emitter using Front-to-Back Tier 2 BSP analytical hidden-line clipping (`0` occluded hidden lines).
//! 6. **Class 2/3 (`canvas2d_js`)** — Deterministic Browser Canvas 2D analytical curve runtime (statically proven `0` banned raster/OS-text JS tokens).
//! 7. **Class 3 (`webgl2_sdf`)** — WebGL2 `#version 300 es` analytical SDF + Lengyel/Slug banded quadratic Bézier shader runtime with CPU `f64 -> f32` camera-relative origin rebasing.
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party runtime dependencies (`core` / optional `alloc`, `vux-math`, `vux-font`, `vux-bsp`).

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod backend;
pub mod braille_tty;
pub mod dirty_rect;
pub mod mono_1bit;
pub mod perceptual;
pub mod scanline;
pub mod screen_sor;

#[cfg(feature = "alloc")]
pub mod png_encoder;

#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod canvas2d_js;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod catalog_library;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod hardware_sim;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod nre;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod plotter_hpgl;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod rgb_raster;
#[cfg(all(feature = "splat", feature = "alloc"))]
pub mod splat_render;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod studio_app;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod svg_path;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod tessellator;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod vector_foundry;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub mod webgl2_sdf;

// Unconditional `#![no_std]` zero-`f64`, zero-`alloc` exports (Class 0 & Class 1A).
pub use backend::{
    BackendId, NoStdBackend, RenderInputQ16, RenderReceipt, RenderReportQ16,
};
pub use braille_tty::{BRAILLE_MAX_FRAME_BYTES, BrailleAnsiMode, BrailleTtyBackend};
pub use dirty_rect::{
    DirtyRectI32, DirtyRectTracker, DirtyRegionList, MAX_TRACKED_PRIMS, compute_prim_aabb_q16,
    prim_style_hash_q16,
};
pub use mono_1bit::{Mono1BitBackend, MonoOutputFormat};
#[cfg(feature = "splat_q16")]
pub use mono_1bit::MAX_Q16_SUMMARY_SPLATS;
pub use perceptual::{PerceptualConfigQ16, PerceptualNodeSampleQ16, sample_node_perceptual_q16};
pub use scanline::{
    Rgb565ScanlineRenderer, ScanlineFlushSink, ScanlineRenderStats, luma_u16_to_rgb565,
    render_band_rgb565_q16, rgb8_to_rgb565,
};
pub use screen_sor::{
    BuilderMode, RuntimeTarget, ScreenDiagnosticsQ16, ScreenProjectionQ16, SpringPreset,
};

#[cfg(feature = "alloc")]
pub use backend::OwnedRenderInputQ16;
#[cfg(feature = "alloc")]
pub use png_encoder::{PNG_SIGNATURE, adler32, decode_and_verify_png, encode_rgba8_png};

// Host `f64 + alloc` exports (all 7 display backends + quantization bridge).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use backend::{
    CameraRig, DisplayBackend, RenderInput, RenderOutput, checked_subslice, collect_bsp_order,
    eval_paint_style, oklch_lerp, quantize_scene_to_q16, quantize_scene_to_q16_rebased,
    quantize_scene_to_q16_with_glyph_grid, rem_euclid_f64, validate_render_input_finite,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use canvas2d_js::{BANNED_JS_TOKENS, Canvas2dJsBackend, audit_js_banlist};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use catalog_library::{
    ARTIFACTS, ATOMICS, ArtifactDef, ArtifactPattern, AtomicDef, AtomicShapeKind,
    LIBRARY_CATALOG_SCHEMA_VERSION, TEMPLATES, THEMES, TemplateDef, ThemeDef, UI_SPECS, UiSpecDef,
    all_artifacts, all_atomics, all_templates, all_themes, all_ui_specs, apply_theme_to_graph,
    build_artifact_nodes, build_atomic_node, build_template_graph, find_artifact, find_atomic,
    find_spec, find_template, find_theme,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use hardware_sim::{
    HARDWARE_PROFILES, HARDWARE_SIM_SCHEMA_VERSION, HardwareProfile, HardwareProfileId,
    HardwareSimResult, SimInputEvent, SimInputState, all_hardware_profiles,
    export_flipper_c_source, simulate_hardware,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use nre::{
    BBox2D, DiagSeverity, LayoutDiagCode, LayoutDiagnostic, MAX_NRE_DEPTH, NreDocument, NreEngine,
    NreNode, NreNodeKind, PORTABLE_SNAPSHOT_SCHEMA, PaddingRect, PeerRenderResult,
    PortableParitySnapshot, SnapshotNode, WidthSpec, render_nre_document_with_svg_peer,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use perceptual::{
    PerceptualNodeEffect, PerceptualSceneConfig, PerceptualSceneProjection,
    apply_diffumination_to_gradient_stops, apply_diffumination_to_oklch,
    apply_diffumination_to_paint, apply_perceptual_depth_to_primitive,
    apply_perceptual_scene_to_primitives, project_screen_with_perceptual,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use plotter_hpgl::{
    HpglClipStats, PlotterHpglBackend, PlotterOutputMode, ScreenSegment2D, VisibleSegmentsOutput,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use rgb_raster::{RgbOutputFormat, RgbRasterBackend};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use screen_sor::{
    KeyframeChannel, KeyframeEasing, KeyframeSample, KeyframeTrack, LayoutRule,
    NodeStateOverride, ProjectionResult, SCREEN_ARIA_SCHEMA_VERSION, SCREEN_SOR_SCHEMA_VERSION,
    SCREEN_SOR_SCHEMA_VERSION_V1, ScreenAriaNode, ScreenAriaTree, ScreenNode, ScreenStateDef,
    ScreenTextSpec, SnapBlockBinding, SnapBlockOp, SnapBlockPortKind, SpringBinding,
    StateMachineSpec, StateTransition, TargetDiagnostics, VectorFieldSpec, ViewModelValue,
    ViewModelVar, VuxScreenGraph, compute_primitive_aabb, fractional_index_between,
    fractional_index_for_ordinal, migrate_sor_v1_to_v2, preset_app_inspector,
    preset_cinematic_pulse, preset_gaming_mech_hud, preset_physical_gauge, project_screen,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use studio_app::{
    HIT_KIND_BUTTON, HIT_KIND_PANEL, HIT_KIND_SLIDER, STUDIO_SCENE_COUNT, StudioFrameOutput,
    StudioState, UiHitZone, WIDGET_BTN_FLATTEN, WIDGET_BTN_RESET, WIDGET_FONT_0, WIDGET_FONT_1,
    WIDGET_FONT_2, WIDGET_FONT_3, WIDGET_MODE_0, WIDGET_MODE_1, WIDGET_MODE_2, WIDGET_NONE,
    WIDGET_PANEL_LEFT, WIDGET_PANEL_RIGHT, WIDGET_SCENE_0, WIDGET_SCENE_1, WIDGET_SCENE_2,
    WIDGET_SCENE_3, WIDGET_SCENE_4, WIDGET_SHADER_0, WIDGET_SHADER_1, WIDGET_SHADER_2,
    WIDGET_SHADER_3, WIDGET_SHADER_4, WIDGET_SL_EXPLODE, WIDGET_SL_STIEFEL, WIDGET_SL_TESS,
    WIDGET_SL_WIRE_W, WIDGET_SL_ZOOM, WIDGET_TOG_ALLTRIS, WIDGET_TOG_ARIA, WIDGET_TOG_BSP,
    WIDGET_TOG_FLATTEN, WIDGET_TOG_ORBIT, compute_ui_layout, studio_key_down, studio_pointer_down,
    studio_pointer_move, studio_pointer_up, studio_render_frame, studio_render_frame_with_html,
    studio_wheel,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use svg_path::SvgPathBackend;
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use tessellator::{
    LAYER_BSP_ACCENT, LAYER_GLYPH, LAYER_SCENE_ACCENT, LAYER_SCENE_ANODIZED, LAYER_SCENE_SOLID,
    LAYER_UI_PANEL, LAYER_UI_WIDGET, LiveHtmlSceneInput, SHADER_PRESET_COUNT, Scene3DTessellator,
    ShaderPreset, TESS_FRAGMENT_SHADER_300_ES, TESS_VERTEX_SHADER_300_ES, TessRenderMode,
    TriBuffer, VERTEX_STRIDE_F32, ear_clip_polygon_2d, emit_circle_2d, emit_line_2d,
    emit_rounded_rect_2d, emit_rounded_rect_bordered_2d, emit_vux_font_text_2d, emit_web_shadow_2d,
    mat4_ortho_world_col_major, measure_vux_font_text_2d, oklch_deg_to_lin_f32,
    tessellate_bezier_ribbon, tessellate_bsp_plane, tessellate_capsule, tessellate_cylinder,
    tessellate_extruded_rounded_rect, tessellate_live_html_scene, tessellate_sphere,
    tessellate_superquadric, tessellate_torus, tessellate_vux_font_mode2_glyph_3d,
    triangulate_closed_contours_2d,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use vector_foundry::{
    CachedGlyphMesh, GlyphMeshCache, UnitGlyphTri, VECTOR_FONT_COUNT, VectorFontMaster,
    build_closed_band_outline, build_closed_glyph_mesh,
};
#[cfg(all(feature = "f64", feature = "alloc"))]
pub use webgl2_sdf::{
    RebasedCameraF32, RebasedPrimitiveF32, RebasedScenePayload, RebasedSlugGlyphF32,
    WEBGL2_FRAGMENT_SHADER_300_ES, WEBGL2_VERTEX_SHADER_300_ES, Webgl2OutputFormat,
    Webgl2SdfBackend,
};
#[cfg(all(feature = "splat", feature = "alloc"))]
pub use splat_render::{
    DEFAULT_WIREFRAME_BUDGET, EWA_LOW_PASS_EPS, ProjectedSplatItem, SplatRenderInput,
    camera_rig_to_camera3d, clamp_data_cylinder_color, eval_splat_sh_linear_rgb,
    map_density_to_data_cylinder, project_and_sort_splats, render_splats_canvas2d,
    render_splats_hpgl, render_splats_rgb_raster, render_splats_rgb_raster_with_format,
    render_splats_rgba8, render_splats_svg, render_splats_webgl2, validate_splat_render_input,
};
#[cfg(all(feature = "splat", feature = "alloc"))]
pub use webgl2_sdf::{
    RebasedSplatF32, RebasedSplatScenePayload, WEBGL2_SPLAT_FRAGMENT_SHADER_300_ES,
    WEBGL2_SPLAT_VERTEX_SHADER_300_ES,
};
