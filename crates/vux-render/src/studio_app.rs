//! Pure-Rust Zero-HTML/CSS Interactive 3D VectorUX Studio Engine (`DIR-05`, `ADR-11`).
//!
//! Runs identically on `x86_64` (native tests/parity) and `wasm32-unknown-unknown` (zero-import
//! browser WebGL2 demo & `vux serve` live HTML compiler):
//! - Computes live 16D Sylvester-Hadamard `StiefelFrame::from_pca` + Padé(13) `evolve_geodesic`,
//!   `RenderBsp3D::build_static`, and Scene 05 live compiled `vux-html` 3D BSP scenes directly in
//!   `#![no_std]` Rust.
//! - Supports 5 procedural GLSL 300 es shaders (`01 PBR ANISO`, `02 HOLO GLASS`, `03 CYBER CRT`,
//!   `04 TOON CAD`, `05 WEB UI`), 4 closed-outline manifold vector font masters (`vector_foundry`),
//!   and `2D FLATTEN UI` maximum-performance mode (`0` sort ops, `-83%` slab faces).
//! - Emits 100% of both the active scene AND the interactive UI (navbar, docks, rounded cards,
//!   soft vector drop shadows, buttons, sliders, toggles, audit telemetry, and closed-outline
//!   typography) as packed 18-float (`72 B`) WebGL2 barycentric vertices with **0-byte Z-buffer**.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use vux_bsp::{RenderBsp3D, StiefelFrame};
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PI, PaintStyle, PrimitiveGeom, RationalConicArc3,
    RenderPrimitive, Sha256Hasher, Transform3D, Vec2, Vec3, abs_f64, cos_f64,
    sin_cos_f64, sin_f64, sqrt_f64, tan_f64, wcag_contrast_ratio,
};

use crate::backend::NoStdBackend;
use crate::braille_tty::BrailleTtyBackend;
use crate::mono_1bit::Mono1BitBackend;
use crate::plotter_hpgl::PlotterHpglBackend;
use crate::screen_sor::{
    BuilderMode, LayoutRule, ProjectionResult, RuntimeTarget, ScreenNode, ScreenTextSpec,
    SnapBlockBinding, SnapBlockOp, SpringPreset, TargetDiagnostics, VuxScreenGraph,
    compute_primitive_aabb, preset_app_inspector, preset_cinematic_pulse, preset_gaming_mech_hud,
    preset_physical_gauge, project_screen,
};
use crate::tessellator::{
    LAYER_BSP_ACCENT, LAYER_GLYPH, LAYER_SCENE_ACCENT, LAYER_SCENE_ANODIZED, LAYER_SCENE_SOLID,
    LAYER_UI_PANEL, LAYER_UI_WIDGET, LiveHtmlSceneInput, SHADER_PRESET_COUNT, Scene3DTessellator,
    ShaderPreset, TessRenderMode, TriBuffer, emit_circle_2d, emit_line_2d, emit_rounded_rect_2d,
    emit_rounded_rect_bordered_2d, emit_stage_box_pub, emit_stage_quad_pub,
    emit_vux_font_text_2d, mat4_look_at_col_major, mat4_mul_col_major, mat4_ortho_2d_col_major,
    mat4_ortho_world_col_major, mat4_perspective_col_major, measure_vux_font_text_2d,
    oklch_deg_to_lin_f32,
    tessellate_braille_tty_preview, tessellate_bsp_plane,
    tessellate_capsule, tessellate_color_slice_2d, tessellate_cylinder,
    tessellate_extruded_rounded_rect, tessellate_live_html_scene,
    tessellate_mono_1bit_oled_preview, tessellate_plotter_hpgl_preview,
    tessellate_quad_panel_slab_3d, tessellate_rational_arc_3d, tessellate_sphere,
    tessellate_superquadric, tessellate_torus, tessellate_vux_font_mode2_glyph_3d,
    triangulate_closed_contours_2d,
};
use crate::vector_foundry::{GlyphMeshCache, VECTOR_FONT_COUNT, VectorFontMaster, build_closed_band_outline};

/// Total number of studio scenes (`0..7`, including Scene 05 `LIVE HTML -> 3D`, Scene 06 `SCREEN BUILDER`, and Scene 07 `LUMINA 3DGS`).
pub const STUDIO_SCENE_COUNT: u32 = 7;

/// Packed `f32` stride per projected 3D Gaussian Splat emitted into `StudioFrameOutput.splats`.
/// Layout: `[ndcX, ndcY, e1x, e1y, e2x, e2y, r, g, b, a, kind, phase, depthNorm, bokehRatio]`.
pub const STUDIO_SPLAT_STRIDE_F32: usize = 14;

/// Maximum projected 3D Gaussian Splats per Studio frame (`2048 * 14 * 4 = 114 KiB`).
pub const MAX_STUDIO_SPLATS: usize = 2048;

/// Canonical UI widget IDs exposed deterministically in hit-zone tables.
pub const WIDGET_NONE: u32 = 0;
pub const WIDGET_MODE_0: u32 = 1;
pub const WIDGET_MODE_1: u32 = 2;
pub const WIDGET_MODE_2: u32 = 3;
pub const WIDGET_SCENE_0: u32 = 4;
pub const WIDGET_SCENE_1: u32 = 5;
pub const WIDGET_SCENE_2: u32 = 6;
pub const WIDGET_SCENE_3: u32 = 7;
pub const WIDGET_TOG_ALLTRIS: u32 = 8;
pub const WIDGET_TOG_BSP: u32 = 9;
pub const WIDGET_TOG_ORBIT: u32 = 10;
pub const WIDGET_SL_TESS: u32 = 11;
pub const WIDGET_SL_ZOOM: u32 = 12;
pub const WIDGET_SL_STIEFEL: u32 = 13;
pub const WIDGET_SL_WIRE_W: u32 = 14;
pub const WIDGET_BTN_RESET: u32 = 15;
pub const WIDGET_SCENE_4: u32 = 16;
pub const WIDGET_BTN_FLATTEN: u32 = 17;
pub const WIDGET_TOG_FLATTEN: u32 = 18;
pub const WIDGET_FONT_0: u32 = 19;
pub const WIDGET_FONT_1: u32 = 20;
pub const WIDGET_FONT_2: u32 = 21;
pub const WIDGET_FONT_3: u32 = 22;
pub const WIDGET_SHADER_0: u32 = 23;
pub const WIDGET_SHADER_1: u32 = 24;
pub const WIDGET_SHADER_2: u32 = 25;
pub const WIDGET_SHADER_3: u32 = 26;
pub const WIDGET_SHADER_4: u32 = 27;
pub const WIDGET_SL_EXPLODE: u32 = 28;
pub const WIDGET_TOG_ARIA: u32 = 29;
pub const WIDGET_SCENE_5: u32 = 30;
pub const WIDGET_BUILDER_PLAY: u32 = 31;
pub const WIDGET_BUILDER_CRAFT: u32 = 32;
pub const WIDGET_BUILDER_ENG: u32 = 33;
pub const WIDGET_PRESET_0: u32 = 34;
pub const WIDGET_PRESET_1: u32 = 35;
pub const WIDGET_PRESET_2: u32 = 36;
pub const WIDGET_PRESET_3: u32 = 37;
pub const WIDGET_STAMP_0: u32 = 38;
pub const WIDGET_STAMP_1: u32 = 39;
pub const WIDGET_STAMP_2: u32 = 40;
pub const WIDGET_STAMP_3: u32 = 41;
pub const WIDGET_STAMP_4: u32 = 42;
pub const WIDGET_STAMP_5: u32 = 43;
pub const WIDGET_SNAP_0: u32 = 44;
pub const WIDGET_SNAP_1: u32 = 45;
pub const WIDGET_SNAP_2: u32 = 46;
pub const WIDGET_SNAP_3: u32 = 47;
pub const WIDGET_SNAP_4: u32 = 48;
pub const WIDGET_SNAP_5: u32 = 49;
pub const WIDGET_SWATCH_0: u32 = 50;
pub const WIDGET_SWATCH_1: u32 = 51;
pub const WIDGET_SWATCH_2: u32 = 52;
pub const WIDGET_SWATCH_3: u32 = 53;
pub const WIDGET_SWATCH_4: u32 = 54;
pub const WIDGET_SWATCH_5: u32 = 55;
pub const WIDGET_TARGET_0: u32 = 56;
pub const WIDGET_TARGET_1: u32 = 57;
pub const WIDGET_TARGET_2: u32 = 58;
pub const WIDGET_TARGET_3: u32 = 59;
pub const WIDGET_TARGET_4: u32 = 60;
pub const WIDGET_TARGET_5: u32 = 61;
pub const WIDGET_LAYOUT_0: u32 = 62;
pub const WIDGET_LAYOUT_1: u32 = 63;
pub const WIDGET_LAYOUT_2: u32 = 64;
pub const WIDGET_STATE_FLIP: u32 = 65;
pub const WIDGET_EXPORT_VUX: u32 = 66;
pub const WIDGET_NODE_0: u32 = 67;
pub const WIDGET_NODE_1: u32 = 68;
pub const WIDGET_NODE_2: u32 = 69;
pub const WIDGET_NODE_3: u32 = 70;
pub const WIDGET_NODE_4: u32 = 71;
pub const WIDGET_NODE_5: u32 = 72;
pub const WIDGET_NEXT_TARGET: u32 = 73;
pub const WIDGET_CANVAS_HANDLE_MOVE: u32 = 80;
pub const WIDGET_CANVAS_HANDLE_RESIZE: u32 = 81;
pub const WIDGET_MOBILE_SCENES: u32 = 82;
pub const WIDGET_MOBILE_INSPECT: u32 = 83;
pub const WIDGET_MOBILE_CLOSE: u32 = 84;
pub const WIDGET_SCENE_6: u32 = 85;
pub const WIDGET_CAM_ISO: u32 = 86;
pub const WIDGET_CAM_TOP: u32 = 87;
pub const WIDGET_CAM_FRONT: u32 = 88;
pub const WIDGET_CAM_RIGHT: u32 = 89;
pub const WIDGET_TOG_SPLATS: u32 = 90;
pub const WIDGET_TOG_GRID: u32 = 91;
pub const WIDGET_BTN_HALATION: u32 = 92;
pub const WIDGET_PANEL_LEFT: u32 = 100;
pub const WIDGET_PANEL_RIGHT: u32 = 101;

/// Hit-zone kind (`0 = panel`, `1 = button`, `2 = slider`, `10..12 = builder modes`).
pub const HIT_KIND_PANEL: u32 = 0;
pub const HIT_KIND_BUTTON: u32 = 1;
pub const HIT_KIND_SLIDER: u32 = 2;
pub const HIT_KIND_BUILDER_PLAY: u32 = 10;
pub const HIT_KIND_BUILDER_CRAFT: u32 = 11;
pub const HIT_KIND_BUILDER_ENGINEER: u32 = 12;

/// Deterministic UTF-8 label for any studio widget ID (exposed to WASM hit-zone table).
pub fn widget_label(id: u32) -> &'static str {
    match id {
        WIDGET_MODE_0 => "mode_solid",
        WIDGET_MODE_1 => "mode_occluded",
        WIDGET_MODE_2 => "mode_xray",
        WIDGET_SCENE_0 => "scene_01_sdf",
        WIDGET_SCENE_1 => "scene_02_stiefel",
        WIDGET_SCENE_2 => "scene_03_font",
        WIDGET_SCENE_3 => "scene_04_occlusion",
        WIDGET_SCENE_4 => "scene_05_live_html",
        WIDGET_SCENE_5 => "scene_06_screen_builder",
        WIDGET_TOG_ALLTRIS => "toggle_all_tris",
        WIDGET_TOG_BSP => "toggle_bsp_planes",
        WIDGET_TOG_ORBIT => "toggle_auto_orbit",
        WIDGET_SL_TESS => "slider_tessellation",
        WIDGET_SL_ZOOM => "slider_zoom",
        WIDGET_SL_STIEFEL => "slider_stiefel",
        WIDGET_SL_WIRE_W => "slider_wire_width",
        WIDGET_BTN_RESET => "reset_camera",
        WIDGET_BTN_FLATTEN | WIDGET_TOG_FLATTEN => "toggle_flatten_2d",
        WIDGET_FONT_0 => "font_neo_geometric",
        WIDGET_FONT_1 => "font_eurostile",
        WIDGET_FONT_2 => "font_didone_serif",
        WIDGET_FONT_3 => "font_tech_mono",
        WIDGET_SHADER_0 => "shader_pbr_aniso",
        WIDGET_SHADER_1 => "shader_holo_glass",
        WIDGET_SHADER_2 => "shader_cyber_crt",
        WIDGET_SHADER_3 => "shader_toon_cad",
        WIDGET_SHADER_4 => "shader_web_ui",
        WIDGET_SL_EXPLODE => "slider_z_explode",
        WIDGET_TOG_ARIA => "toggle_aria_bounds",
        WIDGET_BUILDER_PLAY => "Play",
        WIDGET_BUILDER_CRAFT => "Craft",
        WIDGET_BUILDER_ENG => "Engineer",
        WIDGET_PRESET_0 => "app-inspector",
        WIDGET_PRESET_1 => "mech-hud",
        WIDGET_PRESET_2 => "cinema-pulse",
        WIDGET_PRESET_3 => "physical-gauge",
        WIDGET_STAMP_0 => "stamp_box",
        WIDGET_STAMP_1 => "stamp_pill",
        WIDGET_STAMP_2 => "stamp_sphere",
        WIDGET_STAMP_3 => "stamp_torus",
        WIDGET_STAMP_4 => "stamp_gauge",
        WIDGET_STAMP_5 => "stamp_label",
        WIDGET_SNAP_0 => "snap_melt_glue",
        WIDGET_SNAP_1 => "snap_stack_row",
        WIDGET_SNAP_2 => "snap_stack_col",
        WIDGET_SNAP_3 => "snap_bounce_spring",
        WIDGET_SNAP_4 => "snap_swirl_field",
        WIDGET_SNAP_5 => "snap_state_flip",
        WIDGET_SWATCH_0 => "oklch_swatch_0",
        WIDGET_SWATCH_1 => "oklch_swatch_1",
        WIDGET_SWATCH_2 => "oklch_swatch_2",
        WIDGET_SWATCH_3 => "oklch_swatch_3",
        WIDGET_SWATCH_4 => "oklch_swatch_4",
        WIDGET_SWATCH_5 => "oklch_swatch_5",
        WIDGET_TARGET_0 => "target_app_ui",
        WIDGET_TARGET_1 => "target_gaming_hud",
        WIDGET_TARGET_2 => "target_cinematic",
        WIDGET_TARGET_3 => "target_physical_oled",
        WIDGET_TARGET_4 => "target_physical_braille",
        WIDGET_TARGET_5 => "target_physical_plotter",
        WIDGET_LAYOUT_0 => "layout_fixed",
        WIDGET_LAYOUT_1 => "layout_hug",
        WIDGET_LAYOUT_2 => "layout_fill",
        WIDGET_STATE_FLIP => "state_flip",
        WIDGET_EXPORT_VUX => "export_vux_sor",
        WIDGET_NODE_0 => "node_0",
        WIDGET_NODE_1 => "node_1",
        WIDGET_NODE_2 => "node_2",
        WIDGET_NODE_3 => "node_3",
        WIDGET_NODE_4 => "node_4",
        WIDGET_NODE_5 => "node_5",
        WIDGET_NEXT_TARGET => "next_preview_target",
        WIDGET_CANVAS_HANDLE_MOVE => "canvas_handle_move",
        WIDGET_CANVAS_HANDLE_RESIZE => "canvas_handle_resize",
        WIDGET_MOBILE_SCENES => "mobile_drawer_scenes",
        WIDGET_MOBILE_INSPECT => "mobile_drawer_inspect",
        WIDGET_MOBILE_CLOSE => "mobile_drawer_close",
        WIDGET_SCENE_6 => "scene_07_lumina_3dgs",
        WIDGET_CAM_ISO => "cam_iso",
        WIDGET_CAM_TOP => "cam_top",
        WIDGET_CAM_FRONT => "cam_front",
        WIDGET_CAM_RIGHT => "cam_right",
        WIDGET_TOG_SPLATS => "toggle_splats",
        WIDGET_TOG_GRID => "toggle_cad_grid",
        WIDGET_BTN_HALATION => "toggle_halation",
        WIDGET_PANEL_LEFT => "panel_left_dock",
        WIDGET_PANEL_RIGHT => "panel_right_dock",
        _ => "widget",
    }
}

/// Canonical CLI slug for preset index `0..=3`.
pub fn preset_slug(idx: u32) -> &'static str {
    match idx {
        0 => "app-inspector",
        1 => "mech-hud",
        2 => "cinema-pulse",
        3 => "physical-gauge",
        _ => "custom",
    }
}

/// Maps `0..=5` to `RuntimeTarget`.
pub const fn runtime_target_from_u32(idx: u32) -> RuntimeTarget {
    match idx % 6 {
        0 => RuntimeTarget::AppUi,
        1 => RuntimeTarget::GamingHud,
        2 => RuntimeTarget::Cinematic,
        3 => RuntimeTarget::PhysicalOled,
        4 => RuntimeTarget::PhysicalBraille,
        _ => RuntimeTarget::PhysicalPlotter,
    }
}

/// Maps `0..=2` to `BuilderMode`.
pub const fn builder_mode_from_u32(idx: u32) -> BuilderMode {
    match idx % 3 {
        0 => BuilderMode::Play,
        1 => BuilderMode::Craft,
        _ => BuilderMode::Engineer,
    }
}

/// Pure-analytical 2D UI hit rectangle (screen pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiHitZone {
    pub id: u32,
    pub kind: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub track_x: f32,
    pub track_w: f32,
    pub min_v: f32,
    pub max_v: f32,
}

#[inline]
fn clamp_finite_f32(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if v.is_finite() {
        v.clamp(min_v, max_v)
    } else {
        fallback.clamp(min_v, max_v)
    }
}

#[inline]
fn clamp_finite_f64(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    if v.is_finite() {
        v.clamp(min_v, max_v)
    } else {
        fallback.clamp(min_v, max_v)
    }
}

/// Compact serializable state of the VectorUX 3D Studio (fits cleanly in `[u32; 40]` atomics!).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StudioState {
    pub render_mode: u32,
    pub scene_index: u32,
    pub shader_preset: u32,
    pub font_style: u32,
    pub flatten_2d: bool,
    pub wire_all_tris: bool,
    pub show_bsp_planes: bool,
    pub show_aria: bool,
    pub auto_orbit: bool,
    pub tess_level: u32,
    pub zoom: f32,
    pub stiefel_t: f32,
    pub z_explode: f32,
    pub wire_width: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub anim_time: f32,
    pub fps: f32,
    pub frame_count: u32,
    pub hover_id: u32,
    pub focused_id: u32,
    pub active_slider: u32,
    pub dragging_orbit: bool,
    pub last_mx: f32,
    pub last_my: f32,
    pub depth_bits: u32,
    pub wasm_imports: u32,
    pub live_html_rev: u32,
    pub live_dom_nodes: u32,
    pub live_aria_nodes: u32,
    pub last_scene_tris: u32,
    pub last_ui_tris: u32,
    pub last_opaque_tris: u32,
    pub last_trans_tris: u32,
    pub last_glyph_tris: u32,
    pub last_bsp_depth: u32,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub builder_mode: u32,
    pub preview_target: u32,
    pub active_preset: u32,
    pub selected_node_id: u32,
    pub active_state_id: u8,
    pub active_swatch: u8,
    pub active_stamp: u8,
    pub active_snap: u8,
    pub active_layout: u8,
    pub builder_active: bool,
    pub mobile_drawer: u8,
    pub show_splats: bool,
    pub show_grid: bool,
    pub halation_on: bool,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            render_mode: 0,
            scene_index: 0,
            shader_preset: ShaderPreset::PbrAniso as u32,
            font_style: 0,
            flatten_2d: false,
            wire_all_tris: false,
            show_bsp_planes: false,
            show_aria: false,
            auto_orbit: true,
            tess_level: 2,
            zoom: 1.0,
            stiefel_t: 0.45,
            z_explode: 1.0,
            wire_width: 1.25,
            yaw: 0.56,
            pitch: 0.30,
            anim_time: 0.0,
            fps: 60.0,
            frame_count: 0,
            hover_id: WIDGET_NONE,
            focused_id: WIDGET_NONE,
            active_slider: WIDGET_NONE,
            dragging_orbit: false,
            last_mx: 0.0,
            last_my: 0.0,
            depth_bits: 0,
            wasm_imports: 0,
            live_html_rev: 1,
            live_dom_nodes: 0,
            live_aria_nodes: 0,
            last_scene_tris: 0,
            last_ui_tris: 0,
            last_opaque_tris: 0,
            last_trans_tris: 0,
            last_glyph_tris: 0,
            last_bsp_depth: 0,
            viewport_w: 1280.0,
            viewport_h: 720.0,
            builder_mode: 0,
            preview_target: 0,
            active_preset: 0,
            selected_node_id: 1,
            active_state_id: 0,
            active_swatch: 0,
            active_stamp: 0,
            active_snap: 0,
            active_layout: 0,
            builder_active: false,
            mobile_drawer: 0,
            show_splats: false,
            show_grid: true,
            halation_on: true,
        }
    }
}

impl StudioState {
    /// Packs `StudioState` deterministically into 40 `u32` words (zero `unsafe`, atomic-friendly).
    pub fn to_words(&self) -> [u32; 40] {
        let packed_builder = (self.builder_mode.min(2) & 0x3)
            | ((self.preview_target.min(5) & 0x7) << 2)
            | ((self.active_preset & 0xF) << 5)
            | (((self.active_state_id as u32) & 0xF) << 9)
            | (((self.active_swatch as u32) & 0x7) << 13)
            | (((self.active_stamp as u32) & 0x7) << 16)
            | (((self.active_snap as u32) & 0x7) << 19)
            | (((self.active_layout as u32) & 0x3) << 22)
            | (u32::from(self.builder_active) << 24)
            | (((self.mobile_drawer as u32).min(2) & 0x3) << 25)
            | (u32::from(self.show_splats) << 27)
            | (u32::from(self.show_grid) << 28)
            | (u32::from(self.halation_on) << 29)
            | (1u32 << 30)
            | (1u32 << 31);
        [
            self.render_mode,
            self.scene_index,
            u32::from(self.wire_all_tris),
            u32::from(self.show_bsp_planes),
            u32::from(self.auto_orbit),
            self.tess_level,
            self.zoom.to_bits(),
            self.stiefel_t.to_bits(),
            self.wire_width.to_bits(),
            self.yaw.to_bits(),
            self.pitch.to_bits(),
            self.anim_time.to_bits(),
            self.fps.to_bits(),
            self.frame_count,
            (self.hover_id & 0xFFFF) | ((self.focused_id & 0xFFFF) << 16),
            self.active_slider,
            u32::from(self.dragging_orbit),
            self.last_mx.to_bits(),
            self.last_my.to_bits(),
            self.depth_bits,
            self.wasm_imports,
            self.last_scene_tris,
            self.last_ui_tris,
            self.last_opaque_tris,
            self.last_trans_tris,
            self.last_glyph_tris,
            self.last_bsp_depth,
            self.viewport_w.to_bits(),
            self.viewport_h.to_bits(),
            self.shader_preset,
            self.font_style,
            u32::from(self.flatten_2d),
            self.z_explode.to_bits(),
            u32::from(self.show_aria),
            self.live_html_rev,
            self.live_dom_nodes,
            self.live_aria_nodes,
            packed_builder,
            self.selected_node_id,
            0x5655_5832, // Magic "VUX2" initialized sentinel
        ]
    }

    /// Unpacks `StudioState` from 40 `u32` words (returns `Default` if uninitialized).
    pub fn from_words(w: &[u32; 40]) -> Self {
        if w[39] != 0x5655_5832 {
            return Self::default();
        }
        let pb = w[37];
        let has_pb = (pb & (1u32 << 31)) != 0;
        let scene_index = w[1] % STUDIO_SCENE_COUNT;
        Self {
            render_mode: w[0] % 3,
            scene_index,
            wire_all_tris: w[2] != 0,
            show_bsp_planes: w[3] != 0,
            auto_orbit: w[4] != 0,
            tess_level: w[5].clamp(1, 4),
            zoom: clamp_finite_f32(f32::from_bits(w[6]), 0.5, 6.0, 1.0),
            stiefel_t: clamp_finite_f32(f32::from_bits(w[7]), 0.0, core::f32::consts::TAU, 0.45),
            wire_width: clamp_finite_f32(f32::from_bits(w[8]), 0.8, 2.6, 1.35),
            yaw: clamp_finite_f32(f32::from_bits(w[9]), -1000.0, 1000.0, 0.36),
            pitch: clamp_finite_f32(f32::from_bits(w[10]), -1.25, 1.25, 0.22),
            anim_time: clamp_finite_f32(f32::from_bits(w[11]), -10000.0, 10000.0, 0.0),
            fps: clamp_finite_f32(f32::from_bits(w[12]), 1.0, 240.0, 60.0),
            frame_count: w[13],
            hover_id: w[14] & 0xFFFF,
            focused_id: (w[14] >> 16) & 0xFFFF,
            active_slider: w[15],
            dragging_orbit: w[16] != 0,
            last_mx: clamp_finite_f32(f32::from_bits(w[17]), -10000.0, 10000.0, 0.0),
            last_my: clamp_finite_f32(f32::from_bits(w[18]), -10000.0, 10000.0, 0.0),
            depth_bits: w[19],
            wasm_imports: w[20],
            last_scene_tris: w[21],
            last_ui_tris: w[22],
            last_opaque_tris: w[23],
            last_trans_tris: w[24],
            last_glyph_tris: w[25],
            last_bsp_depth: w[26],
            viewport_w: clamp_finite_f32(f32::from_bits(w[27]), 320.0, 8192.0, 1280.0),
            viewport_h: clamp_finite_f32(f32::from_bits(w[28]), 240.0, 8192.0, 720.0),
            shader_preset: w[29] % SHADER_PRESET_COUNT,
            font_style: w[30] % VECTOR_FONT_COUNT,
            flatten_2d: w[31] != 0,
            z_explode: clamp_finite_f32(f32::from_bits(w[32]), 0.15, 3.0, 1.35),
            show_aria: w[33] != 0,
            live_html_rev: w[34],
            live_dom_nodes: w[35],
            live_aria_nodes: w[36],
            builder_mode: if has_pb { (pb & 0x3).min(2) } else { 0 },
            preview_target: if has_pb { ((pb >> 2) & 0x7).min(5) } else { 0 },
            active_preset: if has_pb { (pb >> 5) & 0xF } else { 0 },
            selected_node_id: if has_pb { w[38] } else { 1 },
            active_state_id: if has_pb { ((pb >> 9) & 0xF) as u8 } else { 0 },
            active_swatch: if has_pb { ((pb >> 13) & 0x7) as u8 } else { 0 },
            active_stamp: if has_pb { ((pb >> 16) & 0x7) as u8 } else { 0 },
            active_snap: if has_pb { ((pb >> 19) & 0x7) as u8 } else { 0 },
            active_layout: if has_pb { ((pb >> 22) & 0x3).min(2) as u8 } else { 0 },
            builder_active: if has_pb { ((pb >> 24) & 1) != 0 } else { scene_index == 5 },
            mobile_drawer: if has_pb { ((pb >> 25) & 0x3).min(2) as u8 } else { 0 },
            show_splats: if (pb & (1u32 << 30)) != 0 { ((pb >> 27) & 1) != 0 } else { true },
            show_grid: if (pb & (1u32 << 30)) != 0 { ((pb >> 28) & 1) != 0 } else { true },
            halation_on: if (pb & (1u32 << 30)) != 0 { ((pb >> 29) & 1) != 0 } else { true },
        }
    }
}

/// Active canvas manipulation operation in Scene 06 Visual Builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuilderDragOp {
    None,
    MoveNode(u32),
    ResizeNode(u32),
}

/// Complete mutable controller wrapping `VuxScreenGraph` SoR for `studio_app`.
#[derive(Debug, Clone)]
pub struct ScreenBuilderSession {
    pub graph: VuxScreenGraph,
    pub drag_op: BuilderDragOp,
    pub drag_last_px: [f32; 2],
    pub last_diagnostics: TargetDiagnostics,
    pub last_sor_sha256: [u8; 32],
    pub last_proj_sha256: [u8; 32],
    pub last_braille_bytes: u32,
    pub last_sor_json_bytes: u32,
    pub sor_dirty: bool,
}

impl Default for ScreenBuilderSession {
    fn default() -> Self {
        Self::from_preset(0)
    }
}

impl ScreenBuilderSession {
    /// Builds a new builder session from preset `0..=3`.
    pub fn from_preset(idx: u32) -> Self {
        let graph = match idx % 4 {
            0 => preset_app_inspector(),
            1 => preset_gaming_mech_hud(),
            2 => preset_cinematic_pulse(),
            _ => preset_physical_gauge(),
        };
        let target = match idx % 4 {
            0 => RuntimeTarget::AppUi,
            1 => RuntimeTarget::GamingHud,
            2 => RuntimeTarget::Cinematic,
            _ => RuntimeTarget::PhysicalOled,
        };
        let sor_json_bytes = graph.to_canonical_json().map(|s| s.len() as u32).unwrap_or(0);
        let sor_sha = graph.sha256().unwrap_or([0u8; 32]);
        let proj = project_screen(&graph, target, 0.0, graph.state_machine.initial_state);
        let (diag, proj_sha) = match proj {
            Ok(p) => (p.diagnostics, p.projection_sha256),
            Err(_) => (
                TargetDiagnostics {
                    dq_in_bounds: true,
                    out_of_dq_nodes: Vec::new(),
                    nyquist_worst: vux_font::NyquistStatus::FullAsciiLegible,
                    nyquist_warnings: 0,
                    braille_estimated_bytes: 5784,
                    braille_within_cap: true,
                    min_wcag_contrast: 21.0,
                    wcag_aa_failures: 0,
                    wcag_warnings: Vec::new(),
                    bsp_max_depth: 0,
                    bsp_depth_ok: true,
                    smin_samples: Vec::new(),
                    morph_samples: Vec::new(),
                },
                [0u8; 32],
            ),
        };
        let braille_bytes = diag.braille_estimated_bytes;
        Self {
            graph,
            drag_op: BuilderDragOp::None,
            drag_last_px: [0.0, 0.0],
            last_diagnostics: diag,
            last_sor_sha256: sor_sha,
            last_proj_sha256: proj_sha,
            last_braille_bytes: braille_bytes,
            last_sor_json_bytes: sor_json_bytes,
            sor_dirty: true,
        }
    }

    /// Loads preset `0..=3`, aligning `StudioState` camera/shader/target defaults.
    pub fn apply_preset(state: &mut StudioState, idx: u32) -> Self {
        let p = idx % 4;
        state.active_preset = p;
        state.builder_active = true;
        state.scene_index = 5;
        state.auto_orbit = false;
        state.active_state_id = 0;
        state.render_mode = 0;
        match p {
            0 => {
                state.preview_target = 0;
                state.flatten_2d = true;
                state.shader_preset = ShaderPreset::WebUi as u32;
                state.selected_node_id = 3;
                state.yaw = 0.0;
                state.pitch = 0.0;
                state.zoom = 1.0;
            }
            1 => {
                state.preview_target = 1;
                state.flatten_2d = false;
                state.shader_preset = ShaderPreset::PbrAniso as u32;
                state.selected_node_id = 3;
                state.yaw = 0.28;
                state.pitch = 0.16;
                state.zoom = 1.0;
            }
            2 => {
                state.preview_target = 2;
                state.flatten_2d = false;
                state.shader_preset = ShaderPreset::HoloGlass as u32;
                state.selected_node_id = 1;
                state.yaw = 0.18;
                state.pitch = 0.12;
                state.zoom = 1.0;
            }
            _ => {
                state.preview_target = 3;
                state.flatten_2d = true;
                state.shader_preset = ShaderPreset::PbrAniso as u32;
                state.selected_node_id = 1;
                state.yaw = 0.0;
                state.pitch = 0.0;
                state.zoom = 1.0;
            }
        }
        Self::from_preset(p)
    }

    /// Recomputes cached SHA-256 and `TargetDiagnostics` for `(state.preview_target, state.anim_time)`.
    pub fn refresh_diagnostics(&mut self, state: &StudioState) {
        let target = runtime_target_from_u32(state.preview_target);
        if let Ok(json) = self.graph.to_canonical_json() {
            self.last_sor_json_bytes = json.len() as u32;
        }
        if let Ok(sha) = self.graph.sha256() {
            self.last_sor_sha256 = sha;
        }
        if let Ok(proj) = project_screen(&self.graph, target, state.anim_time as f64, state.active_state_id) {
            self.last_braille_bytes = proj.diagnostics.braille_estimated_bytes;
            self.last_diagnostics = proj.diagnostics;
            self.last_proj_sha256 = proj.projection_sha256;
        }
    }

    /// Stamps a new centered primitive at canvas center `(0, 0)` (screen `(640, 360)`) and selects it.
    pub fn create_centered_stamp(&mut self, state: &mut StudioState, stamp_kind: u8) {
        let next_id = self.graph.nodes.iter().map(|n| n.id).max().unwrap_or(0).saturating_add(1);
        let sk = stamp_kind % 6;
        state.active_stamp = sk;
        let light_bg = self.graph.background.l >= 0.45;
        let fill_l = if light_bg { 0.28 } else { 0.78 };
        let hue_table = [2.6, 4.1, 1.3, 5.4, 3.3, 2.0];
        let fill = OklchColor::new(fill_l, 0.14, hue_table[sk as usize], 1.0);
        let stroke = OklchColor::new(if light_bg { 0.15 } else { 0.96 }, 0.04, hue_table[sk as usize], 1.0);
        let geom = match sk {
            0 => PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::ZERO,
                half_extents_xy: [4.2, 2.6],
                corner_radius: 0.7,
                half_depth_z: 0.35,
                bevel_radius: 0.1,
            },
            1 => PrimitiveGeom::Capsule {
                a: Vec3::new(-3.2, 0.0, 0.0),
                b: Vec3::new(3.2, 0.0, 0.0),
                radius: 1.35,
            },
            2 => PrimitiveGeom::Sphere {
                center: Vec3::ZERO,
                radius: 2.8,
            },
            3 => PrimitiveGeom::Torus {
                center: Vec3::ZERO,
                normal: Vec3::Z,
                major_r: 3.4,
                minor_r: 0.75,
            },
            4 => PrimitiveGeom::RationalArc(RationalConicArc3::new(
                Vec3::new(-4.5, -1.2, 0.0),
                Vec3::new(0.0, 4.8, 0.0),
                Vec3::new(4.5, -1.2, 0.0),
                1.0,
                core::f64::consts::FRAC_1_SQRT_2,
                1.0,
            )),
            _ => PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::ZERO,
                half_extents_xy: [5.0, 2.0],
                corner_radius: 0.6,
                half_depth_z: 0.25,
                bevel_radius: 0.1,
            },
        };
        let text = if sk == 5 {
            Some(ScreenTextSpec {
                content: format!("NODE {}", next_id),
                style: vux_font::FontStyle {
                    size_em: 1.8,
                    weight: 700,
                    ..vux_font::FontStyle::default()
                },
                color: stroke,
                offset: Vec3::new(-3.4, -0.6, 0.35),
            })
        } else {
            None
        };
        self.graph.nodes.push(ScreenNode {
            id: next_id,
            name: format!("stamp_{}", next_id),
            role: "region".to_string(),
            aria_label: format!("Stamped Primitive {}", next_id),
            focusable: true,
            tab_index: Some(next_id as i32),
            parent: None,
            layout: LayoutRule::Fixed {
                x: 0.0,
                y: 0.0,
                w: 8.4,
                h: 5.2,
                depth_z: 1.6,
            },
            geom: Some(geom),
            material: MaterialStyle {
                fill: PaintStyle::Solid(fill),
                stroke: PaintStyle::Solid(stroke),
                stroke_width: 0.35,
                bevel_radius: 0.1,
                sdf_feather: 0.05,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            transform: Transform3D::IDENTITY,
            text,
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: None,
            fractional_order: crate::screen_sor::fractional_index_for_ordinal(self.graph.nodes.len()),
        });
        state.selected_node_id = next_id;
        state.builder_active = true;
        state.scene_index = 5;
        self.sor_dirty = true;
        self.refresh_diagnostics(state);
    }

    /// Attaches a typed `SnapBlockOp` to `state.selected_node_id` and compiles via `compile_snap_blocks()`.
    pub fn apply_snap_block(&mut self, state: &mut StudioState, snap_kind: u8) {
        let sk = snap_kind % 6;
        state.active_snap = sk;
        let target_id = if self.graph.nodes.iter().any(|n| n.id == state.selected_node_id) {
            state.selected_node_id
        } else if let Some(n) = self.graph.nodes.last() {
            state.selected_node_id = n.id;
            n.id
        } else {
            return;
        };
        let geom_count = self.graph.nodes.iter().filter(|n| n.geom.is_some()).count();
        let target_has_geom = self
            .graph
            .nodes
            .iter()
            .find(|n| n.id == target_id)
            .is_some_and(|n| n.geom.is_some());
        let op = match sk {
            0 if geom_count >= 2 && target_has_geom => SnapBlockOp::MeltGlue(2.2),
            1 => SnapBlockOp::StackRow(1.2),
            2 => SnapBlockOp::StackColumn(1.2),
            3 => SnapBlockOp::BounceSpring(SpringPreset::Bouncy),
            4 if target_has_geom => SnapBlockOp::SwirlField(4.5),
            5 if !self.graph.state_machine.states.is_empty() => {
                let st_id = self.graph.state_machine.states.last().map(|s| s.id).unwrap_or(0);
                SnapBlockOp::StateFlip(st_id)
            }
            _ => SnapBlockOp::BounceSpring(SpringPreset::Bouncy),
        };
        let next_bid = self.graph.snap_blocks.iter().map(|b| b.id).max().unwrap_or(0).saturating_add(1);
        self.graph.snap_blocks.push(SnapBlockBinding {
            id: next_bid,
            target_node_id: target_id,
            port: op.required_port(),
            op,
        });
        if self.graph.compile_snap_blocks().is_err() {
            self.graph.snap_blocks.pop();
            return;
        }
        state.builder_active = true;
        state.scene_index = 5;
        self.sor_dirty = true;
        self.refresh_diagnostics(state);
    }

    /// Applies one of 6 gamut-safe OKLCH swatches to `selected_node_id`, preserving WCAG AA `>= 4.5:1`.
    pub fn apply_oklch_swatch(&mut self, state: &mut StudioState, swatch_idx: u8) {
        let idx = (swatch_idx % 6) as usize;
        state.active_swatch = idx as u8;
        let target_id = if self.graph.nodes.iter().any(|n| n.id == state.selected_node_id) {
            state.selected_node_id
        } else if let Some(n) = self.graph.nodes.first() {
            state.selected_node_id = n.id;
            n.id
        } else {
            return;
        };
        let parent_bg = self
            .graph
            .nodes
            .iter()
            .find(|n| n.id == target_id)
            .and_then(|n| n.parent)
            .and_then(|pid| self.graph.nodes.iter().find(|p| p.id == pid))
            .and_then(|p| match p.material.fill {
                PaintStyle::Solid(c) if c.a > 0.5 => Some(c),
                _ => None,
            })
            .unwrap_or(self.graph.background);
        let hues_rad = [4.36, 2.70, 1.31, 0.44, 5.15, 3.49];
        let mut l_cand = if parent_bg.l < 0.45 { 0.84 } else { 0.28 };
        let mut col = OklchColor::new(l_cand, 0.12, hues_rad[idx], 1.0);
        if wcag_contrast_ratio(col, parent_bg).unwrap_or(0.0) < 5.0 {
            l_cand = if parent_bg.l < 0.5 { 0.92 } else { 0.18 };
            col = OklchColor::new(l_cand, 0.08, hues_rad[idx], 1.0);
        }
        let ink = if col.l >= 0.55 {
            OklchColor::new(0.10, 0.02, hues_rad[idx], 1.0)
        } else {
            OklchColor::new(0.97, 0.01, hues_rad[idx], 1.0)
        };
        if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == target_id) {
            node.material.fill = PaintStyle::Solid(col);
            node.material.stroke = PaintStyle::Solid(ink);
            if let Some(ref mut txt) = node.text {
                txt.color = ink;
            }
        }
        state.builder_active = true;
        state.scene_index = 5;
        self.sor_dirty = true;
        self.refresh_diagnostics(state);
    }

    /// Applies layout rule (`0=Fixed, 1=Hug, 2=Fill`) to `selected_node_id`.
    pub fn apply_layout_rule(&mut self, state: &mut StudioState, layout_idx: u8) {
        let li = layout_idx % 3;
        state.active_layout = li;
        if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == state.selected_node_id) {
            let (ox, oy) = node.layout.origin_xy();
            let dz = node.layout.depth_z();
            node.layout = match li {
                0 => LayoutRule::Fixed {
                    x: ox,
                    y: oy,
                    w: 10.0,
                    h: 6.0,
                    depth_z: dz,
                },
                1 => LayoutRule::Hug {
                    pad_x: 1.0,
                    pad_y: 0.8,
                    depth_z: dz,
                },
                _ => LayoutRule::Fill {
                    margin: 1.0,
                    depth_z: dz,
                },
            };
            self.sor_dirty = true;
            self.refresh_diagnostics(state);
        }
    }

    /// Flips `state.active_state_id` through the SoR `state_machine.states`.
    pub fn flip_state(&mut self, state: &mut StudioState) {
        let n = self.graph.state_machine.states.len();
        if n > 0 {
            let cur_pos = self
                .graph
                .state_machine
                .states
                .iter()
                .position(|s| s.id == state.active_state_id)
                .unwrap_or(0);
            let next_pos = (cur_pos + 1) % n;
            state.active_state_id = self.graph.state_machine.states[next_pos].id;
        } else {
            state.active_state_id = u8::from(state.active_state_id == 0);
        }
        state.builder_active = true;
        state.scene_index = 5;
        self.refresh_diagnostics(state);
    }

    /// Translates or resizes `node_id` in graph coordinates with finite/D_Q-safe clamping.
    pub fn move_or_resize_node(
        &mut self,
        state: &StudioState,
        node_id: u32,
        dx_px: f32,
        dy_px: f32,
        resize: bool,
    ) {
        if !dx_px.is_finite() || !dy_px.is_finite() {
            return;
        }
        let scale = compute_graph_stage_scale(&self.graph);
        let h_px = clamp_finite_f64(state.viewport_h as f64, 240.0, 8192.0, 720.0);
        let zoom_c = clamp_finite_f64(state.zoom as f64, 0.5, 6.0, 1.0);
        let px_per_stage = if state.flatten_2d {
            h_px / (2.0 * (2.28 / zoom_c))
        } else {
            let half_h_at_z0 = (5.4 / zoom_c) * vux_math::tan_f64(PI / 8.4);
            h_px / (2.0 * half_h_at_z0.max(0.2))
        };
        let dx_g = (dx_px as f64) / (px_per_stage * scale).max(1.0);
        let dy_g = -(dy_px as f64) / (px_per_stage * scale).max(1.0);
        if !dx_g.is_finite() || !dy_g.is_finite() {
            return;
        }
        if let Some(node) = self.graph.nodes.iter_mut().find(|n| n.id == node_id) {
            if resize {
                let d_size = dx_g - dy_g * 0.5;
                if let Some(ref mut g) = node.geom {
                    match g {
                        PrimitiveGeom::ExtrudedRoundedRect {
                            half_extents_xy,
                            corner_radius,
                            half_depth_z,
                            bevel_radius,
                            ..
                        } => {
                            half_extents_xy[0] = (half_extents_xy[0] + dx_g * 0.6).clamp(1.2, 16.0);
                            half_extents_xy[1] = (half_extents_xy[1] - dy_g * 0.6).clamp(1.0, 12.0);
                            *corner_radius = corner_radius.clamp(0.0, half_extents_xy[0].min(half_extents_xy[1]));
                            *bevel_radius = bevel_radius.clamp(0.0, half_depth_z.min(*corner_radius).max(0.0));
                        }
                        PrimitiveGeom::RoundedBox {
                            half_extents,
                            radius,
                            ..
                        } => {
                            half_extents.x = (half_extents.x + dx_g * 0.6).clamp(1.0, 16.0);
                            half_extents.y = (half_extents.y - dy_g * 0.6).clamp(1.0, 12.0);
                            *radius = radius.clamp(0.0, half_extents.x.min(half_extents.y).min(half_extents.z).max(0.0));
                        }
                        PrimitiveGeom::Sphere { radius, .. } => {
                            *radius = (*radius + d_size * 0.4).clamp(0.8, 10.0);
                        }
                        PrimitiveGeom::Torus {
                            major_r,
                            minor_r,
                            ..
                        } => {
                            *major_r = (*major_r + d_size * 0.4).clamp(1.2, 11.0);
                            *minor_r = minor_r.clamp(0.05, *major_r);
                        }
                        PrimitiveGeom::Capsule { a, b, radius } => {
                            a.x = (a.x - dx_g * 0.3).clamp(-16.0, -0.5);
                            b.x = (b.x + dx_g * 0.3).clamp(0.5, 16.0);
                            *radius = (*radius - dy_g * 0.25).clamp(0.5, 6.0);
                        }
                        PrimitiveGeom::QuadPanel { corners, .. } => {
                            corners[1].x = (corners[1].x + dx_g * 0.6).clamp(-22.0, 22.0);
                            corners[2].x = (corners[2].x + dx_g * 0.6).clamp(-22.0, 22.0);
                            corners[2].y = (corners[2].y + dy_g * 0.6).clamp(-13.0, 13.0);
                            corners[3].y = (corners[3].y + dy_g * 0.6).clamp(-13.0, 13.0);
                        }
                        _ => {}
                    }
                }
            } else {
                match &mut node.layout {
                    LayoutRule::Fixed { x, y, .. }
                    | LayoutRule::StackRow { x, y, .. }
                    | LayoutRule::StackCol { x, y, .. } => {
                        *x = (*x + dx_g).clamp(-22.0, 22.0);
                        *y = (*y + dy_g).clamp(-13.0, 13.0);
                    }
                    LayoutRule::Anchor { offset_x, offset_y, .. } => {
                        *offset_x = (*offset_x + dx_g).clamp(-22.0, 22.0);
                        *offset_y = (*offset_y + dy_g).clamp(-13.0, 13.0);
                    }
                    LayoutRule::Hug { .. } | LayoutRule::Fill { .. } => {
                        let c = node.layout.depth_z();
                        node.layout = LayoutRule::Fixed {
                            x: dx_g.clamp(-22.0, 22.0),
                            y: dy_g.clamp(-13.0, 13.0),
                            w: 10.0,
                            h: 6.0,
                            depth_z: c,
                        };
                    }
                }
            }
            self.sor_dirty = true;
            self.refresh_diagnostics(state);
        }
    }
}

/// Consistent world-to-studio-stage scale keeping graph `(0, 0)` centered at stage `(0, 0)`.
#[inline]
pub fn compute_graph_stage_scale(graph: &VuxScreenGraph) -> f64 {
    let mut max_ax = 22.0_f64;
    let mut max_ay = 13.0_f64;
    for node in &graph.nodes {
        let (ox, oy) = node.layout.origin_xy();
        if let Some(g) = node.geom {
            let b = compute_primitive_aabb(g, &graph.contour_segs);
            max_ax = max_ax.max(vux_math::abs_f64(ox + b.min.x)).max(vux_math::abs_f64(ox + b.max.x));
            max_ay = max_ay.max(vux_math::abs_f64(oy + b.min.y)).max(vux_math::abs_f64(oy + b.max.y));
        } else {
            max_ax = max_ax.max(vux_math::abs_f64(ox));
            max_ay = max_ay.max(vux_math::abs_f64(oy));
        }
    }
    let sx = 2.08 / max_ax.max(12.0);
    let sy = 1.24 / max_ay.max(8.0);
    sx.min(sy).clamp(0.035, 0.14)
}

/// Complete output of one pure-Rust VectorUX Studio frame.
/// Persistent metadata for static Studio UI triangle prefix caching (`<= 16.0 ms` WebGL2 frames).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StudioUiStaticCacheMeta {
    pub valid: bool,
    pub key_sha256: [u8; 32],
    pub static_sha256: [u8; 32],
    pub static_floats: u32,
    pub static_tris: u32,
    pub static_opaque_tris: u32,
    pub static_trans_tris: u32,
    pub static_glyph_tris: u32,
}

#[derive(Clone, Copy, Debug)]
struct DynRightDockCoords {
    stiefel_ry: f64,
    non_builder_rows_ry: [f64; 4],
    cam_xyz_ry: f64,
    eng_tris_ry: f64,
}

#[inline]
const fn dyn_right_dock_coords_for(dock_y: f64) -> DynRightDockCoords {
    let ry0 = dock_y + 26.0;
    let stiefel_ry = ry0 + 32.0 * 3.0;
    let audit_row0 = ry0 + 32.0 * 5.0 + 34.0 + 26.0;
    let non_builder_rows_ry = [
        audit_row0 + 4.0 * 19.0,
        audit_row0 + 5.0 * 19.0,
        audit_row0 + 6.0 * 19.0,
        audit_row0 + 7.0 * 19.0,
    ];
    let cam_xyz_ry = audit_row0 + 12.0 * 19.0 + 10.0;
    let eng_audit_row0 = ry0 + 32.0 * 3.0 + 34.0 + 28.0 + 28.0 + 10.0;
    let eng_tris_ry = eng_audit_row0 + 10.0 * 18.0;
    DynRightDockCoords {
        stiefel_ry,
        non_builder_rows_ry,
        cam_xyz_ry,
        eng_tris_ry,
    }
}

#[derive(Clone, Copy, Debug)]
struct MobilePanelGeom {
    drawer_x: f64,
    drawer_y: f64,
    drawer_w: f64,
    drawer_h: f64,
}

#[inline]
fn mobile_panel_geom(w: f64, h: f64) -> MobilePanelGeom {
    let drawer_w = (w - 20.0).clamp(240.0, 330.0).min((w - 8.0).max(200.0));
    let drawer_x = ((w - drawer_w) * 0.5).max(4.0);
    let drawer_y = 52.0;
    let drawer_h = (h - 104.0).clamp(40.0, (h - 100.0).max(40.0));
    MobilePanelGeom {
        drawer_x,
        drawer_y,
        drawer_w,
        drawer_h,
    }
}

#[inline]
fn mobile_close_rect(g: MobilePanelGeom) -> (f64, f64, f64, f64) {
    (g.drawer_x + g.drawer_w - 36.0, g.drawer_y + 3.0, 28.0, 20.0)
}

#[inline]
fn mobile_bottom_btn_w(w: f64) -> f64 {
    ((w - 16.0 - 18.0).max(160.0)) * 0.25
}

#[allow(clippy::too_many_arguments)]
fn compute_ui_static_key_sha256(
    state: &StudioState,
    w: f64,
    h: f64,
    sort_bypassed: bool,
    in_builder: bool,
    sess_ref: Option<&ScreenBuilderSession>,
) -> [u8; 32] {
    let mut hsh = Sha256Hasher::new();
    hsh.update(&w.to_bits().to_le_bytes());
    hsh.update(&h.to_bits().to_le_bytes());
    hsh.update(&state.render_mode.to_le_bytes());
    hsh.update(&state.scene_index.to_le_bytes());
    hsh.update(&state.shader_preset.to_le_bytes());
    hsh.update(&state.font_style.to_le_bytes());
    hsh.update(&state.tess_level.to_le_bytes());
    hsh.update(&state.hover_id.to_le_bytes());
    hsh.update(&state.active_slider.to_le_bytes());
    hsh.update(&state.depth_bits.to_le_bytes());
    hsh.update(&state.wasm_imports.to_le_bytes());
    hsh.update(&state.live_html_rev.to_le_bytes());
    hsh.update(&state.live_dom_nodes.to_le_bytes());
    hsh.update(&state.live_aria_nodes.to_le_bytes());
    hsh.update(&[
        u8::from(state.flatten_2d),
        u8::from(state.wire_all_tris),
        u8::from(state.show_bsp_planes),
        u8::from(state.auto_orbit),
        u8::from(state.show_aria),
        u8::from(state.show_splats),
        u8::from(state.show_grid),
        u8::from(state.halation_on),
        u8::from(sort_bypassed),
        u8::from(in_builder),
    ]);
    hsh.update(&state.zoom.to_bits().to_le_bytes());
    hsh.update(&state.z_explode.to_bits().to_le_bytes());
    hsh.update(&state.wire_width.to_bits().to_le_bytes());
    hsh.update(&state.builder_mode.to_le_bytes());
    hsh.update(&state.preview_target.to_le_bytes());
    hsh.update(&state.active_preset.to_le_bytes());
    hsh.update(&state.selected_node_id.to_le_bytes());
    hsh.update(&[
        state.active_state_id,
        state.active_swatch,
        state.active_stamp,
        state.active_snap,
        state.active_layout,
        state.mobile_drawer,
    ]);
    if in_builder && let Some(s) = sess_ref {
        hsh.update(&s.last_sor_sha256);
        hsh.update(&s.last_sor_json_bytes.to_le_bytes());
        hsh.update(&(s.graph.nodes.len() as u64).to_le_bytes());
        hsh.update(&(s.graph.snap_blocks.len() as u64).to_le_bytes());
        hsh.update(&s.last_diagnostics.min_wcag_contrast.to_bits().to_le_bytes());
        hsh.update(&(s.last_diagnostics.wcag_aa_failures as u64).to_le_bytes());
        hsh.update(&(s.last_diagnostics.nyquist_warnings as u64).to_le_bytes());
        hsh.update(&s.last_braille_bytes.to_le_bytes());
        hsh.update(&[u8::from(s.last_diagnostics.dq_in_bounds)]);
        hsh.update(&(s.last_diagnostics.bsp_max_depth as u64).to_le_bytes());
    }
    hsh.finalize()
}

#[derive(Debug, Clone)]
pub struct StudioFrameOutput {
    pub scene: TriBuffer,
    pub ui: TriBuffer,
    pub splats: Vec<f32>,
    pub splat_count: u32,
    pub mvp_3d: [f32; 16],
    pub mvp_ui: [f32; 16],
    pub eye_3d: [f32; 3],
    pub cam_right: [f32; 3],
    pub cam_up: [f32; 3],
    pub cam_fwd: [f32; 3],
    pub tan_half: [f32; 2],
    pub hit_zones: Vec<UiHitZone>,
    pub bsp_max_depth: u32,
    pub sort_bypassed: bool,
    pub frame_sha256: [u8; 32],
    pub ui_static_floats: u32,
    pub ui_cache_hit: bool,
    pub ui_static_meta: StudioUiStaticCacheMeta,
}

#[inline]
fn hex_lin(r8: u8, g8: u8, b8: u8, a: f32) -> [f32; 4] {
    let conv = |u: u8| -> f32 {
        let s = (u as f64) / 255.0;
        let lin = if s <= 0.04045 {
            s / 12.92
        } else {
            vux_math::pow_f64((s + 0.055) / 1.055, 2.4)
        };
        lin as f32
    };
    [conv(r8), conv(g8), conv(b8), a]
}

/// Dual palette supporting both `05 WEB UI` daylight SaaS theme and dark studio themes `01..04`.
struct StudioPalette {
    web_mode: bool,
    nav_bg: [f32; 4],
    panel_bg: [f32; 4],
    panel_border: [f32; 4],
    panel_header: [f32; 4],
    panel_sub: [f32; 4],
    btn_idle: [f32; 4],
    btn_idle_border: [f32; 4],
    btn_hover: [f32; 4],
    btn_active: [f32; 4],
    btn_active_font: [f32; 4],
    btn_active_flat: [f32; 4],
    btn_active_wire: [f32; 4],
    btn_active_xray: [f32; 4],
    track_bg: [f32; 4],
    track_fill: [f32; 4],
    thumb: [f32; 4],
    thumb_border: [f32; 4],
    toggle_on: [f32; 4],
    toggle_off: [f32; 4],
    text_bright: [f32; 4],
    text_on_active: [f32; 4],
    text_muted: [f32; 4],
    text_accent: [f32; 4],
    text_emerald: [f32; 4],
    badge_bg: [f32; 4],
    badge_border: [f32; 4],
    badge_text: [f32; 4],
    solid_cyan: [f32; 4],
    solid_indigo: [f32; 4],
    solid_emerald: [f32; 4],
    solid_amber: [f32; 4],
    solid_coral: [f32; 4],
    solid_slate: [f32; 4],
    bsp_plane_a: [f32; 4],
    bsp_plane_b: [f32; 4],
}

impl StudioPalette {
    fn for_shader(shader_preset: u32) -> Self {
        let web_mode = ShaderPreset::from_u32(shader_preset) == ShaderPreset::WebUi;
        if web_mode {
            Self {
                web_mode: true,
                nav_bg: hex_lin(244, 245, 247, 1.0),         // #f4f5f7 CAD daylight chrome
                panel_bg: hex_lin(248, 249, 250, 1.0),       // #f8f9fa
                panel_border: hex_lin(213, 218, 226, 1.0),   // #d5dae2
                panel_header: hex_lin(238, 240, 244, 1.0),   // #eef0f4
                panel_sub: hex_lin(255, 255, 255, 1.0),
                btn_idle: hex_lin(255, 255, 255, 1.0),
                btn_idle_border: hex_lin(213, 218, 226, 1.0),
                btn_hover: hex_lin(237, 240, 244, 1.0),
                btn_active: hex_lin(35, 88, 184, 1.0),       // #2358b8 technical cobalt
                btn_active_font: hex_lin(55, 76, 128, 1.0),
                btn_active_flat: hex_lin(22, 118, 86, 1.0),
                btn_active_wire: hex_lin(35, 88, 184, 1.0),
                btn_active_xray: hex_lin(182, 114, 34, 1.0),
                track_bg: hex_lin(213, 218, 226, 1.0),
                track_fill: hex_lin(35, 88, 184, 1.0),
                thumb: hex_lin(255, 255, 255, 1.0),
                thumb_border: hex_lin(35, 88, 184, 1.0),
                toggle_on: hex_lin(35, 88, 184, 1.0),
                toggle_off: hex_lin(196, 204, 216, 1.0),
                text_bright: hex_lin(23, 26, 32, 1.0),       // #171a20
                text_on_active: hex_lin(255, 255, 255, 1.0),
                text_muted: hex_lin(95, 102, 115, 1.0),      // #5f6673
                text_accent: hex_lin(35, 88, 184, 1.0),
                text_emerald: hex_lin(18, 116, 82, 1.0),
                badge_bg: hex_lin(236, 247, 242, 1.0),
                badge_border: hex_lin(162, 214, 192, 1.0),
                badge_text: hex_lin(18, 102, 74, 1.0),
                solid_cyan: hex_lin(150, 162, 178, 1.0),     // Machined Steel
                solid_indigo: hex_lin(62, 70, 84, 1.0),      // Gunmetal
                solid_emerald: hex_lin(58, 114, 92, 1.0),    // Moss Slate
                solid_amber: hex_lin(198, 148, 70, 1.0),     // Brushed Brass
                solid_coral: hex_lin(176, 84, 56, 1.0),      // Copper Terracotta
                solid_slate: hex_lin(44, 48, 56, 1.0),       // Anodized Aluminum
                bsp_plane_a: hex_lin(186, 138, 62, 0.22),
                bsp_plane_b: hex_lin(76, 116, 178, 0.22),
            }
        } else {
            // Precision Dark CAD Workbench (Matte Graphite + Brushed Champagne Brass — Zero Neon!)
            Self {
                web_mode: false,
                nav_bg: hex_lin(24, 26, 31, 1.0),            // #181a1f
                panel_bg: hex_lin(27, 29, 35, 1.0),          // #1b1d23
                panel_border: hex_lin(46, 50, 60, 1.0),      // #2e323c
                panel_header: hex_lin(21, 23, 28, 1.0),      // #15171c
                panel_sub: hex_lin(34, 37, 45, 1.0),         // #22252d
                btn_idle: hex_lin(35, 38, 46, 1.0),          // #23262e
                btn_idle_border: hex_lin(52, 56, 68, 1.0),   // #343844
                btn_hover: hex_lin(45, 49, 60, 1.0),         // #2d313c
                btn_active: hex_lin(56, 47, 33, 1.0),        // #382f21 warm brass-tinted selection
                btn_active_font: hex_lin(44, 49, 60, 1.0),   // #2c313c steel selection
                btn_active_flat: hex_lin(32, 54, 45, 1.0),   // #20362d muted precision green
                btn_active_wire: hex_lin(36, 48, 64, 1.0),   // #243040 drafting slate-blue
                btn_active_xray: hex_lin(62, 50, 32, 1.0),   // #3e3220 warm brass xray
                track_bg: hex_lin(46, 50, 60, 1.0),
                track_fill: hex_lin(201, 162, 94, 1.0),      // #c9a25e machined brass
                thumb: hex_lin(238, 229, 212, 1.0),          // #eee5d4 warm ivory
                thumb_border: hex_lin(201, 162, 94, 1.0),
                toggle_on: hex_lin(201, 162, 94, 1.0),       // #c9a25e
                toggle_off: hex_lin(52, 56, 68, 1.0),
                text_bright: hex_lin(232, 233, 236, 1.0),    // #e8e9ec
                text_on_active: hex_lin(248, 241, 226, 1.0), // #f8f1e2 high-contrast ivory
                text_muted: hex_lin(142, 147, 159, 1.0),     // #8e939f
                text_accent: hex_lin(212, 174, 106, 1.0),    // #d4ae6a champagne brass
                text_emerald: hex_lin(96, 184, 144, 1.0),    // #60b890 muted precision green
                badge_bg: hex_lin(28, 36, 34, 1.0),
                badge_border: hex_lin(58, 92, 78, 1.0),
                badge_text: hex_lin(106, 194, 154, 1.0),
                solid_cyan: hex_lin(174, 181, 192, 1.0),     // Machined Titanium / Steel
                solid_indigo: hex_lin(56, 61, 72, 1.0),      // Gunmetal
                solid_emerald: hex_lin(68, 108, 92, 1.0),    // Moss-Slate Titanium
                solid_amber: hex_lin(206, 158, 82, 1.0),     // Brushed Champagne Brass
                solid_coral: hex_lin(174, 82, 52, 1.0),      // Machined Copper / Terracotta
                solid_slate: hex_lin(24, 27, 33, 1.0),       // Bead-Blasted Anodized Aluminum
                bsp_plane_a: hex_lin(198, 160, 96, 0.22),
                bsp_plane_b: hex_lin(134, 158, 190, 0.22),
            }
        }
    }
}

/// Builds deterministic 16D Sylvester-Hadamard rotated manifold (`18` leaves × `16` dims)
/// and executes REAL `StiefelFrame::from_pca` + Padé(13) `evolve_geodesic` + `RenderBsp3D`.
#[allow(clippy::too_many_arguments)]
fn build_stiefel_16d_scene(
    col: &mut Scene3DTessellator,
    stiefel_t: f64,
    anim_t: f64,
    seg_u: usize,
    seg_v: usize,
    tl: usize,
    show_bsp: bool,
    pal: &StudioPalette,
    mode: TessRenderMode,
    eye: Vec3,
) -> u32 {
    const K: usize = 18;
    const DIMS: usize = 16;
    let mut records = Vec::with_capacity(K * DIMS);

    for i in 0..K {
        let ang = (i as f64 / K as f64) * (2.0 * PI);
        let branch = (i % 3) as f64;
        let (sa, ca) = sin_cos_f64(ang);
        let z4 = [
            ca * (0.98 + 0.24 * branch),
            sa * (0.94 + 0.22 * branch),
            sin_f64(ang * 2.0 + branch * 2.094) * 0.72,
            cos_f64(ang * 3.0 - branch) * 0.64,
        ];
        for j in 0..DIMS {
            let mut acc = 0.0;
            for (c, &zc) in z4.iter().enumerate() {
                let sign = if ((j & (c + 1)).count_ones() & 1) == 0 {
                    1.0
                } else {
                    -1.0
                };
                acc += sign * 0.5 * zc;
            }
            records.push(acc);
        }
    }

    let y0 = StiefelFrame::from_pca(&records, K, DIMS).unwrap_or_else(|_| {
        StiefelFrame::canonical(DIMS).expect("canonical 16D frame")
    });
    let mut tangent = vec![[0.0f64; 3]; DIMS];
    for (j, row) in tangent.iter_mut().enumerate() {
        row[0] = 0.22 * sin_f64((j as f64) * 0.85 + 0.2);
        row[1] = 0.19 * cos_f64((j as f64) * 1.15 + 0.5);
        row[2] = 0.16 * sin_f64((j as f64) * 1.55 + 0.9);
    }
    let y_t = y0.evolve_geodesic(&tangent, stiefel_t).unwrap_or(y0);

    let mut bsp_prims = Vec::with_capacity(K);
    let global_min = [-2.0f64; DIMS];
    let global_max = [2.0f64; DIMS];
    let leaf_std = [0.22f64; DIMS];

    for i in 0..K {
        let rec = &records[i * DIMS..(i + 1) * DIMS];
        if let Ok(vis) = y_t.project_leaf_visual(i as u32, rec, &leaf_std, &global_min, &global_max)
        {
            bsp_prims.push(vis.to_render_primitive(i as u32 + 1, i as u32 + 1));
            let pos = vis.position_3d * 0.56;
            let axes = Vec3::new(
                (0.17 + (i % 3) as f64 * 0.04).min(0.28),
                (0.15 + ((i + 1) % 3) as f64 * 0.035).min(0.26),
                (0.16 + ((i + 2) % 3) as f64 * 0.035).min(0.26),
            );
            let hue = (200.0 + (i % 3) as f64 * 96.0 + (i as f64) * 7.5) % 360.0;
            let leaf_col = oklch_deg_to_lin_f32(0.64, 0.145, hue, 1.0);
            tessellate_superquadric(
                col,
                pos,
                axes,
                vis.eps1.clamp(0.32, 1.25),
                vis.eps2.clamp(0.32, 1.25),
                [anim_t * 0.25 + i as f64 * 0.2, anim_t * 0.35 + i as f64 * 0.15, 0.0],
                seg_u.saturating_sub(4).max(8),
                seg_v.saturating_sub(2).max(6),
                leaf_col,
                true,
                mode,
                eye,
            );
        }
    }

    tessellate_capsule(col, Vec3::new(-1.8, 0.0, 0.0), Vec3::new(1.8, 0.0, 0.0), 0.032, 8, 3, pal.solid_cyan, true, mode, eye);
    tessellate_capsule(col, Vec3::new(0.0, -1.45, 0.0), Vec3::new(0.0, 1.45, 0.0), 0.032, 8, 3, pal.solid_emerald, true, mode, eye);

    if show_bsp {
        tessellate_bsp_plane(col, Vec3::ZERO, Vec3::X, Vec3::Z, 1.95, 1.65, 5 + tl, pal.bsp_plane_a, mode, eye);
        tessellate_bsp_plane(col, Vec3::ZERO, Vec3::Y, Vec3::Z, 1.55, 1.65, 5 + tl, pal.bsp_plane_b, mode, eye);
    }

    RenderBsp3D::build_static(&bsp_prims, 2.5)
        .map(|b| b.max_depth as u32)
        .unwrap_or(0)
}

/// Built-in fallback HTML card showcase rendered when Scene 05 runs without external `LiveHtmlSceneInput`.
#[allow(clippy::too_many_arguments)]
fn build_builtin_html_fallback(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    glyphs: &mut GlyphMeshCache,
    z_explode: f64,
    rev: u32,
    web_mode: bool,
    mode: TessRenderMode,
    eye: Vec3,
) -> u32 {
    let is_flat = flat_out.is_some();
    let z = |layer: f64| if is_flat { 0.0 } else { (layer - 1.2) * 0.24 * z_explode };
    let c_stage = if web_mode { hex_lin(248, 250, 252, 1.0) } else { hex_lin(15, 23, 42, 1.0) };
    let c_card = if web_mode { hex_lin(255, 255, 255, 1.0) } else { hex_lin(30, 41, 59, 1.0) };
    let c_title = if web_mode { hex_lin(15, 23, 42, 1.0) } else { hex_lin(248, 250, 252, 1.0) };
    let c_accent = if web_mode { hex_lin(37, 99, 235, 1.0) } else { hex_lin(56, 189, 248, 1.0) };
    let c_emerald = hex_lin(16, 185, 129, 1.0);
    let c_glass = if web_mode { hex_lin(239, 246, 255, 0.90) } else { oklch_deg_to_lin_f32(0.35, 0.09, 250.0, 0.50) };

    let mut push_card = |cx: f64, cy: f64, cz: f64, w: f64, h: f64, col: [f32; 4], opaque: bool, zl: f64| {
        let x0 = cx - w * 0.5;
        let x1 = cx + w * 0.5;
        let y0 = cy - h * 0.5;
        let y1 = cy + h * 0.5;
        if let Some(buf) = flat_out.as_deref_mut() {
            let nf = [0.0f32, 0.0, 1.0];
            buf.push_tri([x0 as f32, y0 as f32, 0.0], [x1 as f32, y0 as f32, 0.0], [x1 as f32, y1 as f32, 0.0], nf, nf, nf, col, 1.0, 1.0, 0.25, opaque, LAYER_SCENE_SOLID);
            buf.push_tri([x0 as f32, y0 as f32, 0.0], [x1 as f32, y1 as f32, 0.0], [x0 as f32, y1 as f32, 0.0], nf, nf, nf, col, 0.25, 1.0, 1.0, opaque, LAYER_SCENE_SOLID);
        } else {
            col3d.add_tri_layered(Vec3::new(x0, y0, cz), Vec3::new(x1, y0, cz), Vec3::new(x1, y1, cz), Vec3::Z, Vec3::Z, Vec3::Z, col, 1.0, 1.0, 0.25, opaque, LAYER_SCENE_SOLID, false, mode, eye, zl);
            col3d.add_tri_layered(Vec3::new(x0, y0, cz), Vec3::new(x1, y1, cz), Vec3::new(x0, y1, cz), Vec3::Z, Vec3::Z, Vec3::Z, col, 0.25, 1.0, 1.0, opaque, LAYER_SCENE_SOLID, false, mode, eye, zl);
        }
    };

    push_card(0.0, 0.0, z(0.0), 4.65, 2.75, c_stage, true, 0.0);
    push_card(0.0, 0.92, z(1.0), 4.30, 0.56, c_card, true, 0.02);
    push_card(-1.08, -0.32, z(1.0), 2.08, 1.72, c_card, true, 0.02);
    push_card(1.10, -0.32, z(1.0), 2.08, 1.72, c_card, true, 0.02);
    push_card(-1.42, -0.58, z(2.0), 1.05, 0.24, c_accent, true, 0.05);
    push_card(1.10, -0.82, z(2.0), 1.82, 0.44, c_glass, false, 0.05);
    push_card(1.10, 0.02, z(1.8), 1.82, 0.68, c_emerald, true, 0.04);

    let sub = format!("LIVE HTML -> 3D BSP  |  REV #{}  |  0 DOM UI", rev);
    if let Some(buf) = flat_out {
        glyphs.emit_text_flat_world(buf, "VECTORUX EQUATION ARCHITECTURE", -2.02, 0.96, 0.125, c_title);
        glyphs.emit_text_flat_world(buf, &sub, -2.02, 0.76, 0.072, c_accent);
        glyphs.emit_text_flat_world(buf, "INTERACTIVE VECTOR FORM", -2.00, 0.36, 0.084, c_title);
        glyphs.emit_text_flat_world(buf, "INSPECT CELL", -1.84, -0.62, 0.068, hex_lin(255, 255, 255, 1.0));
        glyphs.emit_text_flat_world(buf, "SVG 2.0 & MATHML CORE", 0.20, 0.36, 0.084, c_title);
        glyphs.emit_text_flat_world(buf, "J = D + LAMBDA * R", 0.34, -0.44, 0.082, c_accent);
        glyphs.emit_text_flat_world(buf, "0 OCCLUSION INVERSIONS", 0.32, -0.86, 0.066, c_title);
    } else {
        glyphs.emit_text_3d(col3d, "VECTORUX EQUATION ARCHITECTURE", -2.02, 0.96, z(1.0) + 0.04, 0.125, c_title, 0.04, mode, eye);
        glyphs.emit_text_3d(col3d, &sub, -2.02, 0.76, z(1.0) + 0.04, 0.072, c_accent, 0.04, mode, eye);
        glyphs.emit_text_3d(col3d, "INTERACTIVE VECTOR FORM", -2.00, 0.36, z(1.0) + 0.04, 0.084, c_title, 0.04, mode, eye);
        glyphs.emit_text_3d(col3d, "INSPECT CELL", -1.84, -0.62, z(2.0) + 0.04, 0.068, hex_lin(255, 255, 255, 1.0), 0.08, mode, eye);
        glyphs.emit_text_3d(col3d, "SVG 2.0 & MATHML CORE", 0.20, 0.36, z(1.0) + 0.04, 0.084, c_title, 0.04, mode, eye);
        glyphs.emit_text_3d(col3d, "J = D + LAMBDA * R", 0.34, -0.44, z(1.8) + 0.04, 0.082, c_accent, 0.07, mode, eye);
        glyphs.emit_text_3d(col3d, "0 OCCLUSION INVERSIONS", 0.32, -0.86, z(2.0) + 0.04, 0.066, c_title, 0.08, mode, eye);
    }
    4
}

fn proxy_sphere_prim(id: u32, center: Vec3, r: f64) -> RenderPrimitive {
    RenderPrimitive {
        id,
        dom_node_id: id,
        geom: PrimitiveGeom::Sphere { center, radius: r },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: center - Vec3::new(r, r, r),
            max: center + Vec3::new(r, r, r),
        },
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.6, 0.1, 2.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.6, 0.1, 2.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    }
}

#[inline]
fn vec3_norm_safe(v: Vec3) -> Vec3 {
    let l = sqrt_f64(v.dot(v));
    if l > 1.0e-9 { v * (1.0 / l) } else { Vec3::Y }
}

#[derive(Clone, Copy)]
struct StudioCameraBasis {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    tan_x: f64,
    tan_y: f64,
    half_h_ortho: f64,
}

fn compute_camera_basis(state: &StudioState, w: f64, h: f64, eye: Vec3) -> StudioCameraBasis {
    let aspect = (w / h.max(1.0)).max(0.25);
    let zoom_c = clamp_finite_f64(state.zoom as f64, 0.5, 6.0, 1.0);
    let fov_y = if aspect < 0.85 {
        ((PI / 4.2) * (0.85 / aspect)).clamp(PI / 4.2, 1.48)
    } else {
        PI / 4.2
    };
    let tan_y = tan_f64(fov_y * 0.5);
    let tan_x = tan_y * aspect;
    let half_h_ortho = if aspect < 1.0 {
        (2.45 / zoom_c) / aspect
    } else {
        2.28 / zoom_c
    };
    let fwd = vec3_norm_safe(Vec3::ZERO - eye);
    let up_ref = if abs_f64(fwd.y) > 0.985 { Vec3::new(0.0, 0.0, -1.0) } else { Vec3::Y };
    let right = vec3_norm_safe(fwd.cross(up_ref));
    let up = right.cross(fwd);
    StudioCameraBasis {
        eye,
        right,
        up,
        fwd,
        tan_x,
        tan_y,
        half_h_ortho,
    }
}

/// Deterministic integer PRNG (Mulberry32) for bit-exact cross-ISA procedural 3DGS clouds.
struct DetRng {
    state: u32,
}

impl DetRng {
    #[inline]
    const fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    #[inline]
    fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        let u = t ^ (t >> 14);
        (u as f64) * (1.0 / 4_294_967_296.0)
    }
}

struct ProjectedStudioSplat {
    cz: f64,
    ndc_x: f32,
    ndc_y: f32,
    e1x: f32,
    e1y: f32,
    e2x: f32,
    e2y: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    kind: f32,
    phase: f32,
    depth_norm: f32,
    bokeh_ratio: f32,
}

/// Generates and projects deterministic 3D-oriented anisotropic EWA Gaussian Splats directly in
/// `#![no_std]` Rust with exact 2x2 symmetric eigendecomposition, closed-form optical aperture
/// bokeh (`Sigma_2D + sigma_coc^2 I`), and back-to-front depth sort (`0 B` hardware Z-buffer!).
#[allow(clippy::too_many_arguments)]
fn build_and_project_studio_splats(
    state: &StudioState,
    cam: &StudioCameraBasis,
    w: f64,
    h: f64,
    t: f64,
    in_builder: bool,
) -> (Vec<f32>, u32) {
    if !state.show_splats || in_builder {
        return (Vec::new(), 0);
    }
    let scene_idx = state.scene_index % STUDIO_SCENE_COUNT;
    if !matches!(scene_idx, 0 | 1 | 2 | 6) {
        return (Vec::new(), 0);
    }

    let ex = clamp_finite_f64(state.z_explode as f64, 0.15, 3.0, 1.0);
    let dist = sqrt_f64(cam.eye.dot(cam.eye)).max(0.5);
    let focal_px = (h * 0.5) / cam.tan_y.max(1.0e-4);
    let ortho_scale = (h * 0.5) / cam.half_h_ortho.max(1.0e-4);
    let aspect = (w / h.max(1.0)).max(0.25);

    // Map `stiefel_t` on Scene 07 to optical aperture bokeh (`0..1` -> f/11.0..f/1.4); pinpoint sharp on 01-03
    let coc_scale = if state.flatten_2d || scene_idx != 6 {
        0.0
    } else {
        let ap_norm = clamp_finite_f64((state.stiefel_t as f64) / (2.0 * PI), 0.0, 1.0, 0.25);
        (ap_norm * ap_norm * 10.0).min(7.5)
    };
    let (swirl_s, swirl_c) = sin_cos_f64(t * 0.12);

    let mut proj_list: Vec<ProjectedStudioSplat> = Vec::with_capacity(if scene_idx == 6 { 1700 } else { 300 });

    let mut project_one = |p: Vec3, u1: Vec3, u2: Vec3, s1: f64, s2: f64, c: [f32; 3], a: f64, kind: f32, ph: f32| {
        if proj_list.len() >= MAX_STUDIO_SPLATS {
            return;
        }
        let mut wx = p.x * swirl_c - p.z * swirl_s;
        let mut wz = p.x * swirl_s + p.z * swirl_c;
        let mut wy = p.y;
        if scene_idx == 6 {
            let radial = 0.80 + 0.20 * ex;
            wx *= radial;
            wz *= radial;
            wy *= ex;
        }
        let rel = Vec3::new(wx - cam.eye.x, wy - cam.eye.y, wz - cam.eye.z);
        let cz = rel.dot(cam.fwd);
        if cz < 0.35 {
            return;
        }
        let cx = rel.dot(cam.right);
        let cy = rel.dot(cam.up);
        let (ndc_x, ndc_y) = if state.flatten_2d {
            (cx / (cam.half_h_ortho * aspect), cy / cam.half_h_ortho)
        } else {
            (cx / (cz * cam.tan_x), cy / (cz * cam.tan_y))
        };
        if abs_f64(ndc_x) > 1.35 || abs_f64(ndc_y) > 1.35 {
            return;
        }

        let ru1 = Vec3::new(u1.x * swirl_c - u1.z * swirl_s, u1.y, u1.x * swirl_s + u1.z * swirl_c);
        let ru2 = Vec3::new(u2.x * swirl_c - u2.z * swirl_s, u2.y, u2.x * swirl_s + u2.z * swirl_c);
        let inv_z = if state.flatten_2d { ortho_scale } else { focal_px / cz };
        let j_z = if state.flatten_2d { 0.0 } else { 1.0 / cz };
        let a1x = (ru1.dot(cam.right) - (cx * j_z) * ru1.dot(cam.fwd)) * s1 * inv_z;
        let a1y = (ru1.dot(cam.up) - (cy * j_z) * ru1.dot(cam.fwd)) * s1 * inv_z;
        let a2x = (ru2.dot(cam.right) - (cx * j_z) * ru2.dot(cam.fwd)) * s2 * inv_z;
        let a2y = (ru2.dot(cam.up) - (cy * j_z) * ru2.dot(cam.fwd)) * s2 * inv_z;

        let coc = coc_scale * abs_f64(cz - dist) / cz.max(0.5);
        let lp = 0.32 + coc * coc;
        let sxx = a1x * a1x + a2x * a2x + lp;
        let syy = a1y * a1y + a2y * a2y + lp;
        let sxy = a1x * a1y + a2x * a2y;

        let tr = sxx + syy;
        let diff = sxx - syy;
        let disc = sqrt_f64((diff * diff + 4.0 * sxy * sxy).max(0.0));
        let lam1 = (0.5 * (tr + disc)).max(0.25);
        let lam2 = (0.5 * (tr - disc)).max(0.25);
        let r1 = sqrt_f64(lam1).min(96.0);
        let r2 = sqrt_f64(lam2).min(96.0);
        let (vx, vy) = if abs_f64(sxy) > 1.0e-6 {
            let dx = lam1 - syy;
            let len = sqrt_f64(dx * dx + sxy * sxy).max(1.0e-9);
            (dx / len, sxy / len)
        } else if syy > sxx {
            (0.0, 1.0)
        } else {
            (1.0, 0.0)
        };

        let orig_det = sqrt_f64(((a1x * a1x + a2x * a2x + 0.32) * (a1y * a1y + a2y * a2y + 0.32)).max(0.25));
        let new_det = (r1 * r2).max(0.25);
        let eff_a = a * (0.28 + 0.72 * sqrt_f64(orig_det / new_det).min(1.0));
        let bokeh_ratio = (coc / (sqrt_f64(orig_det) + 3.0).max(3.0)).min(1.0);

        proj_list.push(ProjectedStudioSplat {
            cz,
            ndc_x: ndc_x as f32,
            ndc_y: ndc_y as f32,
            e1x: (vx * r1) as f32,
            e1y: (vy * r1) as f32,
            e2x: (-vy * r2) as f32,
            e2y: (vx * r2) as f32,
            r: c[0],
            g: c[1],
            b: c[2],
            a: eff_a as f32,
            kind,
            phase: ph,
            depth_norm: (cz * 0.1) as f32,
            bokeh_ratio: bokeh_ratio as f32,
        });
    };

    if scene_idx == 6 {
        // Scene 07: LUMINA 3DGS Photometric Light-Field (1,640 natural-pigment oriented Gaussians!)
        let mut rng = DetRng::new(2026_1214);
        // 1. Warm tungsten heart core (120)
        for _ in 0..120 {
            let th = rng.next_f64() * 2.0 * PI;
            let cp = (2.0 * rng.next_f64() - 1.0).clamp(-1.0, 1.0);
            let sp = sqrt_f64((1.0 - cp * cp).max(0.0));
            let ru = rng.next_f64();
            let r = ru * sqrt_f64(ru) * 0.34;
            let (st, ct) = sin_cos_f64(th);
            let p = Vec3::new(r * sp * ct, r * cp * 0.78 + 0.08, r * sp * st);
            let tang = vec3_norm_safe(Vec3::new(-st, 0.12, ct));
            let sec = vec3_norm_safe(tang.cross(Vec3::new(0.0, 1.0, 0.05)));
            let hot = (1.0 - r / 0.36).clamp(0.0, 1.0);
            let ph = rng.next_f64() as f32;
            project_one(
                p,
                tang,
                sec,
                0.045 + hot * 0.030,
                0.028 + hot * 0.020,
                [(1.30 + hot * 0.40) as f32, (0.90 + hot * 0.38) as f32, (0.44 + hot * 0.32) as f32],
                0.46 + hot * 0.32,
                1.0,
                ph,
            );
        }
        // 2. Three logarithmic golden-hour optical silk ribbons (1,220 oriented anisotropic EWA splats)
        for i in 0..1220 {
            let arm = (i % 3) as f64;
            let u0 = rng.next_f64();
            let u = 0.72 * u0 + 0.28 * sqrt_f64(u0);
            let r = 0.42 + u * 1.82;
            let theta = arm * 2.094_395_1 + u * 3.85 + (rng.next_f64() - 0.5) * (0.32 + 0.34 * u);
            let (st, ct) = sin_cos_f64(theta);
            let s2t = 2.0 * st * ct;
            let c2t = ct * ct - st * st;
            let y = 0.08 + (rng.next_f64() - 0.5) * (0.16 + 0.24 * (1.0 - u)) + s2t * 0.10 * u;
            let p = Vec3::new(ct * r, y, st * r);
            let tang = vec3_norm_safe(Vec3::new(-st + 0.24 * ct, 0.06 * c2t, ct + 0.24 * st));
            let sec = vec3_norm_safe(tang.cross(Vec3::Y));

            let c = if u < 0.35 {
                let k = u / 0.35;
                [(1.05 * (1.0 - k) + 0.86 * k) as f32, (0.76 * (1.0 - k) + 0.48 * k) as f32, (0.36 * (1.0 - k) + 0.22 * k) as f32]
            } else if u < 0.72 {
                let k = (u - 0.35) / 0.37;
                [(0.84 * (1.0 - k) + 0.60 * k) as f32, (0.46 * (1.0 - k) + 0.24 * k) as f32, (0.22 * (1.0 - k) + 0.16 * k) as f32]
            } else {
                let k = (u - 0.72) / 0.28;
                [(0.42 * (1.0 - k) + 0.28 * k) as f32, (0.38 * (1.0 - k) + 0.38 * k) as f32, (0.32 * (1.0 - k) + 0.36 * k) as f32]
            };
            let is_mote = rng.next_f64() > 0.86;
            let s1 = if is_mote { 0.020 + rng.next_f64() * 0.016 } else { 0.082 + rng.next_f64() * 0.075 };
            let s2 = if is_mote { 0.018 + rng.next_f64() * 0.014 } else { 0.016 + rng.next_f64() * 0.016 };
            let alpha = if is_mote { 0.62 + rng.next_f64() * 0.22 } else { 0.28 + (1.0 - u * 0.5) * 0.32 };
            let col_use = if is_mote { [1.24, 1.02, 0.70] } else { c };
            project_one(p, tang, sec, s1, s2, col_use, alpha, if is_mote { 1.0 } else { 0.0 }, (u + arm * 0.33) as f32);
        }
        // 3. Refined sunlit optical dust sparkles (300)
        for _ in 0..300 {
            let th = rng.next_f64() * 2.0 * PI;
            let u0 = rng.next_f64();
            let rad = 0.62 + (0.55 * u0 + 0.45 * sqrt_f64(u0)) * 1.85;
            let y = 0.06 + (rng.next_f64() - 0.5) * 1.55;
            let (st, ct) = sin_cos_f64(th);
            let u1 = vec3_norm_safe(Vec3::new(-st, 0.08, ct));
            let u2 = vec3_norm_safe(u1.cross(Vec3::Y));
            let warm = rng.next_f64() > 0.26;
            let s1 = 0.009 + rng.next_f64() * 0.010;
            let s2 = 0.008 + rng.next_f64() * 0.009;
            let alpha = 0.28 + rng.next_f64() * 0.28;
            let ph = rng.next_f64() as f32;
            let col_use = if warm { [1.08, 0.86, 0.52] } else { [0.54, 0.68, 0.62] };
            project_one(Vec3::new(ct * rad, y, st * rad), u1, u2, s1, s2, col_use, alpha, 1.0, ph);
        }
    } else {
        // Calibrated CAD Light-Field Scan Overlay on Scenes 01..03 (crisp pinpoint orbital photogrammetry samples)
        let (count, seed) = match scene_idx {
            0 => (180usize, 1337u32),
            1 => (220usize, 4242u32),
            _ => (140usize, 9001u32),
        };
        let mut rng = DetRng::new(seed);
        for i in 0..count {
            let th = rng.next_f64() * 2.0 * PI;
            let u0 = rng.next_f64();
            let rad = 1.28 + (0.62 * u0 + 0.38 * sqrt_f64(u0)) * 0.62;
            let y = 0.04 + (rng.next_f64() - 0.5) * 0.82;
            let (st, ct) = sin_cos_f64(th);
            let tang = vec3_norm_safe(Vec3::new(-st, (rng.next_f64() - 0.5) * 0.15, ct));
            let sec = vec3_norm_safe(tang.cross(Vec3::Y));
            let c = match i % 3 {
                0 => [0.88, 0.72, 0.44],
                1 => [0.68, 0.72, 0.78],
                _ => [0.48, 0.60, 0.72],
            };
            let s1 = 0.009 + rng.next_f64() * 0.006;
            let s2 = 0.008 + rng.next_f64() * 0.005;
            let alpha = 0.28 + rng.next_f64() * 0.24;
            let ph = rng.next_f64() as f32;
            project_one(Vec3::new(ct * rad, y, st * rad), tang, sec, s1, s2, c, alpha, 1.0, ph);
        }
    }

    proj_list.sort_by(|a, b| b.cz.total_cmp(&a.cz));
    let count = proj_list.len() as u32;
    let mut packed = Vec::with_capacity(proj_list.len() * STUDIO_SPLAT_STRIDE_F32);
    for s in &proj_list {
        packed.extend_from_slice(&[
            s.ndc_x, s.ndc_y, s.e1x, s.e1y, s.e2x, s.e2y, s.r, s.g, s.b, s.a, s.kind, s.phase,
            s.depth_norm, s.bokeh_ratio,
        ]);
    }
    (packed, count)
}

/// Emits a 100% pure-vector rotating 3D CAD X/Y/Z Orientation Axis Triad directly into the UI buffer.
fn emit_cad_axis_triad_2d(
    ui: &mut TriBuffer,
    cx: f64,
    cy: f64,
    cam: &StudioCameraBasis,
    pal: &StudioPalette,
    render_mode: u32,
) {
    let box_sz = 72.0;
    let bx = cx - box_sz * 0.5;
    let by = cy - box_sz * 0.5;
    let bg = if pal.web_mode {
        hex_lin(248, 249, 250, 0.88)
    } else {
        hex_lin(22, 24, 30, 0.82)
    };
    let bd = if render_mode == 0 { Some(pal.panel_border) } else { None };
    emit_rounded_rect_bordered_2d(ui, bx, by, box_sz, box_sz, 6.0, bg, bd, true, LAYER_UI_PANEL, 2);

    let mut axes: [(Vec3, u8, [f32; 4], f64); 6] = [
        (Vec3::X, b'X', hex_lin(209, 91, 91, 1.0), 0.0),
        (Vec3::Y, b'Y', hex_lin(94, 168, 120, 1.0), 0.0),
        (Vec3::Z, b'Z', hex_lin(90, 140, 199, 1.0), 0.0),
        (Vec3::new(-1.0, 0.0, 0.0), 0, hex_lin(132, 66, 66, 0.55), 0.0),
        (Vec3::new(0.0, -1.0, 0.0), 0, hex_lin(64, 108, 80, 0.55), 0.0),
        (Vec3::new(0.0, 0.0, -1.0), 0, hex_lin(62, 92, 128, 0.55), 0.0),
    ];
    for a in &mut axes {
        a.3 = a.0.dot(cam.fwd);
    }
    axes.sort_by(|a, b| b.3.total_cmp(&a.3));

    let arm = 23.0;
    let lbl_dark = hex_lin(16, 18, 22, 1.0);
    for (dir, tag, col, _) in axes {
        let sx = dir.dot(cam.right);
        let sy = -dir.dot(cam.up);
        let ex = cx + sx * arm;
        let ey = cy + sy * arm;
        let lw = if tag != 0 { 2.0 } else { 1.1 };
        emit_line_2d(ui, cx, cy, ex, ey, lw, col, LAYER_UI_WIDGET);
        if tag != 0 {
            emit_circle_2d(ui, ex, ey, 6.8, 10, col, true, LAYER_UI_WIDGET);
            // Analytical crisp 1.3px vector strokes for X / Y / Z (zero Earcut cost in ui_dyn)
            match tag {
                b'X' => {
                    emit_line_2d(ui, ex - 2.6, ey - 3.0, ex + 2.6, ey + 3.0, 1.35, lbl_dark, LAYER_UI_WIDGET);
                    emit_line_2d(ui, ex + 2.6, ey - 3.0, ex - 2.6, ey + 3.0, 1.35, lbl_dark, LAYER_UI_WIDGET);
                }
                b'Y' => {
                    emit_line_2d(ui, ex - 2.7, ey - 3.1, ex, ey + 0.1, 1.35, lbl_dark, LAYER_UI_WIDGET);
                    emit_line_2d(ui, ex + 2.7, ey - 3.1, ex, ey + 0.1, 1.35, lbl_dark, LAYER_UI_WIDGET);
                    emit_line_2d(ui, ex, ey, ex, ey + 3.2, 1.35, lbl_dark, LAYER_UI_WIDGET);
                }
                _ => {
                    emit_line_2d(ui, ex - 2.6, ey - 2.9, ex + 2.6, ey - 2.9, 1.3, lbl_dark, LAYER_UI_WIDGET);
                    emit_line_2d(ui, ex + 2.5, ey - 2.8, ex - 2.5, ey + 2.8, 1.3, lbl_dark, LAYER_UI_WIDGET);
                    emit_line_2d(ui, ex - 2.6, ey + 2.9, ex + 2.6, ey + 2.9, 1.3, lbl_dark, LAYER_UI_WIDGET);
                }
            }
        } else {
            emit_circle_2d(ui, ex, ey, 2.8, 8, col, true, LAYER_UI_WIDGET);
        }
    }
    emit_circle_2d(ui, cx, cy, 3.0, 8, pal.track_fill, true, LAYER_UI_WIDGET);
}

#[inline]
fn push_btn_zone(zones: &mut Vec<UiHitZone>, id: u32, kind: u32, x: f64, y: f64, w: f64, h: f64) {
    zones.push(UiHitZone {
        id,
        kind,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        track_x: 0.0,
        track_w: 0.0,
        min_v: 0.0,
        max_v: 0.0,
    });
}

#[inline]
fn push_slider_zone(
    zones: &mut Vec<UiHitZone>,
    id: u32,
    rx: f64,
    ry: f64,
    rw: f64,
    min_v: f32,
    max_v: f32,
) {
    zones.push(UiHitZone {
        id,
        kind: HIT_KIND_SLIDER,
        x: (rx - 4.0) as f32,
        y: (ry - 2.0) as f32,
        w: (rw + 8.0) as f32,
        h: 28.0,
        track_x: rx as f32,
        track_w: rw as f32,
        min_v,
        max_v,
    });
}

/// Computes exact hit-zone layout for `(W, H)` for the default studio state.
pub fn compute_ui_layout(w: f64, h: f64) -> Vec<UiHitZone> {
    compute_ui_layout_for_state(&StudioState::default(), w, h)
}

#[inline]
fn push_builder_left_dock_zones(
    zones: &mut Vec<UiHitZone>,
    builder_mode: u32,
    dock_y: f64,
    lx: f64,
    lw: f64,
) {
    let mut cy = dock_y + 25.0;
    let col_w = (lw - 8.0) * 0.5;
    for (i, id) in [
        WIDGET_PRESET_0,
        WIDGET_PRESET_1,
        WIDGET_PRESET_2,
        WIDGET_PRESET_3,
    ]
    .into_iter()
    .enumerate()
    {
        let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
        let ry = cy + ((i / 2) as f64) * 26.0;
        push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
    }
    cy += 52.0 + 20.0;
    match builder_mode % 3 {
        0 => {
            let stamps = [
                WIDGET_STAMP_0,
                WIDGET_STAMP_1,
                WIDGET_STAMP_2,
                WIDGET_STAMP_3,
                WIDGET_STAMP_4,
                WIDGET_STAMP_5,
            ];
            for (i, id) in stamps.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 20.0;
            let snaps = [
                WIDGET_SNAP_0,
                WIDGET_SNAP_1,
                WIDGET_SNAP_2,
                WIDGET_SNAP_3,
                WIDGET_SNAP_4,
                WIDGET_SNAP_5,
            ];
            for (i, id) in snaps.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 20.0;
            let swatches = [
                WIDGET_SWATCH_0,
                WIDGET_SWATCH_1,
                WIDGET_SWATCH_2,
                WIDGET_SWATCH_3,
                WIDGET_SWATCH_4,
                WIDGET_SWATCH_5,
            ];
            for (i, id) in swatches.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 12.0;
            push_btn_zone(zones, WIDGET_NEXT_TARGET, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
        }
        1 => {
            let targets = [
                WIDGET_TARGET_0,
                WIDGET_TARGET_1,
                WIDGET_TARGET_2,
                WIDGET_TARGET_3,
                WIDGET_TARGET_4,
                WIDGET_TARGET_5,
            ];
            for (i, id) in targets.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 20.0;
            let lw3 = (lw - 8.0) / 3.0;
            for (i, id) in [WIDGET_LAYOUT_0, WIDGET_LAYOUT_1, WIDGET_LAYOUT_2]
                .into_iter()
                .enumerate()
            {
                push_btn_zone(zones, id, HIT_KIND_BUTTON, lx + (i as f64) * (lw3 + 4.0), cy, lw3, 24.0);
            }
            cy += 26.0 + 20.0;
            let swatches = [
                WIDGET_SWATCH_0,
                WIDGET_SWATCH_1,
                WIDGET_SWATCH_2,
                WIDGET_SWATCH_3,
                WIDGET_SWATCH_4,
                WIDGET_SWATCH_5,
            ];
            for (i, id) in swatches.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 10.0;
            push_btn_zone(zones, WIDGET_STATE_FLIP, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
            cy += 26.0 + 18.0;
            for id in [
                WIDGET_NODE_0,
                WIDGET_NODE_1,
                WIDGET_NODE_2,
                WIDGET_NODE_3,
                WIDGET_NODE_4,
                WIDGET_NODE_5,
            ] {
                push_btn_zone(zones, id, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
                cy += 26.0;
            }
        }
        _ => {
            let targets = [
                WIDGET_TARGET_0,
                WIDGET_TARGET_1,
                WIDGET_TARGET_2,
                WIDGET_TARGET_3,
                WIDGET_TARGET_4,
                WIDGET_TARGET_5,
            ];
            for (i, id) in targets.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 78.0 + 20.0;
            for id in [
                WIDGET_SHADER_0,
                WIDGET_SHADER_1,
                WIDGET_SHADER_2,
                WIDGET_SHADER_3,
                WIDGET_SHADER_4,
            ] {
                push_btn_zone(zones, id, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
                cy += 26.0;
            }
            cy += 18.0;
            for id in [WIDGET_TOG_FLATTEN, WIDGET_TOG_ALLTRIS, WIDGET_TOG_BSP] {
                push_btn_zone(zones, id, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
                cy += 26.0;
            }
            cy += 8.0;
            push_btn_zone(zones, WIDGET_EXPORT_VUX, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
        }
    }
}

#[inline]
fn push_right_dock_zones(
    zones: &mut Vec<UiHitZone>,
    builder_mode: u32,
    in_builder: bool,
    dock_y: f64,
    rx: f64,
    rw: f64,
) {
    let mut ry: f64 = dock_y + 26.0;
    if !in_builder {
        let sliders = [
            (WIDGET_SL_TESS, 1.0f32, 4.0f32),
            (WIDGET_SL_EXPLODE, 0.15f32, 3.0f32),
            (WIDGET_SL_ZOOM, 0.5f32, 6.0f32),
            (WIDGET_SL_STIEFEL, 0.0f32, core::f32::consts::TAU),
            (WIDGET_SL_WIRE_W, 0.8f32, 2.6f32),
        ];
        for (id, min_v, max_v) in sliders {
            push_slider_zone(zones, id, rx, ry, rw, min_v, max_v);
            ry += 32.0;
        }
        push_btn_zone(zones, WIDGET_BTN_RESET, HIT_KIND_BUTTON, rx, ry + 2.0, rw, 24.0);
    } else {
        match builder_mode % 3 {
            0 => {
                push_slider_zone(zones, WIDGET_SL_ZOOM, rx, ry, rw, 0.5, 6.0);
                ry += 34.0;
                push_btn_zone(zones, WIDGET_BTN_RESET, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
                ry += 28.0;
                push_btn_zone(zones, WIDGET_SCENE_0, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
            }
            1 => {
                push_slider_zone(zones, WIDGET_SL_EXPLODE, rx, ry, rw, 0.15, 3.0);
                ry += 32.0;
                push_slider_zone(zones, WIDGET_SL_ZOOM, rx, ry, rw, 0.5, 6.0);
                ry += 32.0;
                push_btn_zone(zones, WIDGET_TOG_FLATTEN, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
                ry += 28.0;
                push_btn_zone(zones, WIDGET_BTN_RESET, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
                ry += 28.0;
                push_btn_zone(zones, WIDGET_SCENE_0, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
            }
            _ => {
                let sliders = [
                    (WIDGET_SL_TESS, 1.0f32, 4.0f32),
                    (WIDGET_SL_EXPLODE, 0.15f32, 3.0f32),
                    (WIDGET_SL_ZOOM, 0.5f32, 6.0f32),
                    (WIDGET_SL_WIRE_W, 0.8f32, 2.6f32),
                ];
                for (id, min_v, max_v) in sliders {
                    push_slider_zone(zones, id, rx, ry, rw, min_v, max_v);
                    ry += 32.0;
                }
                ry += 2.0;
                push_btn_zone(zones, WIDGET_BTN_RESET, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
                ry += 28.0;
                push_btn_zone(zones, WIDGET_SCENE_0, HIT_KIND_BUTTON, rx, ry, rw, 24.0);
            }
        }
    }
}

/// Computes exact hit-zone layout for `(state, W, H)` so pointer events and rendering
/// share identical pixel coordinates across desktop, phone drawers, and all 3 Visual Builder modes.
pub fn compute_ui_layout_for_state(state: &StudioState, w: f64, h: f64) -> Vec<UiHitZone> {
    let w = clamp_finite_f64(w, 320.0, 8192.0, 1280.0);
    let h = clamp_finite_f64(h, 240.0, 8192.0, 720.0);
    let mut zones = Vec::with_capacity(64);
    let in_builder = state.builder_active || state.scene_index == 5;

    if w < 768.0 {
        // Mobile top navbar: builder pills (`PLAY`, `CRAFT`, `ENG`) + right-aligned render pills (`SOL`, `WIR`, `XRY`)
        let b_defs = [
            (WIDGET_BUILDER_PLAY, HIT_KIND_BUILDER_PLAY, 44.0),
            (WIDGET_BUILDER_CRAFT, HIT_KIND_BUILDER_CRAFT, 50.0),
            (WIDGET_BUILDER_ENG, HIT_KIND_BUILDER_ENGINEER, 40.0),
        ];
        let mut bx = 44.0;
        for (id, kind, bw) in b_defs {
            push_btn_zone(&mut zones, id, kind, bx, 9.0, bw, 28.0);
            bx += bw + 4.0;
        }
        for (idx, id) in [WIDGET_MODE_0, WIDGET_MODE_1, WIDGET_MODE_2].into_iter().enumerate() {
            let mx = w - 114.0 + (idx as f64) * 37.0;
            push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, mx, 9.0, 34.0, 28.0);
        }

        // Mobile bottom action bar (`SCENES`/`BUILDER`, `INSPECT`, `2D/3D`, `RESET`)
        let bw = mobile_bottom_btn_w(w);
        let by = (h - 39.0).max(42.0);
        for (idx, id) in [
            WIDGET_MOBILE_SCENES,
            WIDGET_MOBILE_INSPECT,
            WIDGET_BTN_FLATTEN,
            WIDGET_BTN_RESET,
        ]
        .into_iter()
        .enumerate()
        {
            push_btn_zone(
                &mut zones,
                id,
                HIT_KIND_BUTTON,
                8.0 + (idx as f64) * (bw + 6.0),
                by,
                bw,
                32.0,
            );
        }

        match state.mobile_drawer % 3 {
            1 => {
                let g = mobile_panel_geom(w, h);
                push_btn_zone(&mut zones, WIDGET_PANEL_LEFT, HIT_KIND_PANEL, g.drawer_x, g.drawer_y, g.drawer_w, g.drawer_h);
                let (cx_btn, cy_btn, cw_btn, ch_btn) = mobile_close_rect(g);
                push_btn_zone(&mut zones, WIDGET_MOBILE_CLOSE, HIT_KIND_BUTTON, cx_btn, cy_btn, cw_btn, ch_btn);
                let lx = g.drawer_x + 10.0;
                let lw = g.drawer_w - 20.0;
                if !in_builder {
                    let col_w = (lw - 6.0) * 0.5;
                    let mut cy = g.drawer_y + 27.0;
                    for (i, id) in [
                        WIDGET_SCENE_0,
                        WIDGET_SCENE_1,
                        WIDGET_SCENE_2,
                        WIDGET_SCENE_3,
                        WIDGET_SCENE_4,
                        WIDGET_SCENE_5,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                        let ry = cy + ((i / 2) as f64) * 26.0;
                        push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
                    }
                    push_btn_zone(&mut zones, WIDGET_SCENE_6, HIT_KIND_BUTTON, lx, cy + 78.0, lw, 24.0);
                    cy += 104.0 + 20.0;
                    for (i, id) in [WIDGET_FONT_0, WIDGET_FONT_1, WIDGET_FONT_2, WIDGET_FONT_3]
                        .into_iter()
                        .enumerate()
                    {
                        let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                        let ry = cy + ((i / 2) as f64) * 26.0;
                        push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
                    }
                    cy += 52.0 + 20.0;
                    for (i, id) in [
                        WIDGET_SHADER_0,
                        WIDGET_SHADER_1,
                        WIDGET_SHADER_2,
                        WIDGET_SHADER_3,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                        let ry = cy + ((i / 2) as f64) * 26.0;
                        push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
                    }
                    push_btn_zone(&mut zones, WIDGET_SHADER_4, HIT_KIND_BUTTON, lx, cy + 52.0, lw, 24.0);
                    cy += 78.0 + 20.0;
                    for (i, id) in [
                        WIDGET_TOG_SPLATS,
                        WIDGET_TOG_GRID,
                        WIDGET_TOG_BSP,
                        WIDGET_TOG_ORBIT,
                        WIDGET_TOG_ALLTRIS,
                        WIDGET_TOG_ARIA,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                        let ry = cy + ((i / 2) as f64) * 26.0;
                        push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
                    }
                    push_btn_zone(&mut zones, WIDGET_TOG_FLATTEN, HIT_KIND_BUTTON, lx, cy + 78.0, lw, 24.0);
                } else {
                    push_builder_left_dock_zones(&mut zones, state.builder_mode, g.drawer_y, lx, lw);
                }
            }
            2 => {
                let g = mobile_panel_geom(w, h);
                push_btn_zone(&mut zones, WIDGET_PANEL_RIGHT, HIT_KIND_PANEL, g.drawer_x, g.drawer_y, g.drawer_w, g.drawer_h);
                let (cx_btn, cy_btn, cw_btn, ch_btn) = mobile_close_rect(g);
                push_btn_zone(&mut zones, WIDGET_MOBILE_CLOSE, HIT_KIND_BUTTON, cx_btn, cy_btn, cw_btn, ch_btn);
                push_right_dock_zones(
                    &mut zones,
                    state.builder_mode,
                    in_builder,
                    g.drawer_y,
                    g.drawer_x + 10.0,
                    g.drawer_w - 20.0,
                );
            }
            _ => {}
        }
    } else {
        // FLUSH DOCKED INDUSTRIAL CAD WORKBENCH LAYOUT (Desktop >= 768px)
        let dock_y = 46.0;
        let dock_h = (h - 72.0).max(160.0);

        // Top bar builder mode pills (`PLAY` / `CRAFT` / `ENGINEER`) — always reachable
        let b_widths = [50.0, 56.0, 72.0];
        let b_ids = [
            (WIDGET_BUILDER_PLAY, HIT_KIND_BUILDER_PLAY),
            (WIDGET_BUILDER_CRAFT, HIT_KIND_BUILDER_CRAFT),
            (WIDGET_BUILDER_ENG, HIT_KIND_BUILDER_ENGINEER),
        ];
        let mut bx_mode = 148.0;
        for (i, (id, kind)) in b_ids.into_iter().enumerate() {
            push_btn_zone(&mut zones, id, kind, bx_mode, 10.0, b_widths[i], 26.0);
            bx_mode += b_widths[i] + 5.0;
        }

        // Top bar centered shading mode pills + 2D FLATTEN + HALATION
        let mode_w = [76.0, 82.0, 74.0];
        let flat_w = 108.0;
        let hal_w = 76.0;
        let total_center_w = mode_w[0] + mode_w[1] + mode_w[2] + flat_w + hal_w + 20.0;
        let mut mx = ((w - total_center_w) * 0.5 + 24.0).max(344.0);
        for (i, id) in [WIDGET_MODE_0, WIDGET_MODE_1, WIDGET_MODE_2].iter().enumerate() {
            push_btn_zone(&mut zones, *id, HIT_KIND_BUTTON, mx, 10.0, mode_w[i], 26.0);
            mx += mode_w[i] + 5.0;
        }
        push_btn_zone(&mut zones, WIDGET_BTN_FLATTEN, HIT_KIND_BUTTON, mx, 10.0, flat_w, 26.0);
        mx += flat_w + 5.0;
        push_btn_zone(&mut zones, WIDGET_BTN_HALATION, HIT_KIND_BUTTON, mx, 10.0, hal_w, 26.0);

        // Left docked CAD Outliner & Tool panel (strictly x < W/2)
        let left_w = 236.0;
        push_btn_zone(&mut zones, WIDGET_PANEL_LEFT, HIT_KIND_PANEL, 0.0, dock_y, left_w, dock_h);

        let lx = 8.0;
        let lw = left_w - 16.0;
        let col_w = (lw - 6.0) * 0.5;

        if !in_builder {
            // In-viewport CAD Orthographic Camera Snap Pills (ISO | TOP | FRONT | RIGHT)
            let snap_x0 = left_w + 14.0;
            for (i, id) in [
                WIDGET_CAM_ISO,
                WIDGET_CAM_TOP,
                WIDGET_CAM_FRONT,
                WIDGET_CAM_RIGHT,
            ]
            .into_iter()
            .enumerate()
            {
                push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, snap_x0 + (i as f64) * 52.0, dock_y + 11.0, 48.0, 24.0);
            }

            // Section 1: SCENE OUTLINER (7 assemblies)
            let mut cy = dock_y + 24.0;
            for id in [
                WIDGET_SCENE_0,
                WIDGET_SCENE_1,
                WIDGET_SCENE_2,
                WIDGET_SCENE_3,
                WIDGET_SCENE_4,
                WIDGET_SCENE_5,
                WIDGET_SCENE_6,
            ] {
                push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, lx, cy, lw, 24.0);
                cy += 26.0;
            }
            // Section 2: VIEWPORT SHADING (5 GLSL 300 ES shaders in compact 2-col)
            cy += 26.0;
            for (i, id) in [
                WIDGET_SHADER_0,
                WIDGET_SHADER_1,
                WIDGET_SHADER_2,
                WIDGET_SHADER_3,
            ]
            .into_iter()
            .enumerate()
            {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            push_btn_zone(&mut zones, WIDGET_SHADER_4, HIT_KIND_BUTTON, lx, cy + 52.0, lw, 24.0);
            cy += 78.0;

            // Section 3: VECTOR FOUNDRY (4 fonts in compact 2-col)
            cy += 26.0;
            for (i, id) in [WIDGET_FONT_0, WIDGET_FONT_1, WIDGET_FONT_2, WIDGET_FONT_3]
                .into_iter()
                .enumerate()
            {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            cy += 52.0;

            // Section 4: VIEWPORT OVERLAYS (2-col switches + 2D FLATTEN full-width)
            cy += 26.0;
            for (i, id) in [
                WIDGET_TOG_SPLATS,
                WIDGET_TOG_GRID,
                WIDGET_TOG_BSP,
                WIDGET_TOG_ORBIT,
                WIDGET_TOG_ALLTRIS,
                WIDGET_TOG_ARIA,
            ]
            .into_iter()
            .enumerate()
            {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                push_btn_zone(&mut zones, id, HIT_KIND_BUTTON, cx, ry, col_w, 24.0);
            }
            push_btn_zone(&mut zones, WIDGET_TOG_FLATTEN, HIT_KIND_BUTTON, lx, cy + 78.0, lw, 24.0);
        } else {
            push_builder_left_dock_zones(&mut zones, state.builder_mode, dock_y, lx, lw);
        }

        // Right docked CAD Transform & Audit panel (strictly x > W/2)
        let right_w = 248.0;
        let rx0 = w - right_w;
        push_btn_zone(&mut zones, WIDGET_PANEL_RIGHT, HIT_KIND_PANEL, rx0, dock_y, right_w, dock_h);
        push_right_dock_zones(&mut zones, state.builder_mode, in_builder, dock_y, rx0 + 10.0, right_w - 20.0);
    }

    let vw = w as f32;
    let vh = h as f32;
    zones.retain_mut(|z| {
        if !z.x.is_finite() || !z.y.is_finite() || !z.w.is_finite() || !z.h.is_finite() {
            return false;
        }
        let x0 = z.x.clamp(0.0, vw);
        let y0 = z.y.clamp(0.0, vh);
        let x1 = (z.x + z.w).clamp(0.0, vw);
        let y1 = (z.y + z.h).clamp(0.0, vh);
        z.x = x0;
        z.y = y0;
        z.w = x1 - x0;
        z.h = y1 - y0;
        z.w >= 4.0 && z.h >= 4.0
    });

    zones
}

fn pick_zone(zones: &[UiHitZone], mx: f32, my: f32) -> Option<UiHitZone> {
    zones
        .iter()
        .rev()
        .find(|&&z| mx >= z.x && mx <= z.x + z.w && my >= z.y && my <= z.y + z.h)
        .copied()
}

fn apply_slider(state: &mut StudioState, z: &UiHitZone, mx: f32) {
    if !mx.is_finite() {
        return;
    }
    let t = clamp_finite_f32((mx - z.track_x) / z.track_w.max(1.0), 0.0, 1.0, 0.0);
    let val = z.min_v + t * (z.max_v - z.min_v);
    match z.id {
        WIDGET_SL_TESS => state.tess_level = if val.is_finite() { ((val + 0.5) as u32).clamp(1, 4) } else { 2 },
        WIDGET_SL_EXPLODE => {
            state.flatten_2d = false;
            state.z_explode = clamp_finite_f32(val, 0.15, 3.0, 1.35);
        }
        WIDGET_SL_ZOOM => state.zoom = clamp_finite_f32(val, 0.5, 6.0, 1.0),
        WIDGET_SL_STIEFEL => state.stiefel_t = clamp_finite_f32(val, 0.0, core::f32::consts::TAU, 0.45),
        WIDGET_SL_WIRE_W => state.wire_width = clamp_finite_f32(val, 0.8, 2.6, 1.35),
        _ => {}
    }
}

/// Pure-Rust pointer down handler (legacy signature).
pub fn studio_pointer_down(state: &mut StudioState, mx: f32, my: f32) -> u32 {
    studio_pointer_down_with_builder(state, mx, my, None)
}

fn activate_widget_id(
    state: &mut StudioState,
    widget_id: u32,
    mut builder: Option<&mut ScreenBuilderSession>,
) {
    match widget_id {
        WIDGET_MODE_0 => state.render_mode = 0,
        WIDGET_MODE_1 => state.render_mode = 1,
        WIDGET_MODE_2 => state.render_mode = 2,
        WIDGET_SCENE_0 => {
            state.scene_index = 0;
            state.builder_active = false;
        }
        WIDGET_SCENE_1 => {
            state.scene_index = 1;
            state.builder_active = false;
        }
        WIDGET_SCENE_2 => {
            state.scene_index = 2;
            state.builder_active = false;
        }
        WIDGET_SCENE_3 => {
            state.scene_index = 3;
            state.builder_active = false;
        }
        WIDGET_SCENE_4 => {
            state.scene_index = 4;
            state.builder_active = false;
        }
        WIDGET_SCENE_5 => {
            state.scene_index = 5;
            state.builder_active = true;
        }
        WIDGET_SCENE_6 => {
            state.scene_index = 6;
            state.builder_active = false;
            state.show_splats = true;
            state.yaw = 0.52;
            state.pitch = 0.32;
        }
        WIDGET_CAM_ISO => {
            state.flatten_2d = false;
            state.yaw = 0.56;
            state.pitch = 0.30;
        }
        WIDGET_CAM_TOP => {
            state.flatten_2d = false;
            state.auto_orbit = false;
            state.yaw = 0.0;
            state.pitch = 1.24;
        }
        WIDGET_CAM_FRONT => {
            state.flatten_2d = false;
            state.auto_orbit = false;
            state.yaw = 0.0;
            state.pitch = 0.0;
        }
        WIDGET_CAM_RIGHT => {
            state.flatten_2d = false;
            state.auto_orbit = false;
            state.yaw = core::f32::consts::FRAC_PI_2;
            state.pitch = 0.0;
        }
        WIDGET_TOG_SPLATS => state.show_splats = !state.show_splats,
        WIDGET_TOG_GRID => state.show_grid = !state.show_grid,
        WIDGET_BTN_HALATION => state.halation_on = !state.halation_on,
        WIDGET_BUILDER_PLAY => {
            state.builder_mode = 0;
            state.builder_active = true;
            state.scene_index = 5;
        }
        WIDGET_BUILDER_CRAFT => {
            state.builder_mode = 1;
            state.builder_active = true;
            state.scene_index = 5;
        }
        WIDGET_BUILDER_ENG => {
            state.builder_mode = 2;
            state.builder_active = true;
            state.scene_index = 5;
        }
        WIDGET_PRESET_0..=WIDGET_PRESET_3 => {
            let pidx = widget_id - WIDGET_PRESET_0;
            let next_sess = ScreenBuilderSession::apply_preset(state, pidx);
            if let Some(sess) = builder.as_deref_mut() {
                *sess = next_sess;
            }
        }
        WIDGET_STAMP_0..=WIDGET_STAMP_5 => {
            let sk = (widget_id - WIDGET_STAMP_0) as u8;
            if let Some(sess) = builder.as_deref_mut() {
                sess.create_centered_stamp(state, sk);
            }
        }
        WIDGET_SNAP_0..=WIDGET_SNAP_5 => {
            let sk = (widget_id - WIDGET_SNAP_0) as u8;
            if let Some(sess) = builder.as_deref_mut() {
                sess.apply_snap_block(state, sk);
            }
        }
        WIDGET_SWATCH_0..=WIDGET_SWATCH_5 => {
            let sw = (widget_id - WIDGET_SWATCH_0) as u8;
            if let Some(sess) = builder.as_deref_mut() {
                sess.apply_oklch_swatch(state, sw);
            }
        }
        WIDGET_TARGET_0..=WIDGET_TARGET_5 => {
            state.preview_target = widget_id - WIDGET_TARGET_0;
            state.builder_active = true;
            state.scene_index = 5;
            if let Some(sess) = builder.as_deref_mut() {
                sess.refresh_diagnostics(state);
            }
        }
        WIDGET_NEXT_TARGET => {
            state.preview_target = (state.preview_target + 1) % 6;
            state.builder_active = true;
            state.scene_index = 5;
            if let Some(sess) = builder.as_deref_mut() {
                sess.refresh_diagnostics(state);
            }
        }
        WIDGET_LAYOUT_0..=WIDGET_LAYOUT_2 => {
            let li = (widget_id - WIDGET_LAYOUT_0) as u8;
            if let Some(sess) = builder.as_deref_mut() {
                sess.apply_layout_rule(state, li);
            }
        }
        WIDGET_STATE_FLIP => {
            if let Some(sess) = builder.as_deref_mut() {
                sess.flip_state(state);
            }
        }
        WIDGET_EXPORT_VUX => {
            if let Some(sess) = builder.as_deref_mut() {
                sess.sor_dirty = true;
                sess.refresh_diagnostics(state);
            }
        }
        WIDGET_NODE_0..=WIDGET_NODE_5 => {
            let idx = (widget_id - WIDGET_NODE_0) as usize;
            if let Some(sess) = builder.as_deref()
                && let Some(node) = sess.graph.nodes.get(idx)
            {
                state.selected_node_id = node.id;
            }
        }
        WIDGET_BTN_FLATTEN | WIDGET_TOG_FLATTEN => state.flatten_2d = !state.flatten_2d,
        WIDGET_FONT_0 => state.font_style = 0,
        WIDGET_FONT_1 => state.font_style = 1,
        WIDGET_FONT_2 => state.font_style = 2,
        WIDGET_FONT_3 => state.font_style = 3,
        WIDGET_SHADER_0 => state.shader_preset = 0,
        WIDGET_SHADER_1 => state.shader_preset = 1,
        WIDGET_SHADER_2 => state.shader_preset = 2,
        WIDGET_SHADER_3 => state.shader_preset = 3,
        WIDGET_SHADER_4 => state.shader_preset = 4,
        WIDGET_TOG_ALLTRIS => state.wire_all_tris = !state.wire_all_tris,
        WIDGET_TOG_BSP => state.show_bsp_planes = !state.show_bsp_planes,
        WIDGET_TOG_ORBIT => state.auto_orbit = !state.auto_orbit,
        WIDGET_TOG_ARIA => state.show_aria = !state.show_aria,
        WIDGET_BTN_RESET => {
            state.yaw = 0.56;
            state.pitch = 0.30;
            state.zoom = 1.0;
            state.stiefel_t = 0.45;
            state.z_explode = 1.0;
            if state.builder_active && state.flatten_2d {
                state.yaw = 0.0;
                state.pitch = 0.0;
            }
        }
        WIDGET_MOBILE_SCENES => {
            state.mobile_drawer = if state.mobile_drawer == 1 { 0 } else { 1 };
        }
        WIDGET_MOBILE_INSPECT => {
            state.mobile_drawer = if state.mobile_drawer == 2 { 0 } else { 2 };
        }
        WIDGET_MOBILE_CLOSE => {
            state.mobile_drawer = 0;
        }
        sid @ (WIDGET_SL_TESS | WIDGET_SL_EXPLODE | WIDGET_SL_ZOOM | WIDGET_SL_STIEFEL | WIDGET_SL_WIRE_W) => {
            step_slider_widget(state, sid, 1.0, true);
        }
        _ => {}
    }
}

/// Keyboard adjustment for focused slider widgets (WCAG 2.1 SC 2.1.1 Keyboard).
fn step_slider_widget(state: &mut StudioState, id: u32, dir: f32, wrap_at_max: bool) -> bool {
    match id {
        WIDGET_SL_TESS => {
            if dir > 0.0 {
                state.tess_level = if state.tess_level >= 4 {
                    if wrap_at_max { 1 } else { 4 }
                } else {
                    state.tess_level + 1
                };
            } else {
                state.tess_level = state.tess_level.saturating_sub(1).max(1);
            }
            true
        }
        WIDGET_SL_EXPLODE => {
            let cur = clamp_finite_f32(state.z_explode, 0.15, 3.0, 1.35);
            let next = cur + dir * 0.25;
            state.z_explode = if wrap_at_max && next > 3.0 + 1.0e-3 {
                0.15
            } else {
                next.clamp(0.15, 3.0)
            };
            state.flatten_2d = false;
            true
        }
        WIDGET_SL_ZOOM => {
            let cur = clamp_finite_f32(state.zoom, 0.5, 6.0, 1.0);
            let next = cur + dir * 0.25;
            state.zoom = if wrap_at_max && next > 6.0 + 1.0e-3 {
                0.5
            } else {
                next.clamp(0.5, 6.0)
            };
            true
        }
        WIDGET_SL_STIEFEL => {
            let cur = clamp_finite_f32(state.stiefel_t, 0.0, core::f32::consts::TAU, 0.45);
            let next = cur + dir * 0.25;
            state.stiefel_t = if wrap_at_max && next > core::f32::consts::TAU + 1.0e-3 {
                0.0
            } else {
                next.clamp(0.0, core::f32::consts::TAU)
            };
            true
        }
        WIDGET_SL_WIRE_W => {
            let cur = clamp_finite_f32(state.wire_width, 0.8, 2.6, 1.25);
            let next = cur + dir * 0.15;
            state.wire_width = if wrap_at_max && next > 2.6 + 1.0e-3 {
                0.8
            } else {
                next.clamp(0.8, 2.6)
            };
            true
        }
        _ => false,
    }
}

/// Pure-Rust pointer down handler with optional `ScreenBuilderSession` SoR controller.
pub fn studio_pointer_down_with_builder(
    state: &mut StudioState,
    mx: f32,
    my: f32,
    mut builder: Option<&mut ScreenBuilderSession>,
) -> u32 {
    if !mx.is_finite() || !my.is_finite() {
        return 0;
    }
    let w = clamp_finite_f32(state.viewport_w, 320.0, 8192.0, 1280.0);
    let h = clamp_finite_f32(state.viewport_h, 240.0, 8192.0, 720.0);
    state.viewport_w = w;
    state.viewport_h = h;
    if mx < 0.0 || my < 0.0 || mx > w || my > h {
        return 0;
    }
    state.last_mx = mx;
    state.last_my = my;

    let zones = compute_ui_layout_for_state(state, w as f64, h as f64);
    if let Some(hit) = pick_zone(&zones, mx, my) {
        if hit.kind == HIT_KIND_BUTTON
            || hit.kind == HIT_KIND_BUILDER_PLAY
            || hit.kind == HIT_KIND_BUILDER_CRAFT
            || hit.kind == HIT_KIND_BUILDER_ENGINEER
        {
            activate_widget_id(state, hit.id, builder.as_deref_mut());
            return 1;
        }
        if hit.kind == HIT_KIND_SLIDER {
            state.active_slider = hit.id;
            apply_slider(state, &hit, mx);
            return 1;
        }
        return 0;
    }

    if (state.builder_active || state.scene_index == 5)
        && let Some(sess) = builder
    {
        let nid = if sess.graph.nodes.iter().any(|n| n.id == state.selected_node_id) {
            state.selected_node_id
        } else if let Some(n) = sess.graph.nodes.last() {
            state.selected_node_id = n.id;
            n.id
        } else {
            0
        };
        if nid > 0 {
            // Check if pointer is near right/bottom corner of selected node's projected box for resize
            if let Some((x0, y0, x1, y1)) = projected_node_screen_rect(state, &sess.graph, nid) {
                let near_corner = (mx - x1).abs() <= 16.0 && (my - y1).abs() <= 16.0;
                let inside_node = mx >= x0 - 16.0 && mx <= x1 + 16.0 && my >= y0 - 16.0 && my <= y1 + 16.0;
                sess.drag_last_px = [mx, my];
                if near_corner {
                    sess.drag_op = BuilderDragOp::ResizeNode(nid);
                    return 1;
                }
                if inside_node || state.flatten_2d {
                    sess.drag_op = BuilderDragOp::MoveNode(nid);
                    return 1;
                }
            } else if state.flatten_2d {
                sess.drag_last_px = [mx, my];
                sess.drag_op = BuilderDragOp::MoveNode(nid);
                return 1;
            }
        }
    }

    if !state.flatten_2d {
        state.dragging_orbit = true;
    }
    0
}

/// Pure-Rust pointer move handler (legacy signature).
pub fn studio_pointer_move(state: &mut StudioState, mx: f32, my: f32) -> u32 {
    studio_pointer_move_with_builder(state, mx, my, None)
}

/// Pure-Rust pointer move handler with optional `ScreenBuilderSession` SoR controller.
pub fn studio_pointer_move_with_builder(
    state: &mut StudioState,
    mx: f32,
    my: f32,
    builder: Option<&mut ScreenBuilderSession>,
) -> u32 {
    if !mx.is_finite() || !my.is_finite() {
        return 0;
    }
    let w = clamp_finite_f32(state.viewport_w, 320.0, 8192.0, 1280.0);
    let h = clamp_finite_f32(state.viewport_h, 240.0, 8192.0, 720.0);
    state.viewport_w = w;
    state.viewport_h = h;
    let cmx = mx.clamp(0.0, w);
    let cmy = my.clamp(0.0, h);

    let zones = compute_ui_layout_for_state(state, w as f64, h as f64);
    if state.active_slider != WIDGET_NONE {
        if let Some(z) = zones.iter().find(|hz| hz.id == state.active_slider) {
            apply_slider(state, z, cmx);
        }
        return 1;
    }

    if let Some(sess) = builder {
        match sess.drag_op {
            BuilderDragOp::MoveNode(nid) => {
                let dx = cmx - sess.drag_last_px[0];
                let dy = cmy - sess.drag_last_px[1];
                sess.drag_last_px = [cmx, cmy];
                sess.move_or_resize_node(state, nid, dx, dy, false);
                return 1;
            }
            BuilderDragOp::ResizeNode(nid) => {
                let dx = cmx - sess.drag_last_px[0];
                let dy = cmy - sess.drag_last_px[1];
                sess.drag_last_px = [cmx, cmy];
                sess.move_or_resize_node(state, nid, dx, dy, true);
                return 1;
            }
            BuilderDragOp::None => {}
        }
    }

    if state.dragging_orbit && !state.flatten_2d {
        let last_mx = clamp_finite_f32(state.last_mx, 0.0, w, cmx);
        let last_my = clamp_finite_f32(state.last_my, 0.0, h, cmy);
        let dx = cmx - last_mx;
        let dy = cmy - last_my;
        state.yaw = clamp_finite_f32(state.yaw - dx * 0.008, -10000.0, 10000.0, 0.36);
        state.pitch = clamp_finite_f32(state.pitch + dy * 0.008, -1.25, 1.25, 0.22);
        state.last_mx = cmx;
        state.last_my = cmy;
        return 0;
    }
    if let Some(hit) = pick_zone(&zones, cmx, cmy)
        && (hit.kind == HIT_KIND_BUTTON
            || hit.kind == HIT_KIND_SLIDER
            || hit.kind == HIT_KIND_BUILDER_PLAY
            || hit.kind == HIT_KIND_BUILDER_CRAFT
            || hit.kind == HIT_KIND_BUILDER_ENGINEER)
    {
        state.hover_id = hit.id;
        return 1;
    }
    state.hover_id = WIDGET_NONE;
    0
}

pub fn studio_pointer_up(state: &mut StudioState) {
    state.active_slider = WIDGET_NONE;
    state.dragging_orbit = false;
}

/// Pure-Rust pointer up handler clearing active builder drag ops.
pub fn studio_pointer_up_with_builder(
    state: &mut StudioState,
    builder: Option<&mut ScreenBuilderSession>,
) {
    studio_pointer_up(state);
    if let Some(sess) = builder {
        sess.drag_op = BuilderDragOp::None;
    }
}

pub fn studio_wheel(state: &mut StudioState, delta_y: f32) {
    if !delta_y.is_finite() {
        return;
    }
    let factor = if delta_y < 0.0 { 1.12f32 } else { 0.89f32 };
    let z = clamp_finite_f32(state.zoom, 0.5, 6.0, 1.0);
    state.zoom = clamp_finite_f32(z * factor, 0.5, 6.0, 1.0);
}

/// Pure-Rust keyboard shortcut handler (legacy signature).
pub fn studio_key_down(state: &mut StudioState, ascii: u32) {
    studio_key_down_with_builder(state, ascii, None);
}

/// Pure-Rust keyboard shortcut handler with optional `ScreenBuilderSession` SoR controller.
pub fn studio_key_down_with_builder(
    state: &mut StudioState,
    ascii: u32,
    mut builder: Option<&mut ScreenBuilderSession>,
) {
    if ascii > 127 {
        return;
    }
    match ascii as u8 {
        b'\t' | 0x19 => {
            let reverse = ascii as u8 == 0x19;
            let zones = compute_ui_layout_for_state(state, state.viewport_w as f64, state.viewport_h as f64);
            let interactive_ids: Vec<u32> = zones
                .iter()
                .filter(|z| z.id != WIDGET_NONE && z.id < 100)
                .map(|z| z.id)
                .collect();
            if !interactive_ids.is_empty() {
                let len = interactive_ids.len();
                let next_idx = interactive_ids
                    .iter()
                    .position(|&id| id == state.focused_id)
                    .map(|idx| if reverse { (idx + len - 1) % len } else { (idx + 1) % len })
                    .unwrap_or(if reverse { len - 1 } else { 0 });
                state.focused_id = interactive_ids[next_idx];
            }
        }
        b'\r' | b'\n' => {
            if state.focused_id != WIDGET_NONE {
                activate_widget_id(state, state.focused_id, builder.as_deref_mut());
            }
        }
        b'+' | b'=' | b']' | 0x1D => {
            let _ = step_slider_widget(state, state.focused_id, 1.0, false);
        }
        b'-' | b'_' | b'[' | 0x1C => {
            let _ = step_slider_widget(state, state.focused_id, -1.0, false);
        }
        b'w' | b'W' => state.render_mode = (state.render_mode + 1) % 3,
        b'f' | b'F' => state.flatten_2d = !state.flatten_2d,
        b's' | b'S' => state.shader_preset = (state.shader_preset + 1) % SHADER_PRESET_COUNT,
        b'y' | b'Y' => state.font_style = (state.font_style + 1) % VECTOR_FONT_COUNT,
        b'n' | b'N' => {
            if let Some(sess) = builder.as_deref_mut() {
                let next_stamp = (state.active_stamp + 1) % 6;
                sess.create_centered_stamp(state, next_stamp);
            } else {
                state.builder_active = true;
                state.scene_index = 5;
            }
        }
        b't' | b'T' => {
            if builder.is_some() {
                state.preview_target = (state.preview_target + 1) % 6;
                state.builder_active = true;
                state.scene_index = 5;
                if let Some(sess) = builder.as_deref_mut() {
                    sess.refresh_diagnostics(state);
                }
            } else {
                state.tess_level = (state.tess_level % 4) + 1;
            }
        }
        b'b' | b'B' => {
            if state.builder_active || state.scene_index == 5 {
                if let Some(sess) = builder {
                    let sk = state.active_snap;
                    state.active_snap = (state.active_snap + 1) % 6;
                    sess.apply_snap_block(state, sk);
                }
            } else {
                state.show_bsp_planes = !state.show_bsp_planes;
            }
        }
        b' ' => state.auto_orbit = !state.auto_orbit,
        b'r' | b'R' => {
            state.yaw = 0.56;
            state.pitch = 0.30;
            state.zoom = 1.0;
            state.stiefel_t = 0.45;
            state.z_explode = 1.0;
            if state.builder_active && state.flatten_2d {
                state.yaw = 0.0;
                state.pitch = 0.0;
            }
        }
        b'g' | b'G' => state.show_grid = !state.show_grid,
        b'1' => {
            if state.builder_active || state.scene_index == 5 {
                state.builder_mode = 0;
            } else {
                state.scene_index = 0;
            }
        }
        b'2' => {
            if state.builder_active || state.scene_index == 5 {
                state.builder_mode = 1;
            } else {
                state.scene_index = 1;
            }
        }
        b'3' => {
            if state.builder_active || state.scene_index == 5 {
                state.builder_mode = 2;
            } else {
                state.scene_index = 2;
            }
        }
        b'4' => {
            state.scene_index = 3;
            state.builder_active = false;
        }
        b'5' => {
            state.scene_index = 4;
            state.builder_active = false;
        }
        b'6' => {
            state.scene_index = 5;
            state.builder_active = true;
        }
        b'7' => {
            state.scene_index = 6;
            state.builder_active = false;
            state.show_splats = true;
        }
        _ => {}
    }
}

fn compute_mvp_3d(state: &StudioState, w: f64, h: f64, eye: Vec3) -> [f32; 16] {
    let vw = clamp_finite_f64(w, 320.0, 8192.0, 1280.0);
    let vh = clamp_finite_f64(h, 240.0, 8192.0, 720.0);
    let aspect = vw / vh;
    let zoom_c = clamp_finite_f64(state.zoom as f64, 0.5, 6.0, 1.0);
    if state.flatten_2d {
        if aspect < 1.0 {
            let half_w = 2.45 / zoom_c;
            let half_h = half_w / aspect;
            mat4_ortho_world_col_major(half_w, half_h)
        } else {
            let half_h = 2.28 / zoom_c;
            mat4_ortho_world_col_major(half_h * aspect, half_h)
        }
    } else {
        let fov_y = if aspect < 0.85 {
            ((PI / 4.2) * (0.85 / aspect)).clamp(PI / 4.2, 1.48)
        } else {
            PI / 4.2
        };
        let proj = mat4_perspective_col_major(fov_y, aspect, 0.1, 100.0);
        let view = mat4_look_at_col_major(eye, Vec3::ZERO, Vec3::Y);
        mat4_mul_col_major(&proj, &view)
    }
}

fn project_stage_point_to_px(mvp: &[f32; 16], p: Vec3, w: f64, h: f64) -> Option<(f32, f32)> {
    let x = p.x as f32;
    let y = p.y as f32;
    let z = p.z as f32;
    let cx = mvp[0] * x + mvp[4] * y + mvp[8] * z + mvp[12];
    let cy = mvp[1] * x + mvp[5] * y + mvp[9] * z + mvp[13];
    let cw = mvp[3] * x + mvp[7] * y + mvp[11] * z + mvp[15];
    if cw.abs() < 1.0e-5 || !cw.is_finite() {
        return None;
    }
    let ndc_x = cx / cw;
    let ndc_y = cy / cw;
    let px = ((ndc_x + 1.0) * 0.5) * (w as f32);
    let py = ((1.0 - ndc_y) * 0.5) * (h as f32);
    if px.is_finite() && py.is_finite() {
        Some((px, py))
    } else {
        None
    }
}

fn projected_node_screen_rect(
    state: &StudioState,
    graph: &VuxScreenGraph,
    node_id: u32,
) -> Option<(f32, f32, f32, f32)> {
    let node = graph.nodes.iter().find(|n| n.id == node_id)?;
    let w = clamp_finite_f64(state.viewport_w as f64, 320.0, 8192.0, 1280.0);
    let h = clamp_finite_f64(state.viewport_h as f64, 240.0, 8192.0, 720.0);
    let zoom_c = clamp_finite_f64(state.zoom as f64, 0.5, 6.0, 1.0);
    let pitch_c = clamp_finite_f64(state.pitch as f64, -1.25, 1.25, 0.22);
    let yaw_c = clamp_finite_f64(state.yaw as f64, -10000.0, 10000.0, 0.36);
    let dist = 5.4 / zoom_c;
    let (sp, cp) = sin_cos_f64(pitch_c);
    let (sy, cy) = sin_cos_f64(yaw_c);
    let eye = if state.flatten_2d {
        Vec3::new(0.0, 0.0, 6.0)
    } else {
        Vec3::new(cp * sy * dist, sp * dist, cp * cy * dist)
    };
    let mvp = compute_mvp_3d(state, w, h, eye);
    let scale = compute_graph_stage_scale(graph);
    let (ox, oy) = node.layout.origin_xy();
    let oz = node.layout.depth_z();
    let aabb = if let Some(g) = node.geom {
        compute_primitive_aabb(g, &graph.contour_segs)
    } else {
        vux_math::Aabb3 {
            min: Vec3::new(-4.0, -2.0, -0.2),
            max: Vec3::new(4.0, 2.0, 0.2),
        }
    };
    let min_s = Vec3::new((ox + aabb.min.x) * scale, (oy + aabb.min.y) * scale, if state.flatten_2d { 0.0 } else { (oz + aabb.min.z) * scale });
    let max_s = Vec3::new((ox + aabb.max.x) * scale, (oy + aabb.max.y) * scale, if state.flatten_2d { 0.0 } else { (oz + aabb.max.z) * scale });
    let (ax, ay) = project_stage_point_to_px(&mvp, Vec3::new(min_s.x, max_s.y, max_s.z), w, h)?;
    let (bx, by) = project_stage_point_to_px(&mvp, Vec3::new(max_s.x, min_s.y, max_s.z), w, h)?;
    Some((ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)))
}

#[inline]
fn sor_paint_to_lin_f32(paint: PaintStyle, stops: &[vux_math::GradientStop]) -> [f32; 4] {
    match crate::backend::eval_paint_style(paint, Vec2::new(0.5, 0.5), stops, &[]) {
        Ok(c) => [c.r as f32, c.g as f32, c.b as f32, c.a as f32],
        Err(_) => [0.6, 0.7, 0.85, 1.0],
    }
}

/// Hard triangle budget for Scene 06 (`SCREEN BUILDER`) to keep WASM bump-arena peak < 40 MiB
/// and stay strictly within `MAX_STUDIO_SCENE_F32 / 54` (`48,545` tris).
pub const MAX_BUILDER_SCENE_TRIS: usize = 40_000;

#[derive(Debug, Clone, Copy)]
struct BuilderTessParams {
    eff_tl: usize,
    seg_u: usize,
    seg_v: usize,
    c_segs: usize,
    cap_segs: usize,
    arc_steps: usize,
}

#[inline]
fn compute_builder_tess_params(
    node_count: usize,
    tl: usize,
    mode: TessRenderMode,
) -> BuilderTessParams {
    let base = tl.clamp(1, 4);
    let eff_tl = if node_count > 100 {
        1
    } else if node_count > 56 {
        base.min(2)
    } else if node_count > 28 {
        base.min(3)
    } else {
        base
    };
    if node_count > 140 {
        if mode == TessRenderMode::XRayWire {
            BuilderTessParams {
                eff_tl: 1,
                seg_u: 10,
                seg_v: 6,
                c_segs: 2,
                cap_segs: 3,
                arc_steps: 12,
            }
        } else {
            BuilderTessParams {
                eff_tl: 1,
                seg_u: 12,
                seg_v: 8,
                c_segs: 3,
                cap_segs: 3,
                arc_steps: 14,
            }
        }
    } else {
        BuilderTessParams {
            eff_tl,
            seg_u: 10 + eff_tl * 6,
            seg_v: 7 + eff_tl * 4,
            c_segs: 2 + eff_tl * 2,
            cap_segs: eff_tl + 3,
            arc_steps: 18 + eff_tl * 4,
        }
    }
}

#[inline]
fn estimate_builder_primitive_max_tris(
    geom: &PrimitiveGeom,
    is_flat: bool,
    params: BuilderTessParams,
) -> usize {
    match geom {
        PrimitiveGeom::ExtrudedRoundedRect { .. } => {
            if is_flat {
                10
            } else {
                16 * (params.c_segs.max(2) + 1)
            }
        }
        PrimitiveGeom::RoundedBox { .. } | PrimitiveGeom::QuadPanel { .. } => {
            if is_flat { 10 } else { 20 }
        }
        PrimitiveGeom::Sphere { .. } => {
            if is_flat {
                22
            } else {
                2 * params.seg_u.max(6) * (params.seg_v.max(4) - 1)
            }
        }
        PrimitiveGeom::Torus { .. } => {
            if is_flat {
                56
            } else {
                2 * (params.seg_u + 4).max(8) * params.seg_v.max(8)
            }
        }
        PrimitiveGeom::Capsule { .. } => {
            if is_flat {
                2
            } else {
                2 * params.seg_u.max(8) * (2 * params.cap_segs.max(3) + 1)
            }
        }
        PrimitiveGeom::RationalArc(_) => 2 * params.arc_steps.max(6),
        PrimitiveGeom::ColorSlice2D { .. } => 60,
        PrimitiveGeom::CubicBezier(_) => 68,
        PrimitiveGeom::QuadBezier(_) => 32,
        PrimitiveGeom::Line(_) => 2,
        PrimitiveGeom::Superquadric { .. } => {
            if is_flat {
                10
            } else {
                2 * params.seg_u.max(8) * (params.seg_v.max(6) - 1)
            }
        }
        PrimitiveGeom::Superellipse(_) | PrimitiveGeom::ClosedContour2D { .. } => {
            if is_flat { 10 } else { 20 }
        }
    }
}

fn estimate_builder_scene_tris(
    proj: &ProjectionResult,
    is_flat: bool,
    show_bsp: bool,
    params: BuilderTessParams,
    glyphs: &mut GlyphMeshCache,
) -> usize {
    match proj.target {
        RuntimeTarget::PhysicalOled => return 16_404,
        RuntimeTarget::PhysicalBraille => return 30_744,
        RuntimeTarget::PhysicalPlotter => {
            return if proj.primitives.len() > 32 {
                MAX_BUILDER_SCENE_TRIS
            } else {
                8_192
            };
        }
        RuntimeTarget::AppUi | RuntimeTarget::GamingHud | RuntimeTarget::Cinematic => {}
    }

    let mut total: usize = if proj.target == RuntimeTarget::AppUi {
        if is_flat { 10 } else { 20 }
    } else {
        0
    };
    for p in &proj.primitives {
        total = total.saturating_add(estimate_builder_primitive_max_tris(&p.geom, is_flat, params));
        if total >= MAX_BUILDER_SCENE_TRIS {
            return MAX_BUILDER_SCENE_TRIS;
        }
    }
    for run in &proj.glyph_runs {
        let start = run.start as usize;
        let end = start.saturating_add(run.len as usize).min(proj.positioned_glyphs.len());
        if start >= end {
            continue;
        }
        for g in &proj.positioned_glyphs[start..end] {
            let Some(ch) = char::from_u32(g.codepoint) else {
                continue;
            };
            if ch == ' ' || ch.is_control() {
                continue;
            }
            let g_tris = if ch.is_ascii() {
                glyphs.get_ascii(ch).tris.len()
            } else {
                512
            };
            total = total.saturating_add(g_tris);
            if total >= MAX_BUILDER_SCENE_TRIS {
                return MAX_BUILDER_SCENE_TRIS;
            }
        }
    }
    if show_bsp && !is_flat {
        let gn = (4 + params.eff_tl).max(2);
        total = total.saturating_add(2 * gn * gn);
    }
    total.min(MAX_BUILDER_SCENE_TRIS)
}

/// Tessellates a `ProjectionResult` for `Scene 06: SCREEN BUILDER` across all 6 `RuntimeTarget`s.
#[allow(clippy::too_many_arguments)]
fn tessellate_builder_projection(
    proj: &ProjectionResult,
    graph: &VuxScreenGraph,
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    glyphs: &mut GlyphMeshCache,
    z_explode: f64,
    show_bsp: bool,
    params: BuilderTessParams,
    mode: TessRenderMode,
    eye: Vec3,
    pal: &StudioPalette,
) -> u32 {
    match proj.target {
        RuntimeTarget::PhysicalOled => {
            if let Some(q16) = proj.as_q16_projection() {
                let mut vram = [0u8; 1024];
                if Mono1BitBackend::packed_vram()
                    .render_q16(&q16.input, q16.bsp.as_ref(), &mut vram)
                    .is_ok()
                {
                    tessellate_mono_1bit_oled_preview(
                        col3d,
                        flat_out.as_deref_mut(),
                        &vram,
                        128,
                        64,
                        mode,
                        eye,
                    );
                    return proj.diagnostics.bsp_max_depth as u32;
                }
            }
            emit_stage_box_pub(
                col3d, flat_out, 0.0, 0.0, 0.0, 3.6, 1.8, 0.08,
                [0.05, 0.08, 0.14, 1.0], Some(pal.solid_amber), true, 0.0, mode, eye,
            );
            return proj.diagnostics.bsp_max_depth as u32;
        }
        RuntimeTarget::PhysicalBraille => {
            if let Some(q16) = proj.as_q16_projection() {
                let mut tty_buf = vec![0u8; 8192];
                if let Ok(rep) = BrailleTtyBackend::mono().render_q16(&q16.input, q16.bsp.as_ref(), &mut tty_buf) {
                    tessellate_braille_tty_preview(
                        col3d,
                        flat_out.as_deref_mut(),
                        &tty_buf[..rep.bytes_written],
                        80,
                        24,
                        mode,
                        eye,
                    );
                    return proj.diagnostics.bsp_max_depth as u32;
                }
            }
            emit_stage_box_pub(
                col3d, flat_out, 0.0, 0.0, 0.0, 3.6, 2.0, 0.08,
                [0.02, 0.08, 0.04, 1.0], Some(pal.solid_emerald), true, 0.0, mode, eye,
            );
            return proj.diagnostics.bsp_max_depth as u32;
        }
        RuntimeTarget::PhysicalPlotter => {
            let plotter = if proj.primitives.len() > 64 {
                PlotterHpglBackend {
                    flatten_tol: 0.05,
                    enable_hidden_line_clip: false,
                    ..PlotterHpglBackend::hpgl2()
                }
            } else {
                PlotterHpglBackend::hpgl2()
            };
            if let Ok(vis) = plotter.extract_visible_segments(&proj.as_render_input()) {
                let max_segs = (MAX_BUILDER_SCENE_TRIS.saturating_sub(24)) / 2;
                let segs = &vis.segments[..vis.segments.len().min(max_segs)];
                tessellate_plotter_hpgl_preview(
                    col3d,
                    flat_out,
                    segs,
                    proj.viewport.width as f64,
                    proj.viewport.height as f64,
                    mode,
                    eye,
                );
                return proj.diagnostics.bsp_max_depth as u32;
            }
            return proj.diagnostics.bsp_max_depth as u32;
        }
        RuntimeTarget::AppUi | RuntimeTarget::GamingHud | RuntimeTarget::Cinematic => {}
    }

    let is_flat = flat_out.is_some();
    let scale = compute_graph_stage_scale(graph);
    let z_ex = clamp_finite_f64(z_explode, 0.15, 3.0, 1.35);
    let seg_u = params.seg_u;
    let seg_v = params.seg_v;
    let c_segs = params.c_segs;
    let cap_segs = params.cap_segs;
    let arc_steps = params.arc_steps;
    let mut emitted_tris_ub: usize = 0;

    // Background stage card
    let bg_lin = match vux_math::oklch_to_linear_srgb_clamped(proj.background) {
        Ok(c) => [c.r as f32, c.g as f32, c.b as f32, 1.0],
        Err(_) => [0.02, 0.03, 0.06, 1.0],
    };
    let z_bg = if is_flat { 0.0 } else { -0.42 };
    if proj.target == RuntimeTarget::AppUi {
        let card_tris = if is_flat { 10 } else { 20 };
        if emitted_tris_ub + card_tris <= MAX_BUILDER_SCENE_TRIS {
            emitted_tris_ub += card_tris;
            emit_stage_box_pub(
                col3d,
                flat_out.as_deref_mut(),
                0.0,
                0.0,
                z_bg,
                4.35,
                2.65,
                0.05,
                bg_lin,
                Some([0.22, 0.34, 0.56, 1.0]),
                true,
                0.0,
                mode,
                eye,
            );
        }
    }

    let mut order: Vec<usize> = (0..proj.primitives.len()).collect();
    order.sort_by(|&a, &b| {
        let za = 0.5 * (proj.primitives[a].aabb.min.z + proj.primitives[a].aabb.max.z);
        let zb = 0.5 * (proj.primitives[b].aabb.min.z + proj.primitives[b].aabb.max.z);
        za.total_cmp(&zb).then_with(|| a.cmp(&b))
    });

    for (rank, &idx) in order.iter().enumerate() {
        let p = &proj.primitives[idx];
        let max_prim_tris = estimate_builder_primitive_max_tris(&p.geom, is_flat, params);
        if !matches!(p.geom, PrimitiveGeom::CubicBezier(_))
            && emitted_tris_ub.saturating_add(max_prim_tris) > MAX_BUILDER_SCENE_TRIS
        {
            continue;
        }
        let fill = sor_paint_to_lin_f32(p.material.fill, &proj.gradient_stops);
        let stroke = sor_paint_to_lin_f32(p.material.stroke, &proj.gradient_stops);
        let border = if stroke[3] > 0.05 && p.material.stroke_width > 0.0 {
            Some(stroke)
        } else {
            None
        };
        let opaque = p.material.opaque && fill[3] >= 0.99;
        let z_layer = 0.02 + (rank as f64) * 0.004;
        let map_pt = |v: Vec3| -> Vec3 {
            let wp = p.transform.transform_point(v);
            Vec3::new(
                wp.x * scale,
                wp.y * scale,
                if is_flat { 0.0 } else { wp.z * scale * 2.2 * z_ex + (rank as f64) * 0.003 },
            )
        };

        match p.geom {
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                half_depth_z,
                corner_radius,
                ..
            } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                let rw = (half_extents_xy[0] * 2.0 * scale).max(0.03);
                let rh = (half_extents_xy[1] * 2.0 * scale).max(0.03);
                let rd = (half_depth_z * 2.0 * scale * z_ex).clamp(0.05, 0.22);
                if is_flat {
                    emit_stage_box_pub(
                        col3d,
                        flat_out.as_deref_mut(),
                        c.x,
                        c.y,
                        0.0,
                        rw,
                        rh,
                        rd,
                        if fill[3] > 0.02 { fill } else { stroke },
                        border,
                        opaque,
                        z_layer,
                        mode,
                        eye,
                    );
                } else {
                    let max_cr = (rw.min(rh) * 0.42).max(0.005);
                    let min_cr = 0.02_f64.min(max_cr);
                    tessellate_extruded_rounded_rect(
                        col3d,
                        c,
                        rw * 0.5,
                        rh * 0.5,
                        rd * 0.5,
                        clamp_finite_f64(corner_radius * scale, min_cr, max_cr, min_cr),
                        [0.0, 0.0, 0.0],
                        c_segs,
                        if fill[3] > 0.02 { fill } else { stroke },
                        opaque,
                        mode,
                        eye,
                    );
                }
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                ..
            } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                emit_stage_box_pub(
                    col3d,
                    flat_out.as_deref_mut(),
                    c.x,
                    c.y,
                    c.z,
                    (half_extents.x * 2.0 * scale).max(0.03),
                    (half_extents.y * 2.0 * scale).max(0.03),
                    (half_extents.z * 2.0 * scale * z_ex).clamp(0.05, 0.25),
                    fill,
                    border,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::QuadPanel {
                corners,
                thickness,
                ..
            } => {
                emitted_tris_ub += max_prim_tris;
                let cs = [
                    map_pt(corners[0]),
                    map_pt(corners[1]),
                    map_pt(corners[2]),
                    map_pt(corners[3]),
                ];
                let use_col = if fill[3] > 0.02 { fill } else { stroke };
                tessellate_quad_panel_slab_3d(
                    col3d,
                    flat_out.as_deref_mut(),
                    cs,
                    (thickness * scale * 2.0 * z_ex).max(0.06),
                    use_col,
                    border,
                    opaque,
                    p.material.opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::Sphere { center, radius } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                let r = (radius * scale).max(0.12);
                let col = if fill[3] > 0.02 { fill } else { stroke };
                if let Some(buf) = flat_out.as_deref_mut() {
                    let segs = 22usize;
                    let nf = [0.0f32, 0.0, 1.0];
                    for i in 0..segs {
                        let a0 = (i as f64 / segs as f64) * 2.0 * PI;
                        let a1 = ((i + 1) as f64 / segs as f64) * 2.0 * PI;
                        let (s0, c0) = sin_cos_f64(a0);
                        let (s1, c1) = sin_cos_f64(a1);
                        buf.push_tri(
                            [c.x as f32, c.y as f32, 0.0],
                            [(c.x + c0 * r) as f32, (c.y + s0 * r) as f32, 0.0],
                            [(c.x + c1 * r) as f32, (c.y + s1 * r) as f32, 0.0],
                            nf,
                            nf,
                            nf,
                            col,
                            0.25,
                            1.0,
                            0.25,
                            opaque,
                            LAYER_SCENE_SOLID,
                        );
                    }
                } else {
                    tessellate_sphere(col3d, c, r, seg_u, seg_v, col, opaque, mode, eye);
                }
            }
            PrimitiveGeom::Torus {
                center,
                major_r,
                minor_r,
                ..
            } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                let maj = (major_r * scale).max(0.18);
                let min_r = (minor_r * scale).max(0.055);
                let col = if fill[3] > 0.02 { fill } else { stroke };
                if let Some(buf) = flat_out.as_deref_mut() {
                    let segs = 28usize;
                    let nf = [0.0f32, 0.0, 1.0];
                    let r_in = (maj - min_r).max(0.02);
                    let r_out = maj + min_r;
                    for i in 0..segs {
                        let a0 = (i as f64 / segs as f64) * 2.0 * PI;
                        let a1 = ((i + 1) as f64 / segs as f64) * 2.0 * PI;
                        let (s0, c0) = sin_cos_f64(a0);
                        let (s1, c1) = sin_cos_f64(a1);
                        let i0 = [(c.x + c0 * r_in) as f32, (c.y + s0 * r_in) as f32, 0.0];
                        let o0 = [(c.x + c0 * r_out) as f32, (c.y + s0 * r_out) as f32, 0.0];
                        let o1 = [(c.x + c1 * r_out) as f32, (c.y + s1 * r_out) as f32, 0.0];
                        let i1 = [(c.x + c1 * r_in) as f32, (c.y + s1 * r_in) as f32, 0.0];
                        buf.push_tri(i0, o0, o1, nf, nf, nf, col, 0.4, 1.0, 0.35, opaque, LAYER_SCENE_SOLID);
                        buf.push_tri(i0, o1, i1, nf, nf, nf, col, 0.35, 0.4, 1.0, opaque, LAYER_SCENE_SOLID);
                    }
                } else {
                    tessellate_torus(
                        col3d,
                        c,
                        maj,
                        min_r,
                        [PI * 0.5, 0.0, 0.0],
                        seg_u + 4,
                        seg_v.max(8),
                        col,
                        opaque,
                        mode,
                        eye,
                    );
                }
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                emitted_tris_ub += max_prim_tris;
                let pa = map_pt(a);
                let pb = map_pt(b);
                let r = (radius * scale).max(0.04);
                let col = if fill[3] > 0.02 { fill } else { stroke };
                if is_flat {
                    let d = pb - pa;
                    let len = vux_math::sqrt_f64(d.x * d.x + d.y * d.y).max(1.0e-5);
                    let perp = Vec3::new(-d.y / len, d.x / len, 0.0) * r;
                    emit_stage_quad_pub(
                        col3d,
                        flat_out.as_deref_mut(),
                        pa - perp,
                        pb - perp,
                        pb + perp,
                        pa + perp,
                        Vec3::Z,
                        col,
                        opaque,
                        LAYER_SCENE_SOLID,
                        z_layer,
                        false,
                        mode,
                        eye,
                    );
                } else {
                    tessellate_capsule(col3d, pa, pb, r, seg_u.max(8), cap_segs, col, opaque, mode, eye);
                }
            }
            PrimitiveGeom::RationalArc(arc) => {
                emitted_tris_ub += max_prim_tris;
                let col = if stroke[3] > 0.02 { stroke } else { fill };
                tessellate_rational_arc_3d(
                    col3d,
                    flat_out.as_deref_mut(),
                    map_pt(arc.p0),
                    map_pt(arc.p1),
                    map_pt(arc.p2),
                    arc.w0,
                    arc.w1,
                    arc.w2,
                    arc_steps,
                    (p.material.stroke_width * scale).clamp(0.025, 0.07),
                    col,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                tessellate_color_slice_2d(
                    col3d,
                    flat_out.as_deref_mut(),
                    c.x,
                    c.y,
                    c.z + if is_flat { 0.0 } else { 0.03 },
                    half_extents.x * scale,
                    half_extents.y * scale,
                    hue_rad,
                    z_layer + 0.002,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::CubicBezier(cb) => {
                let a = map_pt(cb.p0);
                let b = map_pt(cb.p1);
                let c = map_pt(cb.p2);
                let d = map_pt(cb.p3);
                let col = if stroke[3] > 0.02 { stroke } else { fill };
                let steps = 16usize;
                let mut spine = Vec::with_capacity(steps + 1);
                for s in 0..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let c0 = mt * mt * mt;
                    let c1 = 3.0 * mt * mt * t;
                    let c2 = 3.0 * mt * t * t;
                    let c3 = t * t * t;
                    spine.push(Vec2::new(
                        c0 * a.x + c1 * b.x + c2 * c.x + c3 * d.x,
                        c0 * a.y + c1 * b.y + c2 * c.y + c3 * d.y,
                    ));
                }
                let hw = (p.material.stroke_width * scale).clamp(0.02, 0.055);
                let poly = build_closed_band_outline(&spine, hw, hw);
                let tris = triangulate_closed_contours_2d(&[poly]);
                if emitted_tris_ub.saturating_add(tris.len()) <= MAX_BUILDER_SCENE_TRIS {
                    emitted_tris_ub += tris.len();
                    for [u, v, wv] in tris {
                        if let Some(buf) = flat_out.as_deref_mut() {
                            let nf = [0.0f32, 0.0, 1.0];
                            buf.push_tri([u.x as f32, u.y as f32, 0.0], [v.x as f32, v.y as f32, 0.0], [wv.x as f32, wv.y as f32, 0.0], nf, nf, nf, col, 0.8, 0.8, 0.8, opaque, LAYER_GLYPH);
                        } else {
                            col3d.add_tri_layered(Vec3::new(u.x, u.y, a.z), Vec3::new(v.x, v.y, a.z), Vec3::new(wv.x, wv.y, a.z), Vec3::Z, Vec3::Z, Vec3::Z, col, 0.8, 0.8, 0.8, opaque, LAYER_GLYPH, false, mode, eye, z_layer);
                        }
                    }
                }
            }
            PrimitiveGeom::QuadBezier(q) => {
                emitted_tris_ub += max_prim_tris;
                let a = map_pt(q.p0);
                let b = map_pt(q.p1);
                let c = map_pt(q.p2);
                let col = if stroke[3] > 0.02 { stroke } else { fill };
                tessellate_rational_arc_3d(
                    col3d,
                    flat_out.as_deref_mut(),
                    a,
                    b,
                    c,
                    1.0,
                    1.0,
                    1.0,
                    16,
                    (p.material.stroke_width * scale).clamp(0.02, 0.055),
                    col,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::Line(l) => {
                let a = map_pt(l.p0);
                let b = map_pt(l.p1);
                let col = if stroke[3] > 0.02 { stroke } else { fill };
                let d = b - a;
                let len = vux_math::sqrt_f64(d.x * d.x + d.y * d.y);
                if len > 1.0e-5 {
                    emitted_tris_ub += max_prim_tris;
                    let hw = (p.material.stroke_width * scale).clamp(0.015, 0.05);
                    let perp = Vec3::new(-d.y / len, d.x / len, 0.0) * hw;
                    emit_stage_quad_pub(
                        col3d,
                        flat_out.as_deref_mut(),
                        a - perp,
                        b - perp,
                        b + perp,
                        a + perp,
                        Vec3::Z,
                        col,
                        opaque,
                        LAYER_GLYPH,
                        z_layer,
                        false,
                        mode,
                        eye,
                    );
                }
            }
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                ..
            } => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(center);
                let col = if fill[3] > 0.02 { fill } else { stroke };
                if is_flat {
                    emit_stage_box_pub(
                        col3d,
                        flat_out.as_deref_mut(),
                        c.x,
                        c.y,
                        0.0,
                        semi_axes.x * 2.0 * scale,
                        semi_axes.y * 2.0 * scale,
                        0.04,
                        col,
                        border,
                        opaque,
                        z_layer,
                        mode,
                        eye,
                    );
                } else {
                    tessellate_superquadric(
                        col3d,
                        c,
                        semi_axes * scale,
                        eps1,
                        eps2,
                        [0.0, 0.0, 0.0],
                        seg_u,
                        seg_v,
                        col,
                        opaque,
                        mode,
                        eye,
                    );
                }
            }
            PrimitiveGeom::Superellipse(se) => {
                emitted_tris_ub += max_prim_tris;
                let c = map_pt(se.center);
                emit_stage_box_pub(
                    col3d,
                    flat_out.as_deref_mut(),
                    c.x,
                    c.y,
                    c.z,
                    se.a * 2.0 * scale,
                    se.b * 2.0 * scale,
                    0.04,
                    if fill[3] > 0.02 { fill } else { stroke },
                    border,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
            PrimitiveGeom::ClosedContour2D { z_center, .. } => {
                emitted_tris_ub += max_prim_tris;
                let aabb_c = p.aabb.center();
                let c = map_pt(Vec3::new(aabb_c.x, aabb_c.y, z_center));
                let ext = p.aabb.max - p.aabb.min;
                emit_stage_box_pub(
                    col3d,
                    flat_out.as_deref_mut(),
                    c.x,
                    c.y,
                    c.z,
                    (ext.x * scale).max(0.05),
                    (ext.y * scale).max(0.05),
                    0.04,
                    if fill[3] > 0.02 { fill } else { stroke },
                    border,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
        }
    }

    // Emit analytical glyph runs within the hard triangle budget
    let base_text_z = 0.04 + (proj.primitives.len() as f64) * 0.004;
    'glyph_loop: for (r_idx, run) in proj.glyph_runs.iter().enumerate() {
        let start = run.start as usize;
        let end = start.saturating_add(run.len as usize).min(proj.positioned_glyphs.len());
        if start >= end {
            continue;
        }
        let col = match vux_math::oklch_to_linear_srgb_clamped(run.color) {
            Ok(c) => [c.r as f32, c.g as f32, c.b as f32, c.a.max(0.95) as f32],
            Err(_) => [0.95, 0.97, 1.0, 1.0],
        };
        for g in &proj.positioned_glyphs[start..end] {
            let Some(ch) = char::from_u32(g.codepoint) else {
                continue;
            };
            if ch == ' ' || ch.is_control() {
                continue;
            }
            let g_tris = if ch.is_ascii() {
                glyphs.get_ascii(ch).tris.len()
            } else {
                512
            };
            if emitted_tris_ub.saturating_add(g_tris) > MAX_BUILDER_SCENE_TRIS {
                break 'glyph_loop;
            }
            emitted_tris_ub += g_tris;
            let lp = run.transform.transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
            let wx = lp.x * scale;
            let wy = lp.y * scale;
            let wz = if is_flat {
                0.0
            } else {
                lp.z * scale * 2.2 * z_ex + 0.08 + (r_idx as f64) * 0.002
            };
            let cap_h = (g.scale * 0.72 * scale).clamp(0.035, 0.34);
            if let Some(buf) = flat_out.as_deref_mut() {
                glyphs.emit_codepoint_flat_world(buf, ch, wx, wy, cap_h, col);
            } else {
                glyphs.emit_codepoint_3d(col3d, ch, wx, wy, wz, cap_h, col, base_text_z + 0.1, mode, eye);
            }
        }
    }

    if show_bsp && !is_flat {
        let gn = (4 + params.eff_tl).max(2);
        let bsp_tris = 2 * gn * gn;
        if emitted_tris_ub.saturating_add(bsp_tris) <= MAX_BUILDER_SCENE_TRIS {
            tessellate_bsp_plane(
                col3d,
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::X,
                Vec3::Y,
                1.85,
                1.15,
                gn,
                pal.bsp_plane_a,
                mode,
                eye,
            );
        }
    }

    proj.diagnostics.bsp_max_depth as u32
}

/// Executes one complete deterministic pure-Rust VectorUX Studio frame (backwards-compatible wrapper).
pub fn studio_render_frame(
    state: &mut StudioState,
    width: f32,
    height: f32,
    dt_sec: f32,
) -> StudioFrameOutput {
    studio_render_frame_with_builder(state, width, height, dt_sec, None, None)
}

/// Executes one complete deterministic pure-Rust VectorUX Studio frame with optional live compiled
/// `vux-html` Scene IR input for Scene 05 (`LIVE HTML -> 3D`).
pub fn studio_render_frame_with_html(
    state: &mut StudioState,
    width: f32,
    height: f32,
    dt_sec: f32,
    live_html: Option<&LiveHtmlSceneInput<'_>>,
) -> StudioFrameOutput {
    studio_render_frame_with_builder(state, width, height, dt_sec, live_html, None)
}

/// Executes one complete deterministic pure-Rust VectorUX Studio frame with optional live HTML
/// AND optional mutable `ScreenBuilderSession` for Scene 06 (`SCREEN BUILDER`).
pub fn studio_render_frame_with_builder(
    state: &mut StudioState,
    width: f32,
    height: f32,
    dt_sec: f32,
    live_html: Option<&LiveHtmlSceneInput<'_>>,
    builder: Option<&mut ScreenBuilderSession>,
) -> StudioFrameOutput {
    studio_render_frame_with_ui_cache(state, width, height, dt_sec, live_html, builder, None)
}

/// Renders one complete Studio frame, optionally caching the static UI triangle prefix in
/// caller-owned persistent metadata (`StudioUiStaticCacheMeta`). When `ui_cache` hits,
/// `out.ui` contains ONLY the dynamic tail (`ui_dyn`) so WebGL2 uploads via `gl.bufferSubData`.
pub fn studio_render_frame_with_ui_cache(
    state: &mut StudioState,
    width: f32,
    height: f32,
    dt_sec: f32,
    live_html: Option<&LiveHtmlSceneInput<'_>>,
    mut builder: Option<&mut ScreenBuilderSession>,
    ui_cache: Option<&mut StudioUiStaticCacheMeta>,
) -> StudioFrameOutput {
    let w = clamp_finite_f64(width as f64, 320.0, 8192.0, 1280.0);
    let h = clamp_finite_f64(height as f64, 240.0, 8192.0, 720.0);
    state.viewport_w = w as f32;
    state.viewport_h = h as f32;
    state.zoom = clamp_finite_f32(state.zoom, 0.5, 6.0, 1.0);
    state.pitch = clamp_finite_f32(state.pitch, -1.25, 1.25, 0.22);
    state.yaw = clamp_finite_f32(state.yaw, -10000.0, 10000.0, 0.36);
    state.anim_time = clamp_finite_f32(state.anim_time, -10000.0, 10000.0, 0.0);
    state.stiefel_t = clamp_finite_f32(state.stiefel_t, 0.0, core::f32::consts::TAU, 0.45);
    state.wire_width = clamp_finite_f32(state.wire_width, 0.8, 2.6, 1.35);
    state.z_explode = clamp_finite_f32(state.z_explode, 0.15, 3.0, 1.35);
    state.fps = clamp_finite_f32(state.fps, 1.0, 240.0, 60.0);

    let dt = clamp_finite_f64(dt_sec as f64, 0.0, 0.05, 0.0);
    if dt > 1.0e-5 {
        let inst_fps = clamp_finite_f64(1.0 / dt, 1.0, 240.0, 60.0) as f32;
        state.fps = state.fps * 0.90 + inst_fps * 0.10;
    }
    if state.auto_orbit && !state.flatten_2d && dt > 0.0 {
        state.anim_time = clamp_finite_f32(state.anim_time + dt as f32, -10000.0, 10000.0, 0.0);
        state.yaw = clamp_finite_f32(state.yaw + (dt * 0.28) as f32, -10000.0, 10000.0, 0.36);
        if state.scene_index == 1 {
            let mut next_t = state.stiefel_t as f64 + dt * 0.32;
            if next_t >= 2.0 * PI {
                next_t -= 2.0 * PI;
            }
            state.stiefel_t = clamp_finite_f32(next_t as f32, 0.0, core::f32::consts::TAU, 0.45);
        }
    }

    let shader = ShaderPreset::from_u32(state.shader_preset);
    let pal = StudioPalette::for_shader(state.shader_preset);
    let web_mode = pal.web_mode;
    let mode = TessRenderMode::from_u32(state.render_mode);
    let tl = state.tess_level.clamp(1, 4) as usize;
    let seg_u = 10 + tl * 6;
    let seg_v = 7 + tl * 4;
    let corner_segs = 2 + tl * 2;
    let t = state.anim_time as f64;
    let mut glyphs = GlyphMeshCache::new(state.font_style);
    let font_master = VectorFontMaster::from_id(state.font_style);

    let dist = 5.4 / (state.zoom as f64).clamp(0.5, 6.0);
    let (sp, cp) = sin_cos_f64(state.pitch as f64);
    let (sy, cy) = sin_cos_f64(state.yaw as f64);
    let eye = if state.flatten_2d {
        Vec3::new(0.0, 0.0, 6.0)
    } else {
        Vec3::new(cp * sy * dist, sp * dist, cp * cy * dist)
    };
    let cam_basis = compute_camera_basis(state, w, h, eye);

    // 1. Tessellate active scene (3D BSP OR O(N) Zero-Sort 2D Flatten!)
    let in_builder = state.builder_active || state.scene_index == 5;

    let mut fallback_session: Option<ScreenBuilderSession> = if in_builder && builder.is_none() {
        Some(ScreenBuilderSession::from_preset(state.active_preset))
    } else {
        None
    };

    let (builder_proj, builder_params, scene_cap, col3d_cap) = if in_builder {
        let sess_ref = builder
            .as_deref_mut()
            .or(fallback_session.as_mut())
            .expect("builder session present");
        let target = runtime_target_from_u32(state.preview_target);
        if let Ok(proj) = project_screen(&sess_ref.graph, target, t, state.active_state_id) {
            sess_ref.last_diagnostics = proj.diagnostics.clone();
            sess_ref.last_sor_sha256 = proj.sor_sha256;
            sess_ref.last_proj_sha256 = proj.projection_sha256;
            sess_ref.last_braille_bytes = proj.diagnostics.braille_estimated_bytes;
            let params = compute_builder_tess_params(sess_ref.graph.nodes.len(), tl, mode);
            let est = estimate_builder_scene_tris(
                &proj,
                state.flatten_2d,
                state.show_bsp_planes,
                params,
                &mut glyphs,
            );
            let cap = if sess_ref.graph.nodes.len() > 32 || est > 4096 {
                est.clamp(4096, MAX_BUILDER_SCENE_TRIS)
            } else {
                4096
            };
            let c3d_cap = if state.flatten_2d { 0 } else { cap };
            (Some(proj), params, cap, c3d_cap)
        } else {
            (None, compute_builder_tess_params(0, tl, mode), 4096, 4096)
        }
    } else {
        (None, compute_builder_tess_params(0, tl, mode), 4096, 4096)
    };

    let mut scene = TriBuffer::with_capacity_tris(scene_cap);
    let mut col3d = Scene3DTessellator::with_capacity(col3d_cap);
    let mut sort_bypassed = false;

    let bsp_max_depth = if in_builder {
        let sess_ref = builder
            .as_deref()
            .or(fallback_session.as_ref())
            .expect("builder session present");
        if let Some(ref proj) = builder_proj {
            let flat_arg = if state.flatten_2d {
                sort_bypassed = true;
                Some(&mut scene)
            } else {
                None
            };
            let d = tessellate_builder_projection(
                proj,
                &sess_ref.graph,
                &mut col3d,
                flat_arg,
                &mut glyphs,
                state.z_explode as f64,
                state.show_bsp_planes,
                builder_params,
                mode,
                eye,
                &pal,
            );
            if !state.flatten_2d {
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
            }
            d
        } else {
            0
        }
    } else {
        match state.scene_index % STUDIO_SCENE_COUNT {
            0 => {
                // Scene 01: Precision Machined CAD Optical Gimbal Assembly (grounded flat on Y = -1.55)
                let anodized = pal.solid_slate;
                let gunmetal = pal.solid_indigo;
                let steel = pal.solid_cyan;
                let brass = pal.solid_amber;
                let ring_u = (12 + tl * 4).min(26);
                let ring_v = (6 + tl * 2).min(12);
                let cyl_u = (8 + tl * 2).min(16);
                let sq_u = (10 + tl * 3).min(20);
                let sq_v = (7 + tl * 2).min(13);
                let c_s = (tl + 1).min(4);

                // 1. Horizontal stepped pedestal base (`tessellate_torus` lies flat in XZ plane at rot=[0,0,0])
                let s0 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, -1.45, 0.0), 0.84, 0.10,
                    [0.0, 0.0, 0.0], ring_u + 2, ring_v,
                    gunmetal, true, mode, eye,
                );
                tessellate_cylinder(
                    &mut col3d, Vec3::new(0.0, -1.50, 0.0), Vec3::new(0.0, -1.28, 0.0), 0.62,
                    cyl_u + 4, anodized, LAYER_SCENE_ANODIZED, true, mode, eye,
                );
                col3d.set_range_layer(s0, LAYER_SCENE_ANODIZED);

                let s1 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, -1.24, 0.0), 0.34, 0.045,
                    [0.0, 0.0, 0.0], ring_u, ring_v.saturating_sub(1).max(6),
                    brass, true, mode, eye,
                );
                // 4 machined brass pedestal alignment pins at 45-degree corners
                for &(bx, bz) in &[(-0.56, -0.56), (0.56, -0.56), (-0.56, 0.56), (0.56, 0.56)] {
                    tessellate_cylinder(
                        &mut col3d, Vec3::new(bx, -1.42, bz), Vec3::new(bx, -1.33, bz), 0.036,
                        8, brass, LAYER_SCENE_ACCENT, true, mode, eye,
                    );
                }
                col3d.set_range_layer(s1, LAYER_SCENE_ACCENT);

                tessellate_cylinder(
                    &mut col3d, Vec3::new(0.0, -1.22, 0.0), Vec3::new(0.0, -1.04, 0.0), 0.145,
                    cyl_u, steel, LAYER_SCENE_SOLID, true, mode, eye,
                );

                // 2. Machined U-shaped yoke fork (`hx=1.28` -> spans [-1.28, +1.28] flush with pillars at +/-1.18)
                let s2 = col3d.tri_len();
                tessellate_extruded_rounded_rect(
                    &mut col3d, Vec3::new(0.0, -1.04, 0.0), 1.28, 0.068, 0.095, 0.030,
                    [0.0, 0.0, 0.0], c_s, gunmetal, true, mode, eye,
                );
                col3d.set_range_layer(s2, LAYER_SCENE_ANODIZED);

                tessellate_cylinder(
                    &mut col3d, Vec3::new(-1.18, -1.02, 0.0), Vec3::new(-1.18, 0.16, 0.0), 0.072,
                    cyl_u, steel, LAYER_SCENE_SOLID, true, mode, eye,
                );
                tessellate_cylinder(
                    &mut col3d, Vec3::new(1.18, -1.02, 0.0), Vec3::new(1.18, 0.16, 0.0), 0.072,
                    cyl_u, steel, LAYER_SCENE_SOLID, true, mode, eye,
                );

                let s3 = col3d.tri_len();
                // Trunnion axles connecting upright yoke pillars (+/-1.18) directly into outer brass ring (R=0.96)
                tessellate_cylinder(
                    &mut col3d, Vec3::new(-1.32, 0.10, 0.0), Vec3::new(-0.98, 0.10, 0.0), 0.056,
                    cyl_u, brass, LAYER_SCENE_ACCENT, true, mode, eye,
                );
                tessellate_cylinder(
                    &mut col3d, Vec3::new(0.98, 0.10, 0.0), Vec3::new(1.32, 0.10, 0.0), 0.056,
                    cyl_u, brass, LAYER_SCENE_ACCENT, true, mode, eye,
                );
                // 3. Upright outer brushed-brass gimbal ring (bottom at -0.922, clearing yoke top -0.972 cleanly!)
                let pitch_osc = sin_f64(t * 0.45) * 0.14;
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.10, 0.0), 0.96, 0.062,
                    [PI * 0.5 + 0.14 + pitch_osc, 0.0, 0.0], ring_u + 4, ring_v,
                    brass, true, mode, eye,
                );
                col3d.set_range_layer(s3, LAYER_SCENE_ACCENT);

                // 4. Upright inner machined-steel gimbal ring + vertical precision cross axle
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.10, 0.0), 0.68, 0.050,
                    [PI * 0.5 + 0.22 + pitch_osc * 0.6, 0.52 + t * 0.36, 0.0], ring_u + 2, ring_v,
                    steel, true, mode, eye,
                );
                tessellate_capsule(
                    &mut col3d, Vec3::new(0.0, -0.56, 0.0), Vec3::new(0.0, 0.76, 0.0), 0.028,
                    cyl_u.min(10), 3, steel, true, mode, eye,
                );

                // 5. Bead-blasted anodized precision optical core + offset equatorial brass bezel (zero grazing!)
                let s4 = col3d.tri_len();
                tessellate_superquadric(
                    &mut col3d, Vec3::new(0.0, 0.10, 0.0), Vec3::new(0.36, 0.36, 0.36), 0.60, 0.60,
                    [0.18 + pitch_osc, 0.35 + t * 0.24, 0.0], sq_u, sq_v,
                    anodized, true, mode, eye,
                );
                col3d.set_range_layer(s4, LAYER_SCENE_ANODIZED);

                let s5 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.10, 0.0), 0.435, 0.025,
                    [0.18 + pitch_osc, 0.35 + t * 0.24, 0.0], ring_u.saturating_sub(2).max(12), ring_v.saturating_sub(2).max(6),
                    brass, true, mode, eye,
                );
                col3d.set_range_layer(s5, LAYER_SCENE_ACCENT);

                if state.show_bsp_planes {
                    tessellate_bsp_plane(
                        &mut col3d, Vec3::new(0.0, 0.10, 0.0), Vec3::Z, Vec3::Y,
                        1.55, 1.15, 4 + tl, pal.bsp_plane_a, mode, eye,
                    );
                }
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                let proxies = [
                    proxy_sphere_prim(1, Vec3::new(0.0, -1.38, 0.0), 0.88),
                    proxy_sphere_prim(2, Vec3::new(0.0, 0.08, 0.0), 1.05),
                    proxy_sphere_prim(3, Vec3::new(-1.18, -0.35, 0.0), 0.55),
                    proxy_sphere_prim(4, Vec3::new(1.18, -0.35, 0.0), 0.55),
                    proxy_sphere_prim(5, Vec3::new(0.0, -0.84, 0.0), 1.22),
                ];
                RenderBsp3D::build_static(&proxies, 2.5).map(|b| b.max_depth as u32).unwrap_or(2)
            }
            1 => {
                let d = build_stiefel_16d_scene(
                    &mut col3d, state.stiefel_t as f64, t, seg_u, seg_v, tl,
                    state.show_bsp_planes, &pal, mode, eye,
                );
                let sb = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.0, 0.0), 1.66, 0.028,
                    [0.36 + sin_f64(t * 0.25) * 0.14, 0.24, 0.0], seg_u + 4, seg_v.max(7),
                    pal.solid_amber, true, mode, eye,
                );
                col3d.set_range_layer(sb, LAYER_SCENE_ACCENT);
                let sp0 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, -1.46, 0.0), 0.78, 0.068,
                    [0.0, 0.0, 0.0], seg_u + 2, seg_v.max(7),
                    pal.solid_indigo, true, mode, eye,
                );
                col3d.set_range_layer(sp0, LAYER_SCENE_ANODIZED);
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                d
            }
            2 => {
                let csteps = 1 + tl * 2;
                let ry_osc = sin_f64(t * 0.45) * 0.22;
                let sg0 = col3d.tri_len();
                tessellate_vux_font_mode2_glyph_3d(
                    &mut col3d, 'O', 650, Vec3::new(-1.28, 0.14, 0.24), 1.55, 0.14,
                    [0.08, ry_osc, 0.0], csteps, pal.solid_amber, true, mode, eye,
                );
                col3d.set_range_layer(sg0, LAYER_SCENE_ACCENT);
                tessellate_vux_font_mode2_glyph_3d(
                    &mut col3d, 'V', 650, Vec3::new(-0.42, 0.14, 0.46), 1.35, 0.11,
                    [0.05, ry_osc * 0.8, 0.0], csteps, pal.solid_cyan, true, mode, eye,
                );
                tessellate_vux_font_mode2_glyph_3d(
                    &mut col3d, 'H', 650, Vec3::new(0.36, 0.14, 0.46), 1.35, 0.11,
                    [0.05, ry_osc * 0.8, 0.0], csteps, pal.solid_cyan, true, mode, eye,
                );
                let sg1 = col3d.tri_len();
                tessellate_vux_font_mode2_glyph_3d(
                    &mut col3d, '8', 650, Vec3::new(1.22, 0.14, 0.24), 1.55, 0.14,
                    [0.08, -ry_osc, 0.0], csteps, pal.solid_coral, true, mode, eye,
                );
                col3d.set_range_layer(sg1, LAYER_SCENE_ACCENT);
                let sg2 = col3d.tri_len();
                tessellate_extruded_rounded_rect(
                    &mut col3d, Vec3::new(0.0, 0.08, -0.58), 2.18, 1.18, 0.07, 0.12,
                    [0.04, 0.0, 0.0], corner_segs, pal.solid_slate, true, mode, eye,
                );
                tessellate_extruded_rounded_rect(
                    &mut col3d, Vec3::new(0.0, -1.46, 0.0), 1.85, 0.06, 0.30, 0.03,
                    [0.0, 0.0, 0.0], corner_segs, pal.solid_indigo, true, mode, eye,
                );
                col3d.set_range_layer(sg2, LAYER_SCENE_ANODIZED);
                if state.show_bsp_planes {
                    tessellate_bsp_plane(
                        &mut col3d, Vec3::new(0.0, -1.02, 0.0), Vec3::X, Vec3::Z,
                        2.2, 1.3, 4 + tl, pal.bsp_plane_a, mode, eye,
                    );
                }
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                3
            }
            3 => {
                // Scene 04: OCCLUSION LAB (exact geometry preserved for E2E ROI occlusion verification)
                let so0 = col3d.tri_len();
                tessellate_extruded_rounded_rect(
                    &mut col3d, Vec3::new(-0.62, 0.08, 1.15), 0.82, 0.66, 0.06, 0.14,
                    [0.03, 0.10, 0.0], corner_segs, pal.solid_slate, true, mode, eye,
                );
                col3d.set_range_layer(so0, LAYER_SCENE_ANODIZED);
                let so1 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.12, 0.05, 0.05), 0.78, 0.22,
                    [0.45 + t * 0.35, 0.55 + t * 0.45, 0.0], seg_u + 6, seg_v.max(8),
                    pal.solid_amber, true, mode, eye,
                );
                col3d.set_range_layer(so1, LAYER_SCENE_ACCENT);
                tessellate_sphere(
                    &mut col3d, Vec3::new(0.62, -0.15, -0.68), 0.62, seg_u, seg_v,
                    pal.solid_coral, true, mode, eye,
                );
                tessellate_superquadric(
                    &mut col3d, Vec3::new(-0.88, -0.22, -0.82), Vec3::new(0.58, 0.54, 0.52), 0.45, 0.45,
                    [0.2, t * 0.4, 0.1], seg_u, seg_v, pal.solid_emerald, true, mode, eye,
                );
                if state.show_bsp_planes {
                    tessellate_bsp_plane(
                        &mut col3d, Vec3::new(0.62, 0.12, 1.48), Vec3::new(1.0, 0.0, -0.15), Vec3::Y,
                        0.86, 0.82, 4 + tl, pal.bsp_plane_b, mode, eye,
                    );
                }
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                let proxies = [
                    proxy_sphere_prim(1, Vec3::new(-0.62, 0.08, 1.15), 0.7),
                    proxy_sphere_prim(2, Vec3::new(0.12, 0.05, 0.05), 0.8),
                    proxy_sphere_prim(3, Vec3::new(0.62, -0.15, -0.68), 0.62),
                    proxy_sphere_prim(4, Vec3::new(-0.88, -0.22, -0.82), 0.58),
                ];
                RenderBsp3D::build_static(&proxies, 2.5).map(|b| b.max_depth as u32).unwrap_or(2)
            }
            4 => {
                if let Some(html) = live_html {
                    state.live_html_rev = html.rev;
                    state.live_dom_nodes = html.dom_node_count;
                    state.live_aria_nodes = html.aria_node_count;
                    if state.flatten_2d {
                        sort_bypassed = true;
                        tessellate_live_html_scene(
                            html, &mut col3d, Some(&mut scene), &mut glyphs,
                            state.z_explode as f64, state.show_bsp_planes, state.show_aria,
                            web_mode, mode, eye,
                        );
                    } else {
                        tessellate_live_html_scene(
                            html, &mut col3d, None, &mut glyphs,
                            state.z_explode as f64, state.show_bsp_planes, state.show_aria,
                            web_mode, mode, eye,
                        );
                        col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                    }
                    html.bsp_max_depth
                } else if state.flatten_2d {
                    sort_bypassed = true;
                    build_builtin_html_fallback(
                        &mut col3d, Some(&mut scene), &mut glyphs, state.z_explode as f64,
                        state.live_html_rev, web_mode, mode, eye,
                    )
                } else {
                    let d = build_builtin_html_fallback(
                        &mut col3d, None, &mut glyphs, state.z_explode as f64,
                        state.live_html_rev, web_mode, mode, eye,
                    );
                    col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                    d
                }
            }
            _ => {
                // Scene 07: LUMINA 3DGS Photometric Turntable Scan (flat dual-ring CAD plinth + caliper rings + 1,640 EWA splats)
                let sl0 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, -1.46, 0.0), 1.44, 0.072,
                    [0.0, 0.0, 0.0], seg_u + 8, seg_v.max(8),
                    pal.solid_indigo, true, mode, eye,
                );
                tessellate_cylinder(
                    &mut col3d, Vec3::new(0.0, -1.52, 0.0), Vec3::new(0.0, -1.32, 0.0), 0.44,
                    seg_u, pal.solid_slate, LAYER_SCENE_ANODIZED, true, mode, eye,
                );
                col3d.set_range_layer(sl0, LAYER_SCENE_ANODIZED);

                let sl1 = col3d.tri_len();
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, -1.41, 0.0), 1.00, 0.038,
                    [0.0, 0.0, 0.0], seg_u + 6, seg_v.max(7),
                    pal.solid_amber, true, mode, eye,
                );
                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.06, 0.0), 1.66, 0.022,
                    [PI * 0.5, t * 0.14, 0.0], seg_u + 8, seg_v.max(6),
                    pal.solid_amber, true, mode, eye,
                );
                col3d.set_range_layer(sl1, LAYER_SCENE_ACCENT);

                tessellate_torus(
                    &mut col3d, Vec3::new(0.0, 0.06, 0.0), 1.60, 0.018,
                    [0.16, -t * 0.10, 0.12], seg_u + 8, seg_v.max(6),
                    pal.solid_cyan, true, mode, eye,
                );

                if state.show_bsp_planes {
                    tessellate_bsp_plane(
                        &mut col3d, Vec3::new(0.0, 0.06, 0.0), Vec3::X, Vec3::Z,
                        1.70, 1.70, 4 + tl, pal.bsp_plane_a, mode, eye,
                    );
                }
                col3d.flush_back_to_front_with_eye_z(eye.z, &mut scene);
                let proxies = [
                    proxy_sphere_prim(1, Vec3::new(0.0, -1.42, 0.0), 1.42),
                    proxy_sphere_prim(2, Vec3::new(0.0, 0.06, 0.0), 1.68),
                ];
                RenderBsp3D::build_static(&proxies, 2.5).map(|b| b.max_depth as u32).unwrap_or(2)
            }
        }
    };

    // 1B. Project deterministic 0-Byte Z-Buffer EWA 3D Gaussian Splats
    let (splats, splat_count) = build_and_project_studio_splats(state, &cam_basis, w, h, t, in_builder);

    // 2. Tessellate 100% Pure-Vector Industrial CAD UI (Static Prefix Cached + Dynamic Tail)
    let mobile = w < 768.0;
    let mob_geom = mobile_panel_geom(w, h);
    let dock_y = 46.0;
    let dock_h = (h - 72.0).max(160.0);
    let left_w_desk = 236.0;
    let right_w_desk = 248.0;
    let right_dock_y = if mobile { mob_geom.drawer_y } else { dock_y };
    let dyn_coords = dyn_right_dock_coords_for(right_dock_y);
    let sess_for_key = if in_builder {
        builder.as_deref().or(fallback_session.as_ref())
    } else {
        None
    };
    let static_key_sha = compute_ui_static_key_sha256(state, w, h, sort_bypassed, in_builder, sess_for_key);
    let cache_hit = ui_cache
        .as_deref()
        .is_some_and(|c| c.valid && c.key_sha256 == static_key_sha);

    let mut ui = TriBuffer::with_capacity_tris(if cache_hit { 640 } else { 8192 });
    let mut hit_zones = compute_ui_layout_for_state(state, w, h);
    let c_segs = if state.flatten_2d { 2 } else { 3 };

    let draw_section_hdr = |ui_buf: &mut TriBuffer,
                            gcache: &mut GlyphMeshCache,
                            x0: f64,
                            y0: f64,
                            pw: f64,
                            title: &str,
                            col: [f32; 4]| {
        emit_rounded_rect_2d(ui_buf, x0, y0, pw, 20.0, 0.0, pal.panel_header, true, LAYER_UI_PANEL, 2);
        emit_line_2d(ui_buf, x0, y0, x0 + pw, y0, 1.0, pal.panel_border, LAYER_UI_WIDGET);
        emit_line_2d(ui_buf, x0, y0 + 20.0, x0 + pw, y0 + 20.0, 1.0, pal.panel_border, LAYER_UI_WIDGET);
        gcache.emit_text_2d(ui_buf, title, x0 + 10.0, y0 + 6.4, 7.0, col);
    };

    let draw_btn = |ui_buf: &mut TriBuffer,
                    gcache: &mut GlyphMeshCache,
                    id: u32,
                    x: f64,
                    y: f64,
                    bw: f64,
                    bh: f64,
                    label: &str,
                    active: bool,
                    active_col: [f32; 4],
                    centered: bool| {
        let hov = state.hover_id == id;
        let bg = if active {
            if state.render_mode == 0 {
                active_col
            } else if web_mode {
                hex_lin(219, 234, 254, 0.90)
            } else {
                active_col
            }
        } else if hov {
            pal.btn_hover
        } else {
            pal.btn_idle
        };
        let bd = if state.render_mode == 0 {
            Some(if active { pal.track_fill } else { pal.btn_idle_border })
        } else {
            None
        };
        let txt_col = if active {
            if state.render_mode == 0 {
                pal.text_on_active
            } else {
                pal.text_accent
            }
        } else {
            pal.text_bright
        };
        emit_rounded_rect_bordered_2d(ui_buf, x, y, bw, bh, 3.0, bg, bd, true, LAYER_UI_WIDGET, c_segs);
        if active && !centered && state.render_mode == 0 {
            emit_rounded_rect_2d(ui_buf, x + 1.0, y + 3.0, 3.0, (bh - 6.0).max(4.0), 1.0, pal.track_fill, true, LAYER_UI_WIDGET, 2);
        }
        let fsz = if bh >= 26.0 { 7.6 } else { 7.1 };
        let tx = if centered {
            x + (bw - gcache.measure_text(label, fsz)) * 0.5
        } else {
            x + 10.0
        };
        gcache.emit_text_2d(ui_buf, label, tx, y + (bh - fsz) * 0.5, fsz, txt_col);
    };

    let draw_cad_check = |ui_buf: &mut TriBuffer,
                          gcache: &mut GlyphMeshCache,
                          id: u32,
                          x: f64,
                          y: f64,
                          bw: f64,
                          bh: f64,
                          label: &str,
                          is_on: bool,
                          on_col: [f32; 4]| {
        let hov = state.hover_id == id;
        let bg = if hov { pal.btn_hover } else { pal.panel_sub };
        let bd = if state.render_mode == 0 {
            Some(if is_on { on_col } else { pal.btn_idle_border })
        } else {
            None
        };
        emit_rounded_rect_bordered_2d(ui_buf, x, y, bw, bh, 3.0, bg, bd, true, LAYER_UI_WIDGET, 2);
        let sq = 10.0;
        let sx = x + 6.0;
        let sy = y + (bh - sq) * 0.5;
        let sq_fill = if is_on { on_col } else { pal.toggle_off };
        emit_rounded_rect_2d(ui_buf, sx, sy, sq, sq, 2.0, sq_fill, true, LAYER_UI_WIDGET, 2);
        if is_on {
            emit_rounded_rect_2d(ui_buf, sx + 3.0, sy + 3.0, 4.0, 4.0, 1.0, pal.panel_header, true, LAYER_UI_WIDGET, 2);
        }
        gcache.emit_text_2d(
            ui_buf,
            label,
            sx + sq + 6.0,
            y + (bh - 6.9) * 0.5,
            6.9,
            if is_on { pal.text_bright } else { pal.text_muted },
        );
    };

    let draw_toggle = |ui_buf: &mut TriBuffer, gcache: &mut GlyphMeshCache, id: u32, x: f64, y: f64, bw: f64, bh: f64, label: &str, is_on: bool, on_col: [f32; 4]| {
        let hov = state.hover_id == id;
        let bg = if hov { pal.btn_hover } else { pal.panel_sub };
        let bd = if state.render_mode == 0 {
            Some(if is_on { on_col } else { pal.btn_idle_border })
        } else {
            None
        };
        emit_rounded_rect_bordered_2d(ui_buf, x, y, bw, bh, 3.0, bg, bd, true, LAYER_UI_WIDGET, 2);
        gcache.emit_text_2d(ui_buf, label, x + 8.0, y + (bh - 7.1) * 0.5, 7.1, pal.text_bright);
        let sw = 26.0;
        let sh = 12.0;
        let sx = x + bw - sw - 6.0;
        let sy = y + (bh - sh) * 0.5;
        emit_rounded_rect_2d(ui_buf, sx, sy, sw, sh, 2.5, if is_on { on_col } else { pal.toggle_off }, true, LAYER_UI_WIDGET, 2);
        let kx = if is_on { sx + sw - 9.0 } else { sx + 2.0 };
        emit_rounded_rect_2d(ui_buf, kx, sy + 2.0, 7.0, 8.0, 1.5, pal.thumb, true, LAYER_UI_WIDGET, 2);
    };

    let draw_slider = |ui_buf: &mut TriBuffer, gcache: &mut GlyphMeshCache, id: u32, x: f64, y: f64, sw: f64, label: &str, val_str: &str, norm: f64| {
        let n_clamped = clamp_finite_f64(norm, 0.0, 1.0, 0.0);
        gcache.emit_text_2d(ui_buf, label, x, y, 7.2, pal.text_muted);
        let vw = gcache.measure_text(val_str, 7.2);
        gcache.emit_text_2d(ui_buf, val_str, x + sw - vw, y, 7.2, pal.text_accent);
        let ty = y + 14.0;
        let th = 4.0;
        emit_rounded_rect_2d(ui_buf, x, ty, sw, th, 2.0, pal.track_bg, true, LAYER_UI_WIDGET, 2);
        let fw = (sw * n_clamped).max(4.0);
        emit_rounded_rect_2d(ui_buf, x, ty, fw, th, 2.0, pal.track_fill, true, LAYER_UI_WIDGET, 2);
        let kx = x + n_clamped * sw;
        let hov = state.hover_id == id || state.active_slider == id;
        let hw_k = if hov { 5.5 } else { 4.5 };
        let hh_k = if hov { 7.0 } else { 6.0 };
        emit_rounded_rect_bordered_2d(
            ui_buf,
            kx - hw_k,
            ty + th * 0.5 - hh_k,
            hw_k * 2.0,
            hh_k * 2.0,
            2.0,
            pal.thumb,
            Some(pal.thumb_border),
            true,
            LAYER_UI_WIDGET,
            2,
        );
    };

    // Static UI chrome pass (skipped completely on warm cache hit)
    if !cache_hit {

    if mobile {
        // A-MOBILE. Compact Top Navbar + Bottom Touch Dock + Optional Single Drawer
        let nav_h = 46.0;
        emit_rounded_rect_bordered_2d(&mut ui, 0.0, 0.0, w, nav_h, 0.0, pal.nav_bg, None, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, 0.0, nav_h, w, nav_h, 1.0, pal.panel_border, LAYER_UI_WIDGET);
        let brand_col = if web_mode { pal.text_bright } else { pal.text_accent };
        glyphs.emit_text_2d(&mut ui, "VUX", 8.0, 15.0, 11.0, brand_col);

        let b_tabs = [
            (WIDGET_BUILDER_PLAY, 0u32, 44.0, "PLAY", pal.btn_active_flat),
            (WIDGET_BUILDER_CRAFT, 1u32, 50.0, "CRAFT", pal.btn_active),
            (WIDGET_BUILDER_ENG, 2u32, 40.0, "ENG", pal.btn_active_font),
        ];
        let mut bx_m = 44.0;
        for (id, bm, bw_b, lbl, acol) in b_tabs {
            let is_act = in_builder && (state.builder_mode % 3) == bm;
            draw_btn(&mut ui, &mut glyphs, id, bx_m, 9.0, bw_b, 28.0, lbl, is_act, acol, true);
            bx_m += bw_b + 4.0;
        }

        let m_tabs = [
            (WIDGET_MODE_0, 0u32, "SOL", pal.btn_active),
            (WIDGET_MODE_1, 1u32, "WIR", pal.btn_active_wire),
            (WIDGET_MODE_2, 2u32, "XRY", pal.btn_active_xray),
        ];
        for (idx, (id, m_idx, lbl, acol)) in m_tabs.into_iter().enumerate() {
            let mx = w - 114.0 + (idx as f64) * 37.0;
            draw_btn(&mut ui, &mut glyphs, id, mx, 9.0, 34.0, 28.0, lbl, state.render_mode == m_idx, acol, true);
        }

        let by = (h - 39.0).max(42.0);
        let bar_y = (by - 7.0).max(nav_h);
        emit_rounded_rect_bordered_2d(&mut ui, 0.0, bar_y, w, (h - bar_y).max(0.0), 0.0, pal.nav_bg, None, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, 0.0, bar_y, w, bar_y, 1.0, pal.panel_border, LAYER_UI_WIDGET);
        let b_bw = mobile_bottom_btn_w(w);
        let scenes_lbl = if in_builder { "BUILDER" } else { "SCENES" };
        let flat_short = if state.flatten_2d { "2D: ON" } else { "3D: ON" };
        for (idx, (id, lbl, active, acol)) in [
            (WIDGET_MOBILE_SCENES, scenes_lbl, (state.mobile_drawer % 3) == 1, pal.btn_active),
            (WIDGET_MOBILE_INSPECT, "INSPECT", (state.mobile_drawer % 3) == 2, pal.btn_active_font),
            (WIDGET_BTN_FLATTEN, flat_short, state.flatten_2d, pal.btn_active_flat),
            (WIDGET_BTN_RESET, "RESET", false, pal.btn_active),
        ]
        .into_iter()
        .enumerate()
        {
            draw_btn(&mut ui, &mut glyphs, id, 8.0 + (idx as f64) * (b_bw + 6.0), by, b_bw, 32.0, lbl, active, acol, true);
        }
    } else {
        // A. DESKTOP FLUSH INDUSTRIAL CAD TOP BAR (46 px)
        emit_rounded_rect_2d(&mut ui, 0.0, 0.0, w, dock_y, 0.0, pal.nav_bg, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, 0.0, dock_y, w, dock_y, 1.0, pal.panel_border, LAYER_UI_WIDGET);

        // Precision CAD emblem mark + Wordmark
        emit_rounded_rect_bordered_2d(&mut ui, 10.0, 14.0, 16.0, 18.0, 2.0, pal.panel_header, Some(pal.track_fill), true, LAYER_UI_WIDGET, 2);
        emit_rounded_rect_2d(&mut ui, 15.0, 19.0, 6.0, 8.0, 1.0, pal.track_fill, true, LAYER_UI_WIDGET, 2);
        let brand_col = if web_mode { pal.text_bright } else { pal.text_accent };
        glyphs.emit_text_2d(&mut ui, "VECTORUX", 32.0, 11.5, 10.5, brand_col);
        glyphs.emit_text_2d(&mut ui, "CAD + 3DGS WORKBENCH", 32.0, 27.0, 6.0, pal.text_muted);
        emit_line_2d(&mut ui, 140.0, 10.0, 140.0, 36.0, 1.0, pal.panel_border, LAYER_UI_WIDGET);

        // Builder progressive disclosure tabs (PLAY / CRAFT / ENGINEER)
        let b_tabs = [
            (WIDGET_BUILDER_PLAY, 0u32, 50.0, "PLAY", pal.btn_active_flat),
            (WIDGET_BUILDER_CRAFT, 1u32, 56.0, "CRAFT", pal.btn_active),
            (WIDGET_BUILDER_ENG, 2u32, 72.0, "ENGINEER", pal.btn_active_font),
        ];
        let mut bx_m = 148.0;
        for (id, bm, bw_b, lbl, acol) in b_tabs {
            let is_act = in_builder && (state.builder_mode % 3) == bm;
            draw_btn(&mut ui, &mut glyphs, id, bx_m, 10.0, bw_b, 26.0, lbl, is_act, acol, true);
            bx_m += bw_b + 5.0;
        }

        // Center shading mode pills + 2D FLATTEN + HALATION
        let mode_w = [76.0, 82.0, 74.0];
        let flat_w = 108.0;
        let hal_w = 76.0;
        let total_center_w = mode_w[0] + mode_w[1] + mode_w[2] + flat_w + hal_w + 20.0;
        let mut mx = ((w - total_center_w) * 0.5 + 24.0).max(344.0);
        let mode_defs = [
            (WIDGET_MODE_0, 0u32, "01 SOLID", pal.btn_active),
            (WIDGET_MODE_1, 1u32, "02 HIDDEN", pal.btn_active_wire),
            (WIDGET_MODE_2, 2u32, "03 X-RAY", pal.btn_active_xray),
        ];
        for (i, (id, m_idx, lbl, acol)) in mode_defs.into_iter().enumerate() {
            draw_btn(&mut ui, &mut glyphs, id, mx, 10.0, mode_w[i], 26.0, lbl, state.render_mode == m_idx, acol, true);
            mx += mode_w[i] + 5.0;
        }
        let flat_lbl = if state.flatten_2d { "2D FLAT: ON" } else { "2D FLAT: OFF" };
        draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_FLATTEN, mx, 10.0, flat_w, 26.0, flat_lbl, state.flatten_2d, pal.btn_active_flat, true);
        mx += flat_w + 5.0;
        let hal_lbl = if state.halation_on { "HALAT: ON" } else { "HALAT: OFF" };
        draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_HALATION, mx, 10.0, hal_w, 26.0, hal_lbl, state.halation_on, pal.btn_active, true);
        let mx_end = mx + hal_w;

        // Top-right live status badge
        let badge_str = format!(
            "REV #{} | {}B Z-BUF | 0 DOM | {} IMP",
            state.live_html_rev, state.depth_bits, state.wasm_imports
        );
        let badge_w = glyphs.measure_text(&badge_str, 7.2) + 18.0;
        let bx = w - badge_w - 10.0;
        if bx > mx_end + 12.0 {
            let b_bd = if state.render_mode == 0 { Some(pal.badge_border) } else { None };
            emit_rounded_rect_bordered_2d(&mut ui, bx, 11.0, badge_w, 24.0, 3.0, pal.badge_bg, b_bd, true, LAYER_UI_WIDGET, 2);
            glyphs.emit_text_2d(&mut ui, &badge_str, bx + 9.0, 19.2, 7.2, pal.badge_text);
        }
    }

    // B. LEFT DOCK (Desktop flush CAD Outliner; Mobile drawer == 1)
    if !mobile || (state.mobile_drawer % 3) == 1 {
    let (left_x, left_dy, left_w, left_h) = if mobile {
        (mob_geom.drawer_x, mob_geom.drawer_y, mob_geom.drawer_w, mob_geom.drawer_h)
    } else {
        (0.0, dock_y, left_w_desk, dock_h)
    };
    if mobile {
        emit_rounded_rect_bordered_2d(
            &mut ui, left_x, left_dy, left_w, left_h, 6.0, pal.panel_bg,
            if state.render_mode == 0 { Some(pal.panel_border) } else { None },
            true, LAYER_UI_PANEL, c_segs,
        );
        let (cx_b, cy_b, cw_b, ch_b) = mobile_close_rect(mob_geom);
        draw_btn(&mut ui, &mut glyphs, WIDGET_MOBILE_CLOSE, cx_b, cy_b, cw_b, ch_b, "X", false, pal.btn_active, true);
    } else {
        emit_rounded_rect_2d(&mut ui, left_x, left_dy, left_w, left_h, 0.0, pal.panel_bg, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, left_w, left_dy, left_w, left_dy + left_h, 1.0, pal.panel_border, LAYER_UI_WIDGET);
    }

    let lx = if mobile { left_x + 10.0 } else { 8.0 };
    let lw = if mobile { left_w - 20.0 } else { left_w - 16.0 };

    if !in_builder {
        let scene_defs_6 = [
            (WIDGET_SCENE_0, 0u32, "01 OPTICAL ORRERY"),
            (WIDGET_SCENE_1, 1u32, "02 STIEFEL 16D"),
            (WIDGET_SCENE_2, 2u32, "03 VUX-FONT 3D"),
            (WIDGET_SCENE_3, 3u32, "04 OCCLUSION LAB"),
            (WIDGET_SCENE_4, 4u32, "05 LIVE HTML -> 3D"),
            (WIDGET_SCENE_5, 5u32, "06 SCREEN BUILDER"),
        ];
        if mobile {
            let col_w = (lw - 6.0) * 0.5;
            glyphs.emit_text_2d(&mut ui, "ASSEMBLIES & 3DGS", lx + 2.0, left_dy + 10.0, 7.2, pal.text_muted);
            let mut cy = left_dy + 27.0;
            for (i, (id, idx, lbl)) in scene_defs_6.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, state.scene_index == idx, pal.btn_active, true);
            }
            draw_btn(&mut ui, &mut glyphs, WIDGET_SCENE_6, lx, cy + 78.0, lw, 24.0, "07 LUMINA 3DGS", state.scene_index == 6, pal.btn_active, true);
            cy += 104.0 + 3.0;
            emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
            cy += 5.0;
            glyphs.emit_text_2d(&mut ui, "VECTOR FOUNDRY", lx + 2.0, cy, 7.2, pal.text_muted);
            cy += 12.0;
            for (i, id) in [WIDGET_FONT_0, WIDGET_FONT_1, WIDGET_FONT_2, WIDGET_FONT_3].into_iter().enumerate() {
                let m = VectorFontMaster::from_id(i as u32);
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, m.short_name, state.font_style == i as u32, pal.btn_active_font, true);
            }
            cy += 52.0 + 3.0;
            emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
            cy += 5.0;
            glyphs.emit_text_2d(&mut ui, "VIEWPORT SHADING", lx + 2.0, cy, 7.2, pal.text_muted);
            cy += 12.0;
            for (i, id) in [WIDGET_SHADER_0, WIDGET_SHADER_1, WIDGET_SHADER_2, WIDGET_SHADER_3].into_iter().enumerate() {
                let sh = ShaderPreset::from_u32(i as u32);
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, sh.short_label(), state.shader_preset == i as u32, pal.btn_active, true);
            }
            let sh4 = ShaderPreset::from_u32(4);
            draw_btn(&mut ui, &mut glyphs, WIDGET_SHADER_4, lx, cy + 52.0, lw, 24.0, sh4.label(), state.shader_preset == 4, pal.btn_active, true);
            cy += 78.0 + 3.0;
            emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
            cy += 5.0;
            glyphs.emit_text_2d(&mut ui, "VIEWPORT OVERLAYS", lx + 2.0, cy, 7.2, pal.text_muted);
            cy += 12.0;
            let ov_defs = [
                (WIDGET_TOG_SPLATS, "3DGS SCAN", state.show_splats),
                (WIDGET_TOG_GRID, "CAD GRID", state.show_grid),
                (WIDGET_TOG_BSP, "BSP DATUM", state.show_bsp_planes),
                (WIDGET_TOG_ORBIT, "TURNTABLE", state.auto_orbit),
                (WIDGET_TOG_ALLTRIS, "ALL-TRI", state.wire_all_tris),
                (WIDGET_TOG_ARIA, "ARIA BOX", state.show_aria),
            ];
            for (i, (id, lbl, on)) in ov_defs.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_cad_check(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, on, pal.toggle_on);
            }
            draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_FLATTEN, lx, cy + 78.0, lw, 24.0, "2D FLATTEN MAX PERF", state.flatten_2d, pal.btn_active_flat);
        } else {
            // In-viewport CAD Orthographic Camera Snap Strip (ISO | TOP | FRONT | RIGHT)
            let snap_x0 = left_w_desk + 14.0;
            let snap_defs = [
                (WIDGET_CAM_ISO, "ISO"),
                (WIDGET_CAM_TOP, "TOP"),
                (WIDGET_CAM_FRONT, "FRONT"),
                (WIDGET_CAM_RIGHT, "RIGHT"),
            ];
            for (i, (id, lbl)) in snap_defs.into_iter().enumerate() {
                draw_btn(&mut ui, &mut glyphs, id, snap_x0 + (i as f64) * 52.0, dock_y + 11.0, 48.0, 24.0, lbl, false, pal.btn_active, true);
            }

            let col_w = (lw - 6.0) * 0.5;
            // Section 1: 01 ASSEMBLY OUTLINER
            draw_section_hdr(&mut ui, &mut glyphs, 0.0, left_dy, left_w, "01 ASSEMBLY OUTLINER", pal.text_accent);
            let mut cy = left_dy + 24.0;
            for (id, idx, lbl) in [
                (WIDGET_SCENE_0, 0u32, "01 OPTICAL ORRERY"),
                (WIDGET_SCENE_1, 1u32, "02 STIEFEL 16D"),
                (WIDGET_SCENE_2, 2u32, "03 VUX-FONT 3D"),
                (WIDGET_SCENE_3, 3u32, "04 OCCLUSION LAB"),
                (WIDGET_SCENE_4, 4u32, "05 LIVE HTML -> 3D"),
                (WIDGET_SCENE_5, 5u32, "06 SCREEN BUILDER"),
                (WIDGET_SCENE_6, 6u32, "07 LUMINA 3DGS"),
            ] {
                draw_btn(&mut ui, &mut glyphs, id, lx, cy, lw, 24.0, lbl, state.scene_index == idx, pal.btn_active, false);
                cy += 26.0;
            }

            // Section 2: 02 VIEWPORT SHADING
            draw_section_hdr(&mut ui, &mut glyphs, 0.0, cy + 2.0, left_w, "02 VIEWPORT SHADING", pal.text_muted);
            cy += 26.0;
            for (i, id) in [WIDGET_SHADER_0, WIDGET_SHADER_1, WIDGET_SHADER_2, WIDGET_SHADER_3].into_iter().enumerate() {
                let sh = ShaderPreset::from_u32(i as u32);
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, sh.short_label(), state.shader_preset == i as u32, pal.btn_active, true);
            }
            let sh4 = ShaderPreset::from_u32(4);
            draw_btn(&mut ui, &mut glyphs, WIDGET_SHADER_4, lx, cy + 52.0, lw, 24.0, sh4.label(), state.shader_preset == 4, pal.btn_active, true);
            cy += 78.0;

            // Section 3: 03 VECTOR FOUNDRY
            draw_section_hdr(&mut ui, &mut glyphs, 0.0, cy + 2.0, left_w, "03 VECTOR FOUNDRY", pal.text_muted);
            cy += 26.0;
            for (i, id) in [WIDGET_FONT_0, WIDGET_FONT_1, WIDGET_FONT_2, WIDGET_FONT_3].into_iter().enumerate() {
                let m = VectorFontMaster::from_id(i as u32);
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, m.short_name, state.font_style == i as u32, pal.btn_active_font, true);
            }
            cy += 52.0;

            // Section 4: 04 VIEWPORT OVERLAYS
            draw_section_hdr(&mut ui, &mut glyphs, 0.0, cy + 2.0, left_w, "04 VIEWPORT OVERLAYS", pal.text_muted);
            cy += 26.0;
            let ov_defs = [
                (WIDGET_TOG_SPLATS, "3DGS SCAN", state.show_splats),
                (WIDGET_TOG_GRID, "CAD GRID", state.show_grid),
                (WIDGET_TOG_BSP, "BSP DATUM", state.show_bsp_planes),
                (WIDGET_TOG_ORBIT, "TURNTABLE", state.auto_orbit),
                (WIDGET_TOG_ALLTRIS, "ALL-TRI", state.wire_all_tris),
                (WIDGET_TOG_ARIA, "ARIA BOX", state.show_aria),
            ];
            for (i, (id, lbl, on)) in ov_defs.into_iter().enumerate() {
                let cx = lx + ((i % 2) as f64) * (col_w + 6.0);
                let ry = cy + ((i / 2) as f64) * 26.0;
                draw_cad_check(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, on, pal.toggle_on);
            }
            draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_FLATTEN, lx, cy + 78.0, lw, 24.0, "2D FLATTEN MAX PERF", state.flatten_2d, pal.btn_active_flat);
        }
    } else {
        let sess_ref = builder
            .as_deref()
            .or(fallback_session.as_ref())
            .expect("builder session present");
        let mut cy = left_dy + 10.0;
        glyphs.emit_text_2d(&mut ui, "EMBLEMATIC PRESETS", lx + 2.0, cy, 7.4, pal.text_muted);
        cy += 15.0;
        let col_w = (lw - 8.0) * 0.5;
        let presets = [
            (WIDGET_PRESET_0, 0u32, "01 APP"),
            (WIDGET_PRESET_1, 1u32, "02 MECH"),
            (WIDGET_PRESET_2, 2u32, "03 CINEMA"),
            (WIDGET_PRESET_3, 3u32, "04 GAUGE"),
        ];
        for (i, (id, pidx, lbl)) in presets.into_iter().enumerate() {
            let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
            let ry = cy + ((i / 2) as f64) * 26.0;
            draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, state.active_preset == pidx, pal.btn_active, true);
        }
        cy += 52.0;

        cy += 4.0;
        emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
        cy += 6.0;
        let swatch_cols = [
            oklch_deg_to_lin_f32(0.58, 0.14, 250.0, 1.0),
            oklch_deg_to_lin_f32(0.64, 0.14, 155.0, 1.0),
            oklch_deg_to_lin_f32(0.72, 0.14, 75.0, 1.0),
            oklch_deg_to_lin_f32(0.60, 0.15, 25.0, 1.0),
            oklch_deg_to_lin_f32(0.56, 0.14, 295.0, 1.0),
            oklch_deg_to_lin_f32(0.68, 0.13, 200.0, 1.0),
        ];

        match state.builder_mode % 3 {
            0 => {
                glyphs.emit_text_2d(&mut ui, "PLAY: SHAPE STAMPS", lx + 2.0, cy, 7.3, pal.text_emerald);
                cy += 10.0;
                let stamp_defs = [
                    (WIDGET_STAMP_0, "BOX"),
                    (WIDGET_STAMP_1, "PILL"),
                    (WIDGET_STAMP_2, "SPHERE"),
                    (WIDGET_STAMP_3, "TORUS"),
                    (WIDGET_STAMP_4, "GAUGE"),
                    (WIDGET_STAMP_5, "LABEL"),
                ];
                for (i, (id, lbl)) in stamp_defs.into_iter().enumerate() {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, state.active_stamp == i as u8, pal.btn_active_flat, true);
                }
                cy += 78.0 + 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "SNAP BLOCKS (TYPED)", lx + 2.0, cy, 7.3, pal.text_accent);
                cy += 10.0;
                let snap_defs = [
                    (WIDGET_SNAP_0, "MELT GLUE"),
                    (WIDGET_SNAP_1, "STACK ROW"),
                    (WIDGET_SNAP_2, "STACK COL"),
                    (WIDGET_SNAP_3, "BOUNCE"),
                    (WIDGET_SNAP_4, "SWIRL"),
                    (WIDGET_SNAP_5, "STATE FLIP"),
                ];
                for (i, (id, lbl)) in snap_defs.into_iter().enumerate() {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, id, cx, ry, col_w, 24.0, lbl, state.active_snap == i as u8, pal.btn_active_font, true);
                }
                cy += 78.0 + 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "OKLCH SAFE COLORS", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 10.0;
                let sw_names = ["COBALT", "MINT", "AMBER", "CORAL", "VIOLET", "CYAN"];
                for i in 0..6usize {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, WIDGET_SWATCH_0 + i as u32, cx, ry, col_w, 24.0, sw_names[i], state.active_swatch == i as u8, swatch_cols[i], true);
                }
                cy += 78.0 + 12.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_NEXT_TARGET, lx, cy, lw, 24.0, "NEXT PREVIEW [T]", false, pal.btn_active, true);
            }
            1 => {
                glyphs.emit_text_2d(&mut ui, "CRAFT: RUNTIME PREVIEW", lx + 2.0, cy, 7.3, pal.text_accent);
                cy += 10.0;
                let t_names = ["APP UI", "GAME HUD", "CINEMA", "OLED 1B", "BRAILLE", "PLOTTER"];
                for (i, lbl) in t_names.into_iter().enumerate() {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, WIDGET_TARGET_0 + i as u32, cx, ry, col_w, 24.0, lbl, state.preview_target == i as u32, pal.btn_active, true);
                }
                cy += 78.0 + 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "LAYOUT EQUATION", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 10.0;
                let lw3 = (lw - 8.0) / 3.0;
                for (i, lbl) in ["FIXED", "HUG", "FILL"].into_iter().enumerate() {
                    draw_btn(&mut ui, &mut glyphs, WIDGET_LAYOUT_0 + i as u32, lx + (i as f64) * (lw3 + 4.0), cy, lw3, 24.0, lbl, state.active_layout == i as u8, pal.btn_active_flat, true);
                }
                cy += 26.0 + 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "OKLCH SWATCH + WCAG", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 10.0;
                let sw_names = ["COBALT", "MINT", "AMBER", "CORAL", "VIOLET", "CYAN"];
                for i in 0..6usize {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, WIDGET_SWATCH_0 + i as u32, cx, ry, col_w, 24.0, sw_names[i], state.active_swatch == i as u8, swatch_cols[i], true);
                }
                cy += 78.0 + 10.0;
                let st_lbl = format!("STATE FLIP (S{})", state.active_state_id);
                draw_btn(&mut ui, &mut glyphs, WIDGET_STATE_FLIP, lx, cy, lw, 24.0, &st_lbl, state.active_state_id > 0, pal.btn_active_font, true);
                cy += 26.0 + 4.0;
                glyphs.emit_text_2d(&mut ui, "SCREEN NODES (SOR)", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 14.0;
                for i in 0..6usize {
                    if let Some(node) = sess_ref.graph.nodes.get(i) {
                        let nl = format!("#{} {}", node.id, node.name.to_uppercase());
                        draw_btn(&mut ui, &mut glyphs, WIDGET_NODE_0 + i as u32, lx, cy, lw, 24.0, &nl, state.selected_node_id == node.id, pal.btn_active, false);
                    } else {
                        draw_btn(&mut ui, &mut glyphs, WIDGET_NODE_0 + i as u32, lx, cy, lw, 24.0, "-- EMPTY --", false, pal.btn_idle, true);
                    }
                    cy += 26.0;
                }
            }
            _ => {
                glyphs.emit_text_2d(&mut ui, "ENG: TARGET RUNTIME", lx + 2.0, cy, 7.3, pal.text_accent);
                cy += 10.0;
                let t_names = ["APP UI", "GAME HUD", "CINEMA", "OLED 1B", "BRAILLE", "PLOTTER"];
                for (i, lbl) in t_names.into_iter().enumerate() {
                    let cx = lx + ((i % 2) as f64) * (col_w + 8.0);
                    let ry = cy + ((i / 2) as f64) * 26.0;
                    draw_btn(&mut ui, &mut glyphs, WIDGET_TARGET_0 + i as u32, cx, ry, col_w, 24.0, lbl, state.preview_target == i as u32, pal.btn_active, true);
                }
                cy += 78.0 + 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "SHADERS (GLSL 300 ES)", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 10.0;
                for (i, id) in [
                    WIDGET_SHADER_0,
                    WIDGET_SHADER_1,
                    WIDGET_SHADER_2,
                    WIDGET_SHADER_3,
                    WIDGET_SHADER_4,
                ]
                .into_iter()
                .enumerate()
                {
                    let sh = ShaderPreset::from_u32(i as u32);
                    draw_btn(&mut ui, &mut glyphs, id, lx, cy, lw, 24.0, sh.label(), state.shader_preset == i as u32, pal.btn_active, true);
                    cy += 26.0;
                }
                cy += 4.0;
                emit_line_2d(&mut ui, lx, cy, lx + lw, cy, 1.0, pal.panel_border, LAYER_UI_PANEL);
                cy += 6.0;
                glyphs.emit_text_2d(&mut ui, "BSP & WIRE CONTROLS", lx + 2.0, cy, 7.3, pal.text_muted);
                cy += 8.0;
                draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_FLATTEN, lx, cy, lw, 24.0, "2D FLATTEN", state.flatten_2d, pal.btn_active_flat);
                cy += 26.0;
                draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_ALLTRIS, lx, cy, lw, 24.0, "ALL-TRI WIRE", state.wire_all_tris, pal.toggle_on);
                cy += 26.0;
                draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_BSP, lx, cy, lw, 24.0, "BSP PLANES", state.show_bsp_planes, pal.toggle_on);
                cy += 26.0 + 8.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_EXPORT_VUX, lx, cy, lw, 24.0, "EXPORT .VUX SOR", false, pal.btn_active_flat, true);
            }
        }
    }
    } // end if show_left

    // C. RIGHT DOCK (Desktop flush CAD Transform & Audit Inspector; Mobile drawer == 2)
    if !mobile || (state.mobile_drawer % 3) == 2 {
    let (rx0, right_w, right_h) = if mobile {
        (mob_geom.drawer_x, mob_geom.drawer_w, mob_geom.drawer_h)
    } else {
        (w - right_w_desk, right_w_desk, dock_h)
    };
    if mobile {
        emit_rounded_rect_bordered_2d(
            &mut ui, rx0, right_dock_y, right_w, right_h, 6.0, pal.panel_bg,
            if state.render_mode == 0 { Some(pal.panel_border) } else { None },
            true, LAYER_UI_PANEL, c_segs,
        );
        let (cx_b, cy_b, cw_b, ch_b) = mobile_close_rect(mob_geom);
        draw_btn(&mut ui, &mut glyphs, WIDGET_MOBILE_CLOSE, cx_b, cy_b, cw_b, ch_b, "X", false, pal.btn_active, true);
    } else {
        emit_rounded_rect_2d(&mut ui, rx0, right_dock_y, right_w, right_h, 0.0, pal.panel_bg, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, rx0, right_dock_y, rx0, right_dock_y + right_h, 1.0, pal.panel_border, LAYER_UI_WIDGET);
    }
    let rx = rx0 + 10.0;
    let rw = right_w - 20.0;

    if !in_builder {
        if !mobile {
            draw_section_hdr(&mut ui, &mut glyphs, rx0, right_dock_y, right_w, "05 TRANSFORM & COMPILER", pal.text_accent);
        } else {
            glyphs.emit_text_2d(&mut ui, "TRANSFORM & COMPILER", rx + 2.0, right_dock_y + 10.0, 7.2, pal.text_accent);
        }
        let mut ry = right_dock_y + 26.0;
        let s_tess = format!("L{}", state.tess_level);
        draw_slider(&mut ui, &mut glyphs, WIDGET_SL_TESS, rx, ry, rw, "TESSELLATION", &s_tess, (state.tess_level as f64 - 1.0) / 3.0);
        ry += 32.0;
        let s_exp = if state.flatten_2d { String::from("0.00X (FLAT)") } else { format!("{:.2}X", state.z_explode) };
        draw_slider(&mut ui, &mut glyphs, WIDGET_SL_EXPLODE, rx, ry, rw, "Z-LAYER EXPLODE", &s_exp, if state.flatten_2d { 0.0 } else { (state.z_explode as f64 - 0.15) / 2.85 });
        ry += 32.0;
        let s_zoom = format!("{:.2}X", state.zoom);
        draw_slider(&mut ui, &mut glyphs, WIDGET_SL_ZOOM, rx, ry, rw, "CAMERA ZOOM", &s_zoom, (state.zoom as f64 - 0.5) / 5.5);
        ry += 32.0;
        // WIDGET_SL_STIEFEL static label + track background live in static UI so ui_dyn only emits the numeric value + fill + thumb!
        debug_assert!((ry - dyn_coords.stiefel_ry).abs() < 1.0e-9);
        glyphs.emit_text_2d(&mut ui, "STIEFEL GEODESIC", rx, ry, 7.2, pal.text_muted);
        emit_rounded_rect_2d(&mut ui, rx, ry + 14.0, rw, 4.0, 2.0, pal.track_bg, true, LAYER_UI_WIDGET, 2);
        ry += 32.0;
        let s_wire = format!("{:.2}PX", state.wire_width);
        draw_slider(&mut ui, &mut glyphs, WIDGET_SL_WIRE_W, rx, ry, rw, "WIRE WIDTH", &s_wire, (state.wire_width as f64 - 0.8) / 1.8);
        ry += 32.0;
        ry += 2.0;
        draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_RESET, rx, ry, rw, 24.0, "[R] RESET ISO CAMERA", false, pal.btn_active, true);
        ry += 32.0;
        if !mobile {
            draw_section_hdr(&mut ui, &mut glyphs, rx0, ry, right_w, "06 TELEMETRY & DIR-05 AUDIT", pal.text_emerald);
        } else {
            emit_line_2d(&mut ui, rx, ry, rx + rw, ry, 1.0, pal.panel_border, LAYER_UI_PANEL);
            glyphs.emit_text_2d(&mut ui, "TELEMETRY & DIR-05 AUDIT", rx + 2.0, ry + 8.0, 7.2, pal.text_emerald);
        }
        ry += 26.0;

        let pipe_str = if state.flatten_2d { "2D FLAT O(N)" } else { "3D BSP + 3DGS" };
        let sort_str = if sort_bypassed { "0 (BYPASSED)" } else { "N LOG N" };
        let r_zbuf = format!("{} (0 B Z-BUF)", state.depth_bits);
        let r_wasm = format!("{} IMPORTS", state.wasm_imports);
        let r_dom_aria = if state.live_dom_nodes > 0 || state.live_aria_nodes > 0 {
            format!("{} / {}", state.live_dom_nodes, state.live_aria_nodes)
        } else {
            String::from("READY")
        };

        // Rows 4..7 emit their dynamic numeric counters in `ui_dyn` so static prefix cache stays hot!
        let audit_static_rows: [(&str, Option<&str>, [f32; 4]); 12] = [
            ("PIPELINE", Some(pipe_str), if state.flatten_2d { pal.text_emerald } else { pal.text_bright }),
            ("SHADER", Some(shader.short_label()), pal.text_accent),
            ("FONT", Some(font_master.short_name), pal.text_bright),
            ("SORT OPS", Some(sort_str), if sort_bypassed { pal.text_emerald } else { pal.text_bright }),
            ("3D TRIS", None, pal.text_bright),
            ("3D SPLATS", None, pal.text_accent),
            ("OPQ / TRN", None, pal.text_bright),
            ("TIER-2 BSP", None, pal.text_accent),
            ("DOM / ARIA", Some(r_dom_aria.as_str()), pal.text_bright),
            ("DEPTH BITS", Some(r_zbuf.as_str()), pal.text_emerald),
            ("WASM32 ABI", Some(r_wasm.as_str()), pal.text_emerald),
            ("DOM UI ELS", Some("0 (PURE VECTOR)"), pal.text_emerald),
        ];
        for (row_idx, (k, maybe_v, vc)) in audit_static_rows.into_iter().enumerate() {
            if (4..=7).contains(&row_idx) {
                debug_assert!((ry - dyn_coords.non_builder_rows_ry[row_idx - 4]).abs() < 1.0e-9);
            }
            glyphs.emit_text_2d(&mut ui, k, rx + 2.0, ry, 7.2, pal.text_muted);
            if let Some(v) = maybe_v {
                let vw = glyphs.measure_text(v, 7.2);
                glyphs.emit_text_2d(&mut ui, v, rx + rw - vw - 2.0, ry, 7.2, vc);
            }
            ry += 19.0;
        }
        emit_line_2d(&mut ui, rx, ry + 2.0, rx + rw, ry + 2.0, 1.0, pal.panel_border, LAYER_UI_PANEL);
        ry += 10.0;
        debug_assert!((ry - dyn_coords.cam_xyz_ry).abs() < 1.0e-9);
        glyphs.emit_text_2d(&mut ui, "CAMERA EYE", rx + 2.0, ry, 7.2, pal.text_muted);
        let opt_str = if web_mode {
            "DAYLIGHT SRGB"
        } else if state.halation_on {
            "RGBA16F ACES+HAL"
        } else {
            "RGBA16F ACES"
        };
        let ry_opt = ry + 19.0;
        if ry_opt + 12.0 < right_dock_y + right_h {
            glyphs.emit_text_2d(&mut ui, "OPTICS", rx + 2.0, ry_opt, 7.2, pal.text_muted);
            let ow = glyphs.measure_text(opt_str, 7.2);
            glyphs.emit_text_2d(&mut ui, opt_str, rx + rw - ow - 2.0, ry_opt, 7.2, pal.text_accent);
        }
    } else {
        let sess_ref = builder
            .as_deref()
            .or(fallback_session.as_ref())
            .expect("builder session present");
        let target = runtime_target_from_u32(state.preview_target);
        let mut ry = right_dock_y + 10.0;
        match state.builder_mode % 3 {
            0 => {
                glyphs.emit_text_2d(&mut ui, "PLAY MODE (CHILD-SAFE)", rx + 2.0, ry, 7.4, pal.text_emerald);
                ry += 16.0;
                let s_zoom = format!("{:.2}X", state.zoom);
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_ZOOM, rx, ry, rw, "CANVAS ZOOM", &s_zoom, (state.zoom as f64 - 0.5) / 5.5);
                ry += 34.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_RESET, rx, ry, rw, 24.0, "[R] RESET VIEW", false, pal.btn_active, true);
                ry += 28.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_SCENE_0, rx, ry, rw, 24.0, "<- 3D SCENES", false, pal.btn_idle, true);
                ry += 32.0;
                emit_line_2d(&mut ui, rx, ry, rx + rw, ry, 1.0, pal.panel_border, LAYER_UI_PANEL);
                ry += 12.0;
                let r_sel = format!("SELECTED #{}", state.selected_node_id);
                let r_nodes = format!("{} SHAPES", sess_ref.graph.nodes.len());
                let r_snaps = format!("{} BLOCKS", sess_ref.graph.snap_blocks.len());
                for (k, v, vc) in [
                    ("PRESET", preset_slug(state.active_preset), pal.text_accent),
                    ("TARGET", target.as_str(), pal.text_bright),
                    ("ACTIVE", r_sel.as_str(), pal.text_emerald),
                    ("CANVAS", r_nodes.as_str(), pal.text_bright),
                    ("GLUE", r_snaps.as_str(), pal.text_accent),
                ] {
                    glyphs.emit_text_2d(&mut ui, k, rx + 2.0, ry, 7.3, pal.text_muted);
                    let vw = glyphs.measure_text(v, 7.3);
                    glyphs.emit_text_2d(&mut ui, v, rx + rw - vw - 2.0, ry, 7.3, vc);
                    ry += 22.0;
                }
            }
            1 => {
                glyphs.emit_text_2d(&mut ui, "CRAFT MODE (LAYOUT/WCAG)", rx + 2.0, ry, 7.4, pal.text_accent);
                ry += 16.0;
                let s_exp = if state.flatten_2d { String::from("0.00X (FLAT)") } else { format!("{:.2}X", state.z_explode) };
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_EXPLODE, rx, ry, rw, "Z-LAYER EXPLODE", &s_exp, if state.flatten_2d { 0.0 } else { (state.z_explode as f64 - 0.15) / 2.85 });
                ry += 32.0;
                let s_zoom = format!("{:.2}X", state.zoom);
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_ZOOM, rx, ry, rw, "CAMERA ZOOM", &s_zoom, (state.zoom as f64 - 0.5) / 5.5);
                ry += 32.0;
                draw_toggle(&mut ui, &mut glyphs, WIDGET_TOG_FLATTEN, rx, ry, rw, 24.0, "2D FLATTEN UI", state.flatten_2d, pal.btn_active_flat);
                ry += 28.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_RESET, rx, ry, rw, 24.0, "[R] RESET VIEW", false, pal.btn_active, true);
                ry += 28.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_SCENE_0, rx, ry, rw, 24.0, "<- 3D SCENES", false, pal.btn_idle, true);
                ry += 30.0;
                emit_line_2d(&mut ui, rx, ry, rx + rw, ry, 1.0, pal.panel_border, LAYER_UI_PANEL);
                ry += 12.0;
                let diag = &sess_ref.last_diagnostics;
                let r_wcag = format!("{:.2}:1", diag.min_wcag_contrast);
                let r_aa = if diag.wcag_aa_failures == 0 { "AA PASS" } else { "AA WARN" };
                let r_nyq = if diag.nyquist_warnings == 0 { "5X7 OK" } else { "FALLBACK" };
                let r_st = format!("STATE {}", state.active_state_id);
                let wcag_col = if diag.min_wcag_contrast >= 4.5 { pal.text_emerald } else { pal.solid_coral };
                for (k, v, vc) in [
                    ("WCAG MIN", r_wcag.as_str(), wcag_col),
                    ("CONTRAST", r_aa, wcag_col),
                    ("NYQUIST", r_nyq, pal.text_bright),
                    ("ACTIVE ST", r_st.as_str(), pal.text_accent),
                    ("TARGET", target.as_str(), pal.text_bright),
                ] {
                    glyphs.emit_text_2d(&mut ui, k, rx + 2.0, ry, 7.3, pal.text_muted);
                    let vw = glyphs.measure_text(v, 7.3);
                    glyphs.emit_text_2d(&mut ui, v, rx + rw - vw - 2.0, ry, 7.3, vc);
                    ry += 21.0;
                }
            }
            _ => {
                glyphs.emit_text_2d(&mut ui, "ENGINEER: EQUATION SOR", rx + 2.0, ry, 7.4, pal.text_accent);
                ry += 16.0;
                let s_tess = format!("L{}", state.tess_level);
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_TESS, rx, ry, rw, "TESSELLATION", &s_tess, (state.tess_level as f64 - 1.0) / 3.0);
                ry += 32.0;
                let s_exp = if state.flatten_2d { String::from("0.00X (FLAT)") } else { format!("{:.2}X", state.z_explode) };
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_EXPLODE, rx, ry, rw, "Z-LAYER EXPLODE", &s_exp, if state.flatten_2d { 0.0 } else { (state.z_explode as f64 - 0.15) / 2.85 });
                ry += 32.0;
                let s_zoom = format!("{:.2}X", state.zoom);
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_ZOOM, rx, ry, rw, "CAMERA ZOOM", &s_zoom, (state.zoom as f64 - 0.5) / 5.5);
                ry += 32.0;
                let s_wire = format!("{:.2}PX", state.wire_width);
                draw_slider(&mut ui, &mut glyphs, WIDGET_SL_WIRE_W, rx, ry, rw, "WIRE WIDTH", &s_wire, (state.wire_width as f64 - 0.8) / 1.8);
                ry += 34.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_BTN_RESET, rx, ry, rw, 24.0, "[R] RESET VIEW", false, pal.btn_active, true);
                ry += 28.0;
                draw_btn(&mut ui, &mut glyphs, WIDGET_SCENE_0, rx, ry, rw, 24.0, "<- 3D SCENES", false, pal.btn_idle, true);
                ry += 28.0;
                emit_line_2d(&mut ui, rx, ry, rx + rw, ry, 1.0, pal.panel_border, LAYER_UI_PANEL);
                ry += 10.0;

                let diag = &sess_ref.last_diagnostics;
                let sel_node = sess_ref.graph.nodes.iter().find(|n| n.id == state.selected_node_id);
                let geom_lbl = sel_node
                    .and_then(|n| n.geom.as_ref())
                    .map(|g| match g {
                        PrimitiveGeom::ExtrudedRoundedRect { .. } => "EXTRUDED RECT",
                        PrimitiveGeom::QuadPanel { .. } => "QUAD PANEL",
                        PrimitiveGeom::Sphere { .. } => "SPHERE SDF",
                        PrimitiveGeom::Torus { .. } => "TORUS SDF",
                        PrimitiveGeom::Capsule { .. } => "CAPSULE SDF",
                        PrimitiveGeom::RationalArc(_) => "RATIONAL ARC",
                        PrimitiveGeom::ColorSlice2D { .. } => "OKLCH SLICE",
                        _ => "ANALYTICAL",
                    })
                    .unwrap_or("TEXT NODE");
                let spring_str = sel_node
                    .and_then(|n| n.spring)
                    .map(|sp| format!("Z{:.2} W{:.0}", sp.params.zeta, sp.params.omega0))
                    .unwrap_or_else(|| String::from("NONE"));
                let dq_str = if diag.dq_in_bounds { "[-128,128] OK" } else { "OOB Q16" };
                let nyq_str = format!("{} WARN", diag.nyquist_warnings);
                let br_str = format!("{} B", diag.braille_estimated_bytes);
                let wcag_str = format!("{:.2}:1", diag.min_wcag_contrast);
                let bsp_str = format!("DEPTH {}", diag.bsp_max_depth);
                let zbuf_str = format!("{} B Z-BUF", state.depth_bits);
                let sha_prefix = format!(
                    "{:02X}{:02X}{:02X}{:02X}..",
                    sess_ref.last_sor_sha256[0],
                    sess_ref.last_sor_sha256[1],
                    sess_ref.last_sor_sha256[2],
                    sess_ref.last_sor_sha256[3]
                );
                let vux_b = format!("{} B", sess_ref.last_sor_json_bytes);

                for (row_idx, (k, maybe_v, vc)) in [
                    ("GEOM", Some(geom_lbl), pal.text_accent),
                    ("SPRING", Some(spring_str.as_str()), pal.text_bright),
                    ("D_Q Q16", Some(dq_str), if diag.dq_in_bounds { pal.text_emerald } else { pal.solid_coral }),
                    ("NYQUIST", Some(nyq_str.as_str()), pal.text_bright),
                    ("BRAILLE", Some(br_str.as_str()), pal.text_bright),
                    ("WCAG AA", Some(wcag_str.as_str()), pal.text_emerald),
                    ("TIER-2 BSP", Some(bsp_str.as_str()), pal.text_accent),
                    ("DEPTH BITS", Some(zbuf_str.as_str()), pal.text_emerald),
                    ("SOR SHA", Some(sha_prefix.as_str()), pal.text_accent),
                    (".VUX JSON", Some(vux_b.as_str()), pal.text_bright),
                    ("3D TRIS", None, pal.text_bright),
                ]
                .into_iter()
                .enumerate()
                {
                    if row_idx == 10 {
                        debug_assert!((ry - dyn_coords.eng_tris_ry).abs() < 1.0e-9);
                    }
                    glyphs.emit_text_2d(&mut ui, k, rx + 2.0, ry, 7.2, pal.text_muted);
                    if let Some(v) = maybe_v {
                        let vw = glyphs.measure_text(v, 7.2);
                        glyphs.emit_text_2d(&mut ui, v, rx + rw - vw - 2.0, ry, 7.2, vc);
                    }
                    ry += 18.0;
                }
            }
        }
    }
    } // end if show_right

    // D. DESKTOP BOTTOM-LEFT METRIC CAD SCALE BRACKET + FLUSH CAD STATUS BAR (26 px)
    if !mobile {
        if !in_builder && !state.flatten_2d {
            let sx = left_w_desk + 16.0;
            let sy = h - 40.0;
            emit_line_2d(&mut ui, sx, sy, sx + 74.0, sy, 1.2, pal.text_muted, LAYER_UI_WIDGET);
            emit_line_2d(&mut ui, sx, sy - 4.0, sx, sy + 1.0, 1.2, pal.text_muted, LAYER_UI_WIDGET);
            emit_line_2d(&mut ui, sx + 37.0, sy - 3.0, sx + 37.0, sy + 1.0, 1.0, pal.text_muted, LAYER_UI_WIDGET);
            emit_line_2d(&mut ui, sx + 74.0, sy - 4.0, sx + 74.0, sy + 1.0, 1.2, pal.text_muted, LAYER_UI_WIDGET);
            glyphs.emit_text_2d(&mut ui, "100 MM  |  GRID 10 MM", sx, sy - 13.0, 6.6, pal.text_muted);
        }

        let bar_y = h - 26.0;
        emit_rounded_rect_2d(&mut ui, 0.0, bar_y, w, 26.0, 0.0, pal.nav_bg, true, LAYER_UI_PANEL, 2);
        emit_line_2d(&mut ui, 0.0, bar_y, w, bar_y, 1.0, pal.panel_border, LAYER_UI_WIDGET);
        let hint = if in_builder {
            "N: NEW SHAPE  |  DRAG: MOVE/RESIZE  |  B: SNAP BLOCK  |  T: TARGET  |  1-3: PLAY/CRAFT/ENG  |  W: WIRE"
        } else {
            "1-7: ASSEMBLIES  |  W: WIRE  |  S: SHADER  |  G: GRID  |  F: 2D FLAT  |  R: ISO  |  DRAG: ORBIT"
        };
        glyphs.emit_text_2d(&mut ui, hint, 12.0, bar_y + 9.2, 7.0, pal.text_muted);
        let r_tag = "VECTORUX CAD + 3DGS  |  0B Z-BUF  |  ZERO DOM UI";
        let rw_tag = glyphs.measure_text(r_tag, 7.0);
        if w - rw_tag - 12.0 > 12.0 + glyphs.measure_text(hint, 7.0) + 16.0 {
            glyphs.emit_text_2d(&mut ui, r_tag, w - rw_tag - 12.0, bar_y + 9.2, 7.0, pal.text_accent);
        }
    }
    } // end if !cache_hit

    let mut active_meta = if cache_hit {
        *ui_cache.as_deref().expect("cache hit has meta")
    } else {
        let mut sh = Sha256Hasher::new();
        for &f in &ui.data {
            sh.update(&f.to_bits().to_le_bytes());
        }
        StudioUiStaticCacheMeta {
            valid: true,
            key_sha256: static_key_sha,
            static_sha256: sh.finalize(),
            static_floats: ui.data.len() as u32,
            static_tris: ui.tri_count,
            static_opaque_tris: ui.opaque_tris,
            static_trans_tris: ui.trans_tris,
            static_glyph_tris: ui.glyph_tris,
        }
    };
    active_meta.valid = true;
    let dyn_start_floats = ui.data.len();

    // Dynamic UI tail (`ui_dyn`): right-dock live counters + STIEFEL slider + CAD Axis Triad + builder gizmo + Tab focus ring
    if !mobile || (state.mobile_drawer % 3) == 2 {
        let (rx0, right_w) = if mobile {
            (mob_geom.drawer_x, mob_geom.drawer_w)
        } else {
            (w - right_w_desk, right_w_desk)
        };
        let rx = rx0 + 10.0;
        let rw = right_w - 20.0;
        if !in_builder {
            // Use zero-Earcut `vux-font` Mode-1 analytical strokes for dynamic numeric readouts in `ui_dyn`!
            let s_stief = format!("{:.2}R", state.stiefel_t);
            let n_st = clamp_finite_f64(state.stiefel_t as f64 / (2.0 * PI), 0.0, 1.0, 0.0);
            let vw_st = measure_vux_font_text_2d(&s_stief, 7.2);
            emit_vux_font_text_2d(&mut ui, &s_stief, rx + rw - vw_st, dyn_coords.stiefel_ry, 7.2, 1.05, pal.text_accent);
            let ty_st = dyn_coords.stiefel_ry + 14.0;
            emit_rounded_rect_2d(&mut ui, rx, ty_st, (rw * n_st).max(4.0), 4.0, 2.0, pal.track_fill, true, LAYER_UI_WIDGET, 2);
            let kx_st = rx + n_st * rw;
            let hov_st = state.hover_id == WIDGET_SL_STIEFEL || state.active_slider == WIDGET_SL_STIEFEL;
            let hw_st = if hov_st { 5.5 } else { 4.5 };
            let hh_st = if hov_st { 7.0 } else { 6.0 };
            emit_rounded_rect_bordered_2d(
                &mut ui, kx_st - hw_st, ty_st + 2.0 - hh_st, hw_st * 2.0, hh_st * 2.0,
                2.0, pal.thumb, Some(pal.thumb_border), true, LAYER_UI_WIDGET, 2,
            );
            let r_scene_tris = format!("{}", scene.tri_count);
            let r_splats = format!("{}", splat_count);
            let r_opq_trn = format!("{} / {}", scene.opaque_tris, scene.trans_tris);
            let r_bsp = if sort_bypassed {
                String::from("FLAT")
            } else {
                format!("D{}", bsp_max_depth)
            };
            let dyn_rows = [
                (dyn_coords.non_builder_rows_ry[0], r_scene_tris.as_str(), pal.text_bright),
                (dyn_coords.non_builder_rows_ry[1], r_splats.as_str(), pal.text_accent),
                (dyn_coords.non_builder_rows_ry[2], r_opq_trn.as_str(), pal.text_bright),
                (dyn_coords.non_builder_rows_ry[3], r_bsp.as_str(), pal.text_accent),
            ];
            for (row_y, val, col) in dyn_rows {
                let vw = measure_vux_font_text_2d(val, 7.2);
                emit_vux_font_text_2d(&mut ui, val, rx + rw - vw - 2.0, row_y, 7.2, 1.05, col);
            }
            let cam_xyz = format!("{:.1}, {:.1}, {:.1}", eye.x, eye.y, eye.z);
            let cw = measure_vux_font_text_2d(&cam_xyz, 7.2);
            emit_vux_font_text_2d(&mut ui, &cam_xyz, rx + rw - cw - 2.0, dyn_coords.cam_xyz_ry, 7.2, 1.05, pal.text_bright);
        } else if (state.builder_mode % 3) == 2 {
            let scene_t = format!("{}", scene.tri_count);
            let vw = measure_vux_font_text_2d(&scene_t, 7.2);
            emit_vux_font_text_2d(
                &mut ui,
                &scene_t,
                rx + rw - vw - 2.0,
                dyn_coords.eng_tris_ry,
                7.2,
                1.05,
                pal.text_bright,
            );
        }
    }

    // Live Rotating 3D CAD Orientation Axis Triad (bottom-right of viewport, in `ui_dyn` so static cache stays hot!)
    if !mobile && !in_builder && !state.flatten_2d && w > left_w_desk + right_w_desk + 120.0 {
        emit_cad_axis_triad_2d(
            &mut ui,
            w - right_w_desk - 48.0,
            h - 72.0,
            &cam_basis,
            &pal,
            state.render_mode,
        );
    }

    // Selection gizmo & corner resize handle in Scene 06 Visual Builder
    if in_builder && (!mobile || state.mobile_drawer.is_multiple_of(3)) {
        let sess_ref = builder
            .as_deref()
            .or(fallback_session.as_ref())
            .expect("builder session present");
        if let Some((x0, y0, x1, y1)) = projected_node_screen_rect(state, &sess_ref.graph, state.selected_node_id) {
            let (min_cx, max_cx, min_cy, max_cy) = if mobile {
                (10.0_f32, (w as f32) - 10.0, 50.0_f32, (h as f32) - 50.0)
            } else {
                (240.0_f32, (w as f32) - 252.0, 50.0_f32, (h as f32) - 30.0)
            };
            if max_cx > min_cx + 4.0 && max_cy > min_cy + 4.0 {
                let cx0 = clamp_finite_f32(x0, min_cx, max_cx, min_cx) as f64;
                let cx1 = clamp_finite_f32(x1, min_cx, max_cx, max_cx) as f64;
                let cy0 = clamp_finite_f32(y0, min_cy, max_cy, min_cy) as f64;
                let cy1 = clamp_finite_f32(y1, min_cy, max_cy, max_cy) as f64;
                if cx1 > cx0 + 4.0 && cy1 > cy0 + 4.0 {
                    let gcol = pal.solid_amber;
                    emit_line_2d(&mut ui, cx0, cy0, cx1, cy0, 1.5, gcol, LAYER_BSP_ACCENT);
                    emit_line_2d(&mut ui, cx1, cy0, cx1, cy1, 1.5, gcol, LAYER_BSP_ACCENT);
                    emit_line_2d(&mut ui, cx1, cy1, cx0, cy1, 1.5, gcol, LAYER_BSP_ACCENT);
                    emit_line_2d(&mut ui, cx0, cy1, cx0, cy0, 1.5, gcol, LAYER_BSP_ACCENT);
                    emit_rounded_rect_2d(&mut ui, cx1 - 6.0, cy1 - 6.0, 12.0, 12.0, 2.0, gcol, true, LAYER_BSP_ACCENT, 2);
                    push_btn_zone(&mut hit_zones, WIDGET_CANVAS_HANDLE_MOVE, HIT_KIND_BUTTON, cx0, cy0, cx1 - cx0, cy1 - cy0);
                    push_btn_zone(&mut hit_zones, WIDGET_CANVAS_HANDLE_RESIZE, HIT_KIND_BUTTON, cx1 - 12.0, cy1 - 12.0, 24.0, 24.0);
                }
            }
        }
    }

    // Keyboard Tab focus ring overlay (WCAG 2.2 Focus Appearance / Appendix F visible indicator)
    if state.focused_id != WIDGET_NONE
        && let Some(fz) = hit_zones.iter().find(|z| z.id == state.focused_id)
    {
        let fx0 = (fz.x as f64 - 2.0).max(1.0);
        let fy0 = (fz.y as f64 - 2.0).max(1.0);
        let fx1 = (fz.x as f64 + fz.w as f64 + 2.0).min(w - 1.0);
        let fy1 = (fz.y as f64 + fz.h as f64 + 2.0).min(h - 1.0);
        let fcol = if web_mode {
            hex_lin(29, 78, 216, 1.0)
        } else {
            [1.0f32, 0.86, 0.12, 1.0]
        };
        emit_line_2d(&mut ui, fx0, fy0, fx1, fy0, 3.0, fcol, LAYER_BSP_ACCENT);
        emit_line_2d(&mut ui, fx1, fy0, fx1, fy1, 3.0, fcol, LAYER_BSP_ACCENT);
        emit_line_2d(&mut ui, fx1, fy1, fx0, fy1, 3.0, fcol, LAYER_BSP_ACCENT);
        emit_line_2d(&mut ui, fx0, fy1, fx0, fy0, 3.0, fcol, LAYER_BSP_ACCENT);
    }

    let dyn_tris = if cache_hit {
        ui.tri_count
    } else {
        ui.tri_count.saturating_sub(active_meta.static_tris)
    };
    let dyn_opaque = if cache_hit {
        ui.opaque_tris
    } else {
        ui.opaque_tris.saturating_sub(active_meta.static_opaque_tris)
    };
    let dyn_trans = if cache_hit {
        ui.trans_tris
    } else {
        ui.trans_tris.saturating_sub(active_meta.static_trans_tris)
    };
    let dyn_glyph = if cache_hit {
        ui.glyph_tris
    } else {
        ui.glyph_tris.saturating_sub(active_meta.static_glyph_tris)
    };
    let total_ui_tris = active_meta.static_tris.saturating_add(dyn_tris);
    let total_ui_opaque = active_meta.static_opaque_tris.saturating_add(dyn_opaque);
    let total_ui_trans = active_meta.static_trans_tris.saturating_add(dyn_trans);
    let total_ui_glyph = active_meta.static_glyph_tris.saturating_add(dyn_glyph);

    if let Some(cache_out) = ui_cache {
        *cache_out = active_meta;
    }

    // Update persistent telemetry stats
    state.last_scene_tris = scene.tri_count;
    state.last_ui_tris = total_ui_tris;
    state.last_opaque_tris = scene.opaque_tris.saturating_add(total_ui_opaque);
    state.last_trans_tris = scene.trans_tris.saturating_add(total_ui_trans);
    state.last_glyph_tris = total_ui_glyph;
    state.last_bsp_depth = bsp_max_depth;
    state.frame_count = state.frame_count.saturating_add(1);

    let mvp_3d = compute_mvp_3d(state, w, h, eye);
    let mvp_ui = mat4_ortho_2d_col_major(w, h);

    // Compute deterministic SHA-256 over emitted vertices + splats + matrices for cross-ISA parity!
    // Batches 64-byte blocks (16 f32s) into `Sha256Hasher::update` to eliminate per-float slice overhead.
    let hash_f32_slice = |h: &mut Sha256Hasher, vals: &[f32]| {
        let mut blk = [0u8; 64];
        let (chunks, rem) = vals.as_chunks::<16>();
        for c in chunks {
            for (i, &f) in c.iter().enumerate() {
                blk[i * 4..i * 4 + 4].copy_from_slice(&f.to_bits().to_le_bytes());
            }
            h.update(&blk);
        }
        if !rem.is_empty() {
            for (i, &f) in rem.iter().enumerate() {
                blk[i * 4..i * 4 + 4].copy_from_slice(&f.to_bits().to_le_bytes());
            }
            h.update(&blk[..rem.len() * 4]);
        }
    };
    let mut hsh = Sha256Hasher::new();
    hsh.update(&scene.tri_count.to_le_bytes());
    hsh.update(&splat_count.to_le_bytes());
    hsh.update(&total_ui_tris.to_le_bytes());
    hash_f32_slice(&mut hsh, &mvp_3d);
    hash_f32_slice(&mut hsh, &scene.data);
    hash_f32_slice(&mut hsh, &splats);
    hsh.update(&active_meta.static_sha256);
    hash_f32_slice(&mut hsh, &ui.data[dyn_start_floats..]);
    let frame_sha256 = hsh.finalize();

    StudioFrameOutput {
        scene,
        ui,
        splats,
        splat_count,
        mvp_3d,
        mvp_ui,
        eye_3d: [eye.x as f32, eye.y as f32, eye.z as f32],
        cam_right: [cam_basis.right.x as f32, cam_basis.right.y as f32, cam_basis.right.z as f32],
        cam_up: [cam_basis.up.x as f32, cam_basis.up.y as f32, cam_basis.up.z as f32],
        cam_fwd: [cam_basis.fwd.x as f32, cam_basis.fwd.y as f32, cam_basis.fwd.z as f32],
        tan_half: [cam_basis.tan_x as f32, cam_basis.tan_y as f32],
        hit_zones,
        bsp_max_depth,
        sort_bypassed,
        frame_sha256,
        ui_static_floats: active_meta.static_floats,
        ui_cache_hit: cache_hit,
        ui_static_meta: active_meta,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_renders_all_5_scenes_5_shaders_4_fonts_and_2d_flatten_deterministically() {
        for scene_idx in 0..STUDIO_SCENE_COUNT {
            for mode in 0..3u32 {
                for flatten_2d in [false, true] {
                    let mut st = StudioState {
                        scene_index: scene_idx,
                        render_mode: mode,
                        shader_preset: (scene_idx + mode) % SHADER_PRESET_COUNT,
                        font_style: scene_idx % VECTOR_FONT_COUNT,
                        flatten_2d,
                        auto_orbit: false,
                        ..StudioState::default()
                    };
                    // Consecutive calls on SAME mutable StudioState MUST produce bit-identical SHA-256!
                    let f1 = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
                    let f2 = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
                    assert_eq!(
                        f1.frame_sha256, f2.frame_sha256,
                        "scene {} mode {} flat={} drifted across consecutive frames",
                        scene_idx, mode, flatten_2d
                    );
                    assert_eq!(
                        f1.scene.opaque_tris + f1.scene.trans_tris,
                        f1.scene.tri_count,
                        "OPQ + TRN must equal scene tri_count"
                    );
                    assert!(f1.scene.tri_count > 100, "scene {} empty", scene_idx);
                    assert!(f1.ui.glyph_tris > 1000, "scene {} missing vector glyph tris", scene_idx);
                    assert!(f1.scene.data.iter().all(|v| v.is_finite()));
                    assert!(f1.ui.data.iter().all(|v| v.is_finite()));
                    if scene_idx == 4 {
                        assert_eq!(f1.sort_bypassed, flatten_2d);
                    }
                }
            }
        }
    }

    #[test]
    fn studio_state_word_roundtrip_and_pointer_hit_testing() {
        let mut st = StudioState::default();
        let zones = compute_ui_layout(1280.0, 720.0);
        let z_wire = zones.iter().find(|z| z.id == WIDGET_MODE_1).expect("mode_1");
        assert_eq!(studio_pointer_down(&mut st, z_wire.x + 10.0, z_wire.y + 10.0), 1);
        assert_eq!(st.render_mode, 1);

        let z_flat = zones.iter().find(|z| z.id == WIDGET_BTN_FLATTEN).expect("btn_flatten");
        assert_eq!(studio_pointer_down(&mut st, z_flat.x + 10.0, z_flat.y + 10.0), 1);
        assert!(st.flatten_2d);

        let z_s5 = zones.iter().find(|z| z.id == WIDGET_SCENE_4).expect("scene_4");
        assert_eq!(studio_pointer_down(&mut st, z_s5.x + 10.0, z_s5.y + 10.0), 1);
        assert_eq!(st.scene_index, 4);

        let z_sh0 = zones.iter().find(|z| z.id == WIDGET_SHADER_0).expect("shader_0");
        assert_eq!(studio_pointer_down(&mut st, z_sh0.x + 10.0, z_sh0.y + 10.0), 1);
        assert_eq!(st.shader_preset, 0);

        let z_f2 = zones.iter().find(|z| z.id == WIDGET_FONT_2).expect("font_2");
        assert_eq!(studio_pointer_down(&mut st, z_f2.x + 10.0, z_f2.y + 10.0), 1);
        assert_eq!(st.font_style, 2);

        let words = st.to_words();
        let restored = StudioState::from_words(&words);
        assert_eq!(st, restored);
    }

    #[test]
    fn studio_tab_cycles_focused_widget_and_emits_visible_focus_ring() {
        let mut st = StudioState {
            auto_orbit: false,
            ..StudioState::default()
        };
        let f0 = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
        assert_eq!(st.focused_id, WIDGET_NONE);

        studio_key_down(&mut st, b'\t' as u32);
        assert_ne!(st.focused_id, WIDGET_NONE);
        let first_focus = st.focused_id;

        // Focus persists across to_words/from_words serialization
        let words = st.to_words();
        assert_eq!(StudioState::from_words(&words).focused_id, first_focus);

        let f1 = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
        assert!(
            f1.ui.tri_count > f0.ui.tri_count,
            "Tab focus ring must emit extra UI triangles ({} vs {})",
            f1.ui.tri_count,
            f0.ui.tri_count
        );
        assert_ne!(f1.frame_sha256, f0.frame_sha256);

        studio_key_down(&mut st, b'\t' as u32);
        assert_ne!(st.focused_id, first_focus, "second Tab must advance focus");
    }

    #[test]
    fn studio_ui_static_cache_hits_and_matches_uncached_bit_for_bit() {
        for scene_idx in [0u32, 1, 5] {
            let mut st_uncached = StudioState {
                scene_index: scene_idx,
                auto_orbit: true,
                builder_active: scene_idx == 5,
                ..StudioState::default()
            };
            let mut st_cached = st_uncached;
            let mut cache = StudioUiStaticCacheMeta::default();

            let cold = studio_render_frame_with_ui_cache(
                &mut st_cached,
                1280.0,
                720.0,
                0.016,
                None,
                None,
                Some(&mut cache),
            );
            assert!(!cold.ui_cache_hit, "first frame must be a cache miss");
            assert!(cache.valid);
            assert!(cold.ui_static_floats > 0);

            let ref_f0 = studio_render_frame_with_builder(&mut st_uncached, 1280.0, 720.0, 0.016, None, None);
            assert_eq!(cold.frame_sha256, ref_f0.frame_sha256);
            assert_eq!(cold.ui.data, ref_f0.ui.data);

            // Advance several animated frames: static UI cache must HIT while producing exact same SHA-256 & concatenated UI buffer!
            for _ in 0..5 {
                let warm = studio_render_frame_with_ui_cache(
                    &mut st_cached,
                    1280.0,
                    720.0,
                    0.016,
                    None,
                    None,
                    Some(&mut cache),
                );
                let ref_fn = studio_render_frame_with_builder(&mut st_uncached, 1280.0, 720.0, 0.016, None, None);
                assert!(warm.ui_cache_hit, "animated frame on scene {} must hit static UI cache", scene_idx);
                assert_eq!(warm.ui_static_floats, cold.ui_static_floats);
                assert_eq!(warm.frame_sha256, ref_fn.frame_sha256);
                assert_eq!(warm.hit_zones.len(), ref_fn.hit_zones.len());
                assert_eq!(st_cached.last_ui_tris, st_uncached.last_ui_tris);
                let sf = warm.ui_static_floats as usize;
                let mut reconstructed = cold.ui.data[..sf].to_vec();
                reconstructed.extend_from_slice(&warm.ui.data);
                assert_eq!(reconstructed, ref_fn.ui.data, "concatenated [ui_static | ui_dyn] must match uncached bit-for-bit");
            }
        }

        // Changing discrete UI chrome invalidates static cache cleanly; Tab focus change hits cache cleanly!
        let mut st = StudioState {
            auto_orbit: false,
            ..StudioState::default()
        };
        let mut cache = StudioUiStaticCacheMeta::default();
        let _ = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        let f_hit = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(f_hit.ui_cache_hit);

        // Tab focus ring lives in ui_dyn -> cache STILL HITS!
        studio_key_down(&mut st, b'\t' as u32);
        let f_tab = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(f_tab.ui_cache_hit, "Tab focus change must preserve static UI cache hit");

        // Changing render mode invalidates static UI cache!
        st.render_mode = 1;
        let f_mode = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(!f_mode.ui_cache_hit, "render_mode change must invalidate static UI cache");

        let _ = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        st.shader_preset = (st.shader_preset + 1) % SHADER_PRESET_COUNT;
        let f_shader = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(!f_shader.ui_cache_hit, "shader_preset change must invalidate static UI cache");

        let _ = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        st.hover_id = WIDGET_MODE_0;
        let f_hover = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(!f_hover.ui_cache_hit, "hover_id change must invalidate static UI cache");

        let _ = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        st.zoom = 1.75;
        let f_zoom = studio_render_frame_with_ui_cache(&mut st, 1280.0, 720.0, 0.0, None, None, Some(&mut cache));
        assert!(!f_zoom.ui_cache_hit, "zoom change must invalidate static UI cache");
    }

    #[test]
    fn studio_cad_workbench_splats_camera_snaps_and_24px_targets() {
        let mut st = StudioState::default();
        let zones = compute_ui_layout_for_state(&st, 1280.0, 720.0);
        // Every interactive desktop hitzone MUST satisfy Appendix F >= 24x24 px!
        for z in &zones {
            if z.id != WIDGET_NONE && z.id < 100 {
                assert!(
                    z.w >= 24.0 && z.h >= 24.0,
                    "widget {} ({}) too small: {}x{}",
                    z.id,
                    widget_label(z.id),
                    z.w,
                    z.h
                );
            }
        }

        // Camera snap pills (`ISO`, `TOP`, `FRONT`, `RIGHT`) + Scene 07 LUMINA 3DGS
        let z_top = zones.iter().find(|z| z.id == WIDGET_CAM_TOP).expect("cam_top");
        assert_eq!(studio_pointer_down(&mut st, z_top.x + 8.0, z_top.y + 8.0), 1);
        assert!(st.pitch > 1.0 && !st.auto_orbit);

        let z_s7 = zones.iter().find(|z| z.id == WIDGET_SCENE_6).expect("scene_6");
        assert_eq!(studio_pointer_down(&mut st, z_s7.x + 8.0, z_s7.y + 8.0), 1);
        assert_eq!(st.scene_index, 6);

        let f_s7 = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
        assert!(f_s7.splat_count >= 1500, "Scene 07 must emit >= 1500 EWA splats, got {}", f_s7.splat_count);
        assert_eq!(f_s7.splats.len(), (f_s7.splat_count as usize) * STUDIO_SPLAT_STRIDE_F32);
        assert!(f_s7.splats.iter().all(|v| v.is_finite()));

        // Toggle splats OFF via WIDGET_TOG_SPLATS -> 0 splats
        let z_sp = zones.iter().find(|z| z.id == WIDGET_TOG_SPLATS).expect("tog_splats");
        assert_eq!(studio_pointer_down(&mut st, z_sp.x + 8.0, z_sp.y + 8.0), 1);
        assert!(!st.show_splats);
        let f_off = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
        assert_eq!(f_off.splat_count, 0);

        // Occlusion Lab (Scene 04) emits 0 splats even when show_splats is enabled
        st.show_splats = true;
        st.scene_index = 3;
        let f_occ = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
        assert_eq!(f_occ.splat_count, 0);
    }

    #[test]
    fn p3_workbench_layout_all_modes_and_panes_non_overlapping() {
        for mode in [BuilderMode::Play, BuilderMode::Craft, BuilderMode::Engineer] {
            for pane in WorkbenchPane::ALL {
                let lay = WorkbenchLayout::compute(1280.0, 720.0, mode, pane);
                assert!(lay.topbar.w >= 320.0 && lay.topbar.h >= 32.0);
                assert!(lay.canvas.visible && lay.canvas.w > 100.0 && lay.canvas.h > 100.0);
                // Active pane must always be visible or mapped cleanly
                assert_eq!(lay.active_pane, pane);
                assert_eq!(lay.mode, mode);
            }
        }
        let eng = WorkbenchLayout::compute(1280.0, 720.0, BuilderMode::Engineer, WorkbenchPane::Dsl);
        assert!(eng.dsl.visible && eng.inspector.visible && eng.bottom_dock.visible);
        assert!(eng.canvas.x + eng.canvas.w <= eng.inspector.x + 1.0);
        assert!(eng.dsl.x + eng.dsl.w <= eng.canvas.x + 1.0);
    }
}

// ============================================================================
// Converged Pure-Vector `VUX-Studio` Multi-Pane Workbench Layout (`VUX-SPEC-12` P3.1)
// ============================================================================

/// Canonical 7-pane converged `VUX-Studio` workbench panels (`VUX-SPEC-12` P3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WorkbenchPane {
    Canvas = 0,
    Dsl = 1,
    GenUi = 2,
    Inspector = 3,
    Timeline = 4,
    TargetMatrix = 5,
    ProblemsProofs = 6,
}

impl WorkbenchPane {
    pub const ALL: [Self; 7] = [
        Self::Canvas,
        Self::Dsl,
        Self::GenUi,
        Self::Inspector,
        Self::Timeline,
        Self::TargetMatrix,
        Self::ProblemsProofs,
    ];

    pub const fn from_u8(v: u8) -> Self {
        match v % 7 {
            0 => Self::Canvas,
            1 => Self::Dsl,
            2 => Self::GenUi,
            3 => Self::Inspector,
            4 => Self::Timeline,
            5 => Self::TargetMatrix,
            _ => Self::ProblemsProofs,
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Canvas => "canvas",
            Self::Dsl => "dsl",
            Self::GenUi => "genui",
            Self::Inspector => "inspector",
            Self::Timeline => "timeline",
            Self::TargetMatrix => "target_matrix",
            Self::ProblemsProofs => "problems_proofs",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Canvas => "CANVAS",
            Self::Dsl => "DSL",
            Self::GenUi => "GENUI",
            Self::Inspector => "INSPECT",
            Self::Timeline => "TIMELINE",
            Self::TargetMatrix => "TARGETS",
            Self::ProblemsProofs => "PROOFS",
        }
    }
}

/// Deterministic CSS-pixel rectangle for a single workbench pane (`0` overlap guarantee).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub visible: bool,
}

impl PaneRect {
    pub const HIDDEN: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
        visible: false,
    };

    #[inline]
    pub fn contains(self, px: f64, py: f64) -> bool {
        self.visible
            && px >= self.x
            && px <= self.x + self.w
            && py >= self.y
            && py <= self.y + self.h
    }
}

/// Deterministic multi-pane geometry for `VUX-Studio` across `BuilderMode::{Play, Craft, Engineer}`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkbenchLayout {
    pub width: f64,
    pub height: f64,
    pub mode: BuilderMode,
    pub active_pane: WorkbenchPane,
    pub topbar: PaneRect,
    pub dsl: PaneRect,
    pub canvas: PaneRect,
    pub inspector: PaneRect,
    pub bottom_dock: PaneRect,
}

impl WorkbenchLayout {
    pub fn compute(w: f64, h: f64, mode: BuilderMode, active_pane: WorkbenchPane) -> Self {
        let width = if w.is_finite() { w } else { 1280.0 }.clamp(320.0, 4096.0);
        let height = if h.is_finite() { h } else { 720.0 }.clamp(240.0, 2160.0);
        let pad = 6.0;
        let top_h = 44.0;
        let topbar = PaneRect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: top_h,
            visible: true,
        };
        let body_y = top_h + pad;
        let body_h = (height - body_y - pad).max(120.0);

        match mode {
            BuilderMode::Play => Self {
                width,
                height,
                mode,
                active_pane,
                topbar,
                dsl: PaneRect::HIDDEN,
                canvas: PaneRect {
                    x: pad,
                    y: body_y,
                    w: (width - 2.0 * pad).max(120.0),
                    h: body_h,
                    visible: true,
                },
                inspector: PaneRect::HIDDEN,
                bottom_dock: PaneRect::HIDDEN,
            },
            BuilderMode::Craft => {
                let insp_w = (width * 0.24).clamp(220.0, 340.0).min(width * 0.42);
                let dock_h = (body_h * 0.24).clamp(110.0, 190.0);
                let main_h = (body_h - dock_h - pad).max(120.0);
                let canvas_w = (width - insp_w - 3.0 * pad).max(160.0);
                Self {
                    width,
                    height,
                    mode,
                    active_pane,
                    topbar,
                    dsl: PaneRect::HIDDEN,
                    canvas: PaneRect {
                        x: pad,
                        y: body_y,
                        w: canvas_w,
                        h: main_h,
                        visible: true,
                    },
                    inspector: PaneRect {
                        x: pad + canvas_w + pad,
                        y: body_y,
                        w: insp_w,
                        h: main_h,
                        visible: true,
                    },
                    bottom_dock: PaneRect {
                        x: pad,
                        y: body_y + main_h + pad,
                        w: (width - 2.0 * pad).max(160.0),
                        h: dock_h,
                        visible: true,
                    },
                }
            }
            BuilderMode::Engineer => {
                let left_w = (width * 0.30).clamp(220.0, 440.0).min(width * 0.36);
                let right_w = (width * 0.23).clamp(200.0, 320.0).min(width * 0.30);
                let dock_h = (body_h * 0.24).clamp(110.0, 190.0);
                let main_h = (body_h - dock_h - pad).max(120.0);
                let canvas_w = (width - left_w - right_w - 4.0 * pad).max(160.0);
                Self {
                    width,
                    height,
                    mode,
                    active_pane,
                    topbar,
                    dsl: PaneRect {
                        x: pad,
                        y: body_y,
                        w: left_w,
                        h: main_h,
                        visible: true,
                    },
                    canvas: PaneRect {
                        x: pad + left_w + pad,
                        y: body_y,
                        w: canvas_w,
                        h: main_h,
                        visible: true,
                    },
                    inspector: PaneRect {
                        x: pad + left_w + pad + canvas_w + pad,
                        y: body_y,
                        w: right_w,
                        h: main_h,
                        visible: true,
                    },
                    bottom_dock: PaneRect {
                        x: pad,
                        y: body_y + main_h + pad,
                        w: (width - 2.0 * pad).max(160.0),
                        h: dock_h,
                        visible: true,
                    },
                }
            }
        }
    }

    /// Hit-tests `(px, py)` against the active multi-pane layout rectangles.
    pub fn hit_test_pane(&self, px: f64, py: f64) -> WorkbenchPane {
        if self.dsl.contains(px, py) {
            if self.active_pane == WorkbenchPane::GenUi {
                WorkbenchPane::GenUi
            } else {
                WorkbenchPane::Dsl
            }
        } else if self.inspector.contains(px, py) {
            WorkbenchPane::Inspector
        } else if self.bottom_dock.contains(px, py) {
            match self.active_pane {
                WorkbenchPane::Timeline
                | WorkbenchPane::TargetMatrix
                | WorkbenchPane::ProblemsProofs => self.active_pane,
                _ => WorkbenchPane::ProblemsProofs,
            }
        } else {
            WorkbenchPane::Canvas
        }
    }
}
