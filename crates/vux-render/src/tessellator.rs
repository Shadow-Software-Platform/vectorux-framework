//! Analytical Vector Tessellator, Hole-Bridging Ear-Clipping, & Zero-Z-Buffer Barycentric
//! Wireframe Pipeline (`DIR-05`, `ADR-02`, `ADR-05`, `ADR-06`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - Zero third-party dependencies; uses strictly `vux_math::det_f64` transcendentals for
//!   100.0% bit-exact cross-ISA determinism (`x86_64` == `wasm32-unknown-unknown`).
//! - Enforces 0-byte hardware Z-buffer (`depth: false`, `gl.disable(gl.DEPTH_TEST)`):
//!   non-transparent (`opaque = true`) geometry obscures behind it strictly via BSP/painter
//!   back-to-front tessellation triangles in BOTH `SolidVector` and `OccludedWire` modes,
//!   while transparent (`opaque = false`) geometry preserves translucency and never occludes.
//! - Every UI panel, interactive widget, 3D solid, and `vux-font` glyph compiles to unified
//!   18-float (`72 B`) barycentric vertices supporting instant full-screen `XRayWire` audit.

use alloc::vec;
use alloc::vec::Vec;

use vux_bsp::DynamicSlab;
use vux_font::{
    GlyphRunSpan, PositionedGlyph, StrokeSegmentF64, build_mode2_contours, for_each_stroke_f64,
    kern_pair_em_q16, lookup_glyph_mode1,
};
use vux_math::{
    ContourSeg2D, GradientStop, OklchColor, PI, PaintStyle, PrimitiveGeom, Q16_ZERO,
    RenderPrimitive, Vec2, Vec3, abs_f64, oklch_to_linear_srgb_clamped, pow_f64, q16_to_f64,
    sin_cos_f64, sqrt_f64, tan_f64,
};

use crate::backend::eval_paint_style;
use crate::vector_foundry::{GlyphMeshCache, build_closed_band_outline};

/// Exact float count per packed WebGL2 barycentric vertex (`18 * 4 = 72 bytes`).
///
/// Layout:
/// - `[0..3]`   `a_pos`    (`vec3`)
/// - `[3..6]`   `a_normal` (`vec3`)
/// - `[6..10]`  `a_color`  (`vec4`, linear sRGB + alpha from OKLCH)
/// - `[10..13]` `a_bary`   (`vec3`, `(1,0,0)` / `(0,1,0)` / `(0,0,1)`)
/// - `[13..16]` `a_edge`   (`vec3`, opposite-edge structural weight `1.0` contour vs `0.35` interior)
/// - `[16..18]` `a_meta`   (`vec2`, `x = opaque (0|1)`, `y = layer 0..4`)
pub const VERTEX_STRIDE_F32: usize = 18;

/// Layer tag constants written to `a_meta.y`.
pub const LAYER_SCENE_SOLID: f32 = 0.0;
pub const LAYER_UI_PANEL: f32 = 1.0;
pub const LAYER_UI_WIDGET: f32 = 2.0;
pub const LAYER_GLYPH: f32 = 3.0;
pub const LAYER_BSP_ACCENT: f32 = 4.0;
pub const LAYER_SCENE_ACCENT: f32 = 5.0;
pub const LAYER_SCENE_ANODIZED: f32 = 6.0;

/// Canonical WebGL2 `#version 300 es` analytical tessellation & wireframe vertex shader.
pub const TESS_VERTEX_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;
layout(location = 3) in vec3 a_bary;
layout(location = 4) in vec3 a_edge;
layout(location = 5) in vec2 a_meta;

uniform mat4 u_mvp;

out vec3 v_normal;
out vec4 v_color;
out vec3 v_bary;
out vec3 v_edge;
out vec2 v_meta;
out vec3 v_world;

void main() {
  v_normal = a_normal;
  v_color = a_color;
  v_bary = a_bary;
  v_edge = a_edge;
  v_meta = a_meta;
  v_world = a_pos;
  gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

/// Canonical WebGL2 `#version 300 es` analytical multi-shader + hidden-line tessellation occlusion
/// + full X-Ray wireframe fragment shader (0-byte hardware Z-buffer, hoisted `fwidth`).
///
/// Supports 5 zero-texture procedural analytical CAD shader presets (`u_shader_preset`):
/// - `0`: `01 PBR METAL` — KeyShot/Plasticity Cook-Torrance GGX + brushed anisotropy + softbox IBL.
/// - `1`: `02 X-GLASS` — Precision translucent CAD inspection glass + Fresnel silhouette contours.
/// - `2`: `03 LAB SCOPE` — Dark laboratory amber-slate phosphor + subtle technical scanlines.
/// - `3`: `04 CAD CLAY` — Industrial design studio matcap clay + razor-sharp B-Rep crease ink.
/// - `4`: `05 DAYLIGHT` — Clean daylight architectural CAD/Web UI shading + technical blueprint wire.
pub const TESS_FRAGMENT_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;

in vec3 v_normal;
in vec4 v_color;
in vec3 v_bary;
in vec3 v_edge;
in vec2 v_meta;
in vec3 v_world;

uniform int u_render_mode;    // 0 = SOLID SHADED, 1 = OCCLUDED HIDDEN-LINE, 2 = X-RAY WIRE
uniform int u_shader_preset;  // 0 = PBR METAL, 1 = X-GLASS, 2 = LAB SCOPE, 3 = CAD CLAY, 4 = DAYLIGHT
uniform float u_flat_2d;      // 1.0 = 2D FLATTEN UI max-perf mode, 0.0 = 3D BSP
uniform float u_wire_all;     // 1.0 = all tessellation triangles, 0.0 = structural contours
uniform float u_wire_width;   // wireframe stroke width in physical pixels
uniform float u_time;         // elapsed deterministic animation time in seconds
uniform vec3 u_bg_color;      // exact linear viewport background for opaque hidden-line masking
uniform vec3 u_light_dir;     // normalized key light direction
uniform vec3 u_eye_pos;       // camera eye in 3D space (or +Z for UI)
uniform float u_linear_out;   // 1.0 = HDR linear output to RGBA16F FBO, 0.0 = direct sRGB output

out vec4 fragColor;

vec3 linearToSrgb(vec3 c) {
  vec3 cl = clamp(c, 0.0, 1.0);
  vec3 lo = cl * 12.92;
  vec3 hi = 1.055 * pow(cl, vec3(1.0 / 2.4)) - 0.055;
  return mix(hi, lo, step(cl, vec3(0.0031308)));
}

vec4 encodeOut(vec3 linRgb, float a) {
  if (u_linear_out > 0.5) {
    return vec4(max(linRgb, vec3(0.0)), a);
  }
  return vec4(linearToSrgb(linRgb), a);
}

float ggxD(float ndh, float rough) {
  float a = rough * rough;
  float a2 = a * a;
  float d = ndh * ndh * (a2 - 1.0) + 1.0;
  return a2 / max(3.14159265 * d * d, 1e-4);
}

void main() {
  // Hoist screen-space derivatives strictly outside all branches (Number One Lesson #20).
  vec3 fw = max(fwidth(v_bary), vec3(1e-5));
  vec3 aAll = smoothstep(vec3(0.0), fw * u_wire_width, v_bary);
  float wireAll = 1.0 - min(min(aAll.x, aAll.y), aAll.z);

  vec3 bStruct = mix(vec3(1.0), v_bary, step(0.75, v_edge));
  vec3 aStruct = smoothstep(vec3(0.0), fw * (u_wire_width * 1.12), bStruct);
  float wireStruct = 1.0 - min(min(aStruct.x, aStruct.y), aStruct.z);

  float isOpaque = step(0.5, v_meta.x);
  float layer = v_meta.y;
  bool isWeb = (u_shader_preset == 4);
  bool isScene = (layer < 0.5) || (layer > 4.5);
  bool isUiChrome = (layer > 0.5 && layer < 2.5);
  bool isGlyph = (layer > 2.5 && layer < 3.5);
  bool isBsp = (layer > 3.5 && layer < 4.5);

  // Watchmaker / ISO 128 Technical Drafting Wireframe Ink (Zero Neon!)
  vec3 wireCol;
  if (isWeb) {
    if (isScene) {
      wireCol = mix(vec3(0.10, 0.22, 0.44), v_color.rgb * 0.50, 0.22);
    } else if (layer < 1.5) {
      wireCol = vec3(0.24, 0.34, 0.52);
    } else if (layer < 2.5) {
      wireCol = vec3(0.14, 0.30, 0.64);
    } else if (isGlyph) {
      wireCol = vec3(0.08, 0.12, 0.20);
    } else {
      wireCol = vec3(0.72, 0.46, 0.14);
    }
  } else if (isScene) {
    wireCol = mix(vec3(0.80, 0.81, 0.84), v_color.rgb * 1.15, 0.42);
  } else if (layer < 1.5) {
    wireCol = vec3(0.54, 0.46, 0.32);
  } else if (layer < 2.5) {
    wireCol = mix(v_color.rgb, vec3(0.82, 0.68, 0.42), 0.55);
  } else if (isGlyph) {
    wireCol = mix(v_color.rgb, vec3(0.92, 0.90, 0.86), 0.35);
  } else {
    wireCol = vec3(0.78, 0.62, 0.36);
  }

  if (u_render_mode == 0) {
    vec3 outRgb = v_color.rgb;
    float outAlpha = v_color.a;

    if (isWeb) {
      if (isScene) {
        if (u_flat_2d > 0.5) {
          outRgb = v_color.rgb;
        } else {
          vec3 n = normalize(v_normal);
          vec3 viewDir = normalize(u_eye_pos - v_world);
          if (dot(n, viewDir) < 0.0) n = -n;
          vec3 Lkey = normalize(u_light_dir);
          vec3 Lfill = normalize(vec3(-0.70, 0.26, 0.52));
          float ndl = max(dot(n, Lkey), 0.0);
          float ndf = max(dot(n, Lfill), 0.0);
          vec3 halfV = normalize(Lkey + viewDir);
          float spec = ggxD(max(dot(n, halfV), 0.0), 0.24) * 0.14;
          outRgb = clamp(v_color.rgb * (0.54 + 0.44 * ndl + 0.14 * ndf) + vec3(spec), 0.0, 1.0);
          outRgb = mix(outRgb, vec3(0.14, 0.18, 0.24), wireStruct * 0.18);
        }
      }
      fragColor = encodeOut(outRgb, outAlpha);
      return;
    }

    if (isBsp) {
      vec3 col = vec3(0.76, 0.62, 0.38);
      float a = clamp(v_color.a * 0.28 + wireStruct * 0.26, 0.0, 0.42);
      fragColor = encodeOut(col, a);
      return;
    }

    if (isScene) {
      if (u_flat_2d > 0.5) {
        if (u_shader_preset == 2) {
          float scan = 0.86 + 0.14 * sin(gl_FragCoord.y * 2.1 + u_time * 3.0);
          outRgb = v_color.rgb * scan + vec3(0.78, 0.58, 0.24) * wireStruct * 0.35;
        } else if (u_shader_preset == 3) {
          outRgb = mix(v_color.rgb * 1.04, vec3(0.04, 0.045, 0.055), wireStruct * 0.72);
        } else {
          outRgb = mix(v_color.rgb, wireCol * 1.05, wireStruct * 0.08);
        }
      } else {
        vec3 n = normalize(v_normal);
        vec3 V = normalize(u_eye_pos - v_world);
        if (dot(n, V) < 0.0) n = -n;
        float ndv = max(dot(n, V), 0.001);
        float fresnel = pow(1.0 - ndv, 4.0);

        vec3 Lkey  = normalize(vec3(0.58, 0.78, 0.46));
        vec3 Lfill = normalize(vec3(-0.74, 0.26, 0.54));
        vec3 Lrim  = normalize(vec3(-0.32, 0.56, -0.78));
        float ndl  = max(dot(n, Lkey), 0.0);
        float ndF  = max(dot(n, Lfill), 0.0);
        float ndR  = max(dot(n, Lrim), 0.0);
        vec3 Hkey  = normalize(Lkey + V);
        vec3 Hrim  = normalize(Lrim + V);
        float ndh  = max(dot(n, Hkey), 0.0);
        float ndhR = max(dot(n, Hrim), 0.0);

        if (u_shader_preset == 0) {
          // 01 PBR METAL — KeyShot/Plasticity Machined Metals + Bead-Blasted Aluminum + Softbox IBL
          bool isAnodized = (layer > 5.5);
          bool isAccent = (layer > 4.5 && layer < 5.5);
          float metallic = isAnodized ? 0.35 : 0.88;
          float rough = isAnodized ? 0.34 : (isAccent ? 0.16 : 0.22);
          vec3 F0 = mix(vec3(0.04), v_color.rgb, metallic);
          vec3 F = F0 + (1.0 - F0) * pow(1.0 - ndv, 5.0);

          float Dk = ggxD(ndh, rough);
          float Dr = ggxD(ndhR, 0.28);

          vec3 R = reflect(-V, n);
          float topBox = smoothstep(0.42, 0.84, R.y) * smoothstep(-0.25, 0.55, R.x);
          float sideStrip = exp(-pow((R.y - 0.12) * 5.6, 2.0)) * smoothstep(0.35, -0.55, R.x);
          vec3 ibl = vec3(1.10, 0.99, 0.86) * topBox * 0.72
                   + vec3(0.76, 0.84, 0.95) * sideStrip * 0.54
                   + vec3(0.04, 0.045, 0.055);

          vec3 anisoT = normalize(cross(n, vec3(0.0, 1.0, 0.01)));
          float tdh = dot(anisoT, Hkey);
          float aniso = pow(max(1.0 - tdh * tdh, 0.0), 30.0) * ndl * (isAnodized ? 0.08 : 0.34);

          vec3 keyL = vec3(1.18, 1.06, 0.92);
          vec3 fillL = vec3(0.58, 0.68, 0.82);
          vec3 rimL = vec3(1.02, 0.95, 0.84);
          vec3 diff = v_color.rgb * (1.0 - metallic * 0.80) * (0.08 + 0.86 * ndl * keyL + 0.30 * ndF * fillL + 0.14 * ndR * rimL);
          vec3 spec = F * (keyL * Dk * 0.22 + rimL * Dr * 0.18 + vec3(aniso));
          outRgb = diff + spec + ibl * F * (0.45 + 0.55 * fresnel);

          if (isAccent) {
            outRgb += v_color.rgb * (0.28 + 0.35 * fresnel);
          }
          // Crisp CAD B-Rep edge highlight
          outRgb = mix(outRgb, mix(outRgb * 1.42, vec3(0.86, 0.84, 0.80), 0.30), wireStruct * 0.26);
        } else if (u_shader_preset == 1) {
          // 02 X-GLASS — Precision Translucent CAD Inspection Glass
          float spec = ggxD(ndh, 0.10) * 0.42;
          outRgb = v_color.rgb * (0.20 + 0.45 * ndl) + vec3(0.78, 0.84, 0.92) * fresnel * 0.72 + vec3(spec);
          outRgb = mix(outRgb, vec3(0.88, 0.86, 0.82), wireStruct * 0.40);
          outAlpha = clamp(0.34 + fresnel * 0.50 + wireStruct * 0.34, 0.30, 0.92);
        } else if (u_shader_preset == 2) {
          // 03 LAB SCOPE — Precision Amber Instrument Scan
          float scan = 0.84 + 0.16 * sin(gl_FragCoord.y * 2.2 + u_time * 3.0);
          outRgb = v_color.rgb * (0.22 + 0.64 * ndl) * scan + vec3(0.86, 0.66, 0.32) * fresnel * 0.58;
          outRgb = mix(outRgb, vec3(0.92, 0.76, 0.44), wireStruct * 0.46);
        } else {
          // 04 CAD CLAY — Industrial Design Studio Matcap Clay + Technical Edge Ink
          vec3 clayBase = mix(vec3(0.76, 0.74, 0.71), v_color.rgb, 0.24);
          float matcap = 0.24 + 0.62 * ndl + 0.18 * ndF + pow(ndh, 24.0) * 0.14;
          float rim = pow(1.0 - ndv, 3.0) * 0.20;
          outRgb = clayBase * matcap + vec3(rim);
          outRgb = mix(outRgb, vec3(0.05, 0.055, 0.068), wireStruct * 0.76);
        }
      }
    } else if (isUiChrome) {
      // Matte CAD Workbench Chrome (zero neon edge bleed in SOLID mode)
      float uiEdge = (u_shader_preset == 2) ? 0.18 : 0.0;
      outRgb = mix(v_color.rgb, wireCol * 1.05, wireStruct * uiEdge);
    }
    fragColor = encodeOut(outRgb, outAlpha);
    return;
  }

  if (u_render_mode == 1) {
    float interiorWeight = isScene ? 0.44 : (isGlyph ? 0.60 : 0.22);
    float wVis = (u_wire_all > 0.5) ? max(wireStruct, wireAll * interiorWeight) : wireStruct;
    if (isOpaque > 0.5) {
      vec3 maskBg = isWeb
        ? (isUiChrome ? vec3(0.955, 0.962, 0.974) : u_bg_color)
        : (isUiChrome ? (u_bg_color * 1.25) : u_bg_color);
      vec3 col = mix(maskBg, wireCol, wVis);
      fragColor = encodeOut(col, 1.0);
    } else {
      if (wVis < 0.025) discard;
      fragColor = encodeOut(wireCol, wVis * clamp(v_color.a * 1.45, 0.30, 0.90));
    }
    return;
  }

  float interiorWeight = isScene ? 0.58 : (isGlyph ? 0.70 : 0.28);
  float wVis = (u_wire_all > 0.5) ? max(wireStruct, wireAll * interiorWeight) : wireStruct;
  if (wVis < 0.025) discard;
  float alpha = isGlyph ? (wVis * 0.96) : (wVis * 0.86);
  fragColor = encodeOut(wireCol, alpha);
}
"#;

/// Total number of procedural GLSL 300 es shader presets.
pub const SHADER_PRESET_COUNT: u32 = 5;

/// Canonical procedural analytical shader presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ShaderPreset {
    PbrAniso = 0,
    HoloGlass = 1,
    CyberCrt = 2,
    ToonCad = 3,
    WebUi = 4,
}

impl ShaderPreset {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v % SHADER_PRESET_COUNT {
            0 => Self::PbrAniso,
            1 => Self::HoloGlass,
            2 => Self::CyberCrt,
            3 => Self::ToonCad,
            _ => Self::WebUi,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PbrAniso => "01 PBR METAL",
            Self::HoloGlass => "02 X-GLASS",
            Self::CyberCrt => "03 LAB SCOPE",
            Self::ToonCad => "04 CAD CLAY",
            Self::WebUi => "05 DAYLIGHT",
        }
    }

    #[inline]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::PbrAniso => "PBR METAL",
            Self::HoloGlass => "X-GLASS",
            Self::CyberCrt => "LAB SCOPE",
            Self::ToonCad => "CAD CLAY",
            Self::WebUi => "DAYLIGHT",
        }
    }
}

/// Render pipeline mode for `DIR-05` tessellation & wireframe verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum TessRenderMode {
    SolidVector = 0,
    OccludedWire = 1,
    XRayWire = 2,
}

impl TessRenderMode {
    #[inline]
    pub const fn from_u32(v: u32) -> Self {
        match v % 3 {
            0 => Self::SolidVector,
            1 => Self::OccludedWire,
            _ => Self::XRayWire,
        }
    }
}

/// Converts a perceptual `OklchColor` into `[r, g, b, a]` linear sRGB `f32` via `vux-math`.
#[inline]
pub fn oklch_deg_to_lin_f32(l: f64, c: f64, h_deg: f64, a: f64) -> [f32; 4] {
    let col = OklchColor::new(l, c, h_deg * (PI / 180.0), a);
    match oklch_to_linear_srgb_clamped(col) {
        Ok(lin) => [lin.r as f32, lin.g as f32, lin.b as f32, lin.a as f32],
        Err(_) => [0.5, 0.5, 0.5, a as f32],
    }
}

/// Packed GPU triangle stream (`18` `f32` floats per vertex, `54` floats per triangle).
#[derive(Debug, Clone, Default)]
pub struct TriBuffer {
    pub data: Vec<f32>,
    pub tri_count: u32,
    pub opaque_tris: u32,
    pub trans_tris: u32,
    pub glyph_tris: u32,
}

impl TriBuffer {
    #[inline]
    pub fn with_capacity_tris(cap_tris: usize) -> Self {
        Self {
            data: Vec::with_capacity(cap_tris.saturating_mul(3 * VERTEX_STRIDE_F32)),
            tri_count: 0,
            opaque_tris: 0,
            trans_tris: 0,
            glyph_tris: 0,
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.data.clear();
        self.tri_count = 0;
        self.opaque_tris = 0;
        self.trans_tris = 0;
        self.glyph_tris = 0;
    }

    /// Appends one barycentric-annotated triangle.
    ///
    /// Edge weights map as: `e0 = edge(p0,p1)`, `e1 = edge(p1,p2)`, `e2 = edge(p2,p0)`.
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub fn push_tri(
        &mut self,
        p0: [f32; 3],
        p1: [f32; 3],
        p2: [f32; 3],
        n0: [f32; 3],
        n1: [f32; 3],
        n2: [f32; 3],
        col: [f32; 4],
        e0: f32,
        e1: f32,
        e2: f32,
        opaque: bool,
        layer: f32,
    ) {
        let op = if opaque { 1.0f32 } else { 0.0f32 };
        // Opposite edge of vertex 0 (bary.x == 0) is (p1,p2) -> e1.
        // Opposite edge of vertex 1 (bary.y == 0) is (p2,p0) -> e2.
        // Opposite edge of vertex 2 (bary.z == 0) is (p0,p1) -> e0.
        let edge_vec = [e1, e2, e0];

        self.data.extend_from_slice(&[
            p0[0], p0[1], p0[2], n0[0], n0[1], n0[2], col[0], col[1], col[2], col[3], 1.0, 0.0,
            0.0, edge_vec[0], edge_vec[1], edge_vec[2], op, layer,
            p1[0], p1[1], p1[2], n1[0], n1[1], n1[2], col[0], col[1], col[2], col[3], 0.0, 1.0,
            0.0, edge_vec[0], edge_vec[1], edge_vec[2], op, layer,
            p2[0], p2[1], p2[2], n2[0], n2[1], n2[2], col[0], col[1], col[2], col[3], 0.0, 0.0,
            1.0, edge_vec[0], edge_vec[1], edge_vec[2], op, layer,
        ]);

        self.tri_count = self.tri_count.saturating_add(1);
        if opaque {
            self.opaque_tris = self.opaque_tris.saturating_add(1);
        } else {
            self.trans_tris = self.trans_tris.saturating_add(1);
        }
        if layer > 2.5 && layer < 3.5 {
            self.glyph_tris = self.glyph_tris.saturating_add(1);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PendingTri3D {
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    n0: [f32; 3],
    n1: [f32; 3],
    n2: [f32; 3],
    col: [f32; 4],
    e0: f32,
    e1: f32,
    e2: f32,
    opaque: bool,
    layer: f32,
    z_layer: f64,
    dist_sq: f64,
    orig_idx: u32,
}

/// Deterministic zero-Z-buffer 3D triangle collector performing exact analytical-normal back-face
/// culling (disabled in `XRayWire`) and exact back-to-front Z-layer + painter sorting.
#[derive(Debug, Clone, Default)]
pub struct Scene3DTessellator {
    tris: Vec<PendingTri3D>,
}

impl Scene3DTessellator {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            tris: Vec::with_capacity(cap),
        }
    }

    pub fn clear(&mut self) {
        self.tris.clear();
    }

    #[inline]
    pub fn tri_len(&self) -> usize {
        self.tris.len()
    }

    /// Retags the material layer on triangles appended from `start` onwards.
    #[inline]
    pub fn set_range_layer(&mut self, start: usize, layer: f32) {
        for tri in self.tris.iter_mut().skip(start) {
            tri.layer = layer;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_tri(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        n0: Vec3,
        n1: Vec3,
        n2: Vec3,
        col: [f32; 4],
        e0: f32,
        e1: f32,
        e2: f32,
        opaque: bool,
        layer: f32,
        back_face_cull: bool,
        render_mode: TessRenderMode,
        eye: Vec3,
    ) {
        self.add_tri_layered(
            p0, p1, p2, n0, n1, n2, col, e0, e1, e2, opaque, layer, back_face_cull, render_mode,
            eye, 0.0,
        );
    }

    /// Adds a 3D triangle with an explicit monotonic BSP `z_layer` for wide planar HTML/UI slabs.
    #[allow(clippy::too_many_arguments)]
    pub fn add_tri_layered(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        n0: Vec3,
        n1: Vec3,
        n2: Vec3,
        col: [f32; 4],
        e0: f32,
        e1: f32,
        e2: f32,
        opaque: bool,
        layer: f32,
        back_face_cull: bool,
        render_mode: TessRenderMode,
        eye: Vec3,
        z_layer: f64,
    ) {
        let cx = (p0.x + p1.x + p2.x) * (1.0 / 3.0);
        let cy = (p0.y + p1.y + p2.y) * (1.0 / 3.0);
        let cz = (p0.z + p1.z + p2.z) * (1.0 / 3.0);
        if back_face_cull && render_mode != TessRenderMode::XRayWire {
            let fn_x = n0.x + n1.x + n2.x;
            let fn_y = n0.y + n1.y + n2.y;
            let fn_z = n0.z + n1.z + n2.z;
            let dot_eye = fn_x * (eye.x - cx) + fn_y * (eye.y - cy) + fn_z * (eye.z - cz);
            if dot_eye <= -0.02 {
                return;
            }
        }
        let dx = cx - eye.x;
        let dy = cy - eye.y;
        let dz = cz - eye.z;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let orig_idx = self.tris.len() as u32;
        self.tris.push(PendingTri3D {
            p0: [p0.x as f32, p0.y as f32, p0.z as f32],
            p1: [p1.x as f32, p1.y as f32, p1.z as f32],
            p2: [p2.x as f32, p2.y as f32, p2.z as f32],
            n0: [n0.x as f32, n0.y as f32, n0.z as f32],
            n1: [n1.x as f32, n1.y as f32, n1.z as f32],
            n2: [n2.x as f32, n2.y as f32, n2.z as f32],
            col,
            e0,
            e1,
            e2,
            opaque,
            layer,
            z_layer,
            dist_sq,
            orig_idx,
        });
    }

    /// Flushes all collected 3D triangles strictly Back-to-Front into `out` (0-byte Z-buffer).
    pub fn flush_back_to_front(&mut self, out: &mut TriBuffer) {
        self.flush_back_to_front_with_eye_z(1.0, out);
    }

    /// Flushes all collected 3D triangles sorting strictly by monotonic `z_layer * sign(eye_z)`
    /// first (eliminating oblique wide-slab centroid slicing on HTML cards!), then Euclidean `dist_sq`.
    pub fn flush_back_to_front_with_eye_z(&mut self, eye_z: f64, out: &mut TriBuffer) {
        let z_sign = if eye_z >= 0.0 { 1.0 } else { -1.0 };
        self.tris.sort_by(|a, b| {
            let dz = (a.z_layer - b.z_layer) * z_sign;
            if abs_f64(dz) > 1.0e-5 {
                dz.total_cmp(&0.0)
            } else {
                b.dist_sq
                    .total_cmp(&a.dist_sq)
                    .then_with(|| a.orig_idx.cmp(&b.orig_idx))
            }
        });
        for t in &self.tris {
            out.push_tri(
                t.p0, t.p1, t.p2, t.n0, t.n1, t.n2, t.col, t.e0, t.e1, t.e2, t.opaque, t.layer,
            );
        }
    }
}

// ============================================================================
// Pure-Rust det_f64 3D Math & Matrix Helpers
// ============================================================================

#[inline]
pub fn vec3_norm_det(v: Vec3) -> Vec3 {
    let l = sqrt_f64(v.x * v.x + v.y * v.y + v.z * v.z);
    if l > 1.0e-12 {
        Vec3::new(v.x / l, v.y / l, v.z / l)
    } else {
        Vec3::Z
    }
}

#[inline]
pub fn rot_euler_xyz(p: Vec3, rot: [f64; 3]) -> Vec3 {
    let mut x = p.x;
    let mut y = p.y;
    let mut z = p.z;
    if rot[2] != 0.0 {
        let (s, c) = sin_cos_f64(rot[2]);
        let nx = x * c - y * s;
        let ny = x * s + y * c;
        x = nx;
        y = ny;
    }
    if rot[0] != 0.0 {
        let (s, c) = sin_cos_f64(rot[0]);
        let ny = y * c - z * s;
        let nz = y * s + z * c;
        y = ny;
        z = nz;
    }
    if rot[1] != 0.0 {
        let (s, c) = sin_cos_f64(rot[1]);
        let nx = x * c + z * s;
        let nz = -x * s + z * c;
        x = nx;
        z = nz;
    }
    Vec3::new(x, y, z)
}

#[inline]
fn signed_pow_f64(v: f64, e: f64) -> f64 {
    let a = abs_f64(v);
    if a < 1.0e-12 {
        0.0
    } else {
        let p = pow_f64(a, e);
        if v < 0.0 { -p } else { p }
    }
}

/// Column-major 4x4 matrix multiply (`a * b`) matching WebGL2 `uniformMatrix4fv(..., false, m)`.
pub fn mat4_mul_col_major(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = a[r] * b[c * 4]
                + a[4 + r] * b[c * 4 + 1]
                + a[8 + r] * b[c * 4 + 2]
                + a[12 + r] * b[c * 4 + 3];
        }
    }
    out
}

/// Column-major WebGL2 perspective projection matrix computed in `det_f64` then narrowed to `f32`.
pub fn mat4_perspective_col_major(fov_y_rad: f64, aspect: f64, near: f64, far: f64) -> [f32; 16] {
    let f = 1.0 / tan_f64(fov_y_rad * 0.5);
    let nf = 1.0 / (near - far);
    let mut m = [0.0f32; 16];
    m[0] = (f / aspect.max(1.0e-4)) as f32;
    m[5] = f as f32;
    m[10] = ((far + near) * nf) as f32;
    m[11] = -1.0;
    m[14] = (2.0 * far * near * nf) as f32;
    m
}

/// Column-major WebGL2 look-at view matrix computed in `det_f64` then narrowed to `f32`.
pub fn mat4_look_at_col_major(eye: Vec3, target: Vec3, up: Vec3) -> [f32; 16] {
    let z = vec3_norm_det(eye - target);
    let x = vec3_norm_det(up.cross(z));
    let y = z.cross(x);
    [
        x.x as f32,
        y.x as f32,
        z.x as f32,
        0.0,
        x.y as f32,
        y.y as f32,
        z.y as f32,
        0.0,
        x.z as f32,
        y.z as f32,
        z.z as f32,
        0.0,
        -(x.dot(eye)) as f32,
        -(y.dot(eye)) as f32,
        -(z.dot(eye)) as f32,
        1.0,
    ]
}

/// Column-major 2D pixel-space orthographic projection (`(0,0)` top-left -> `(w,h)` bottom-right).
pub fn mat4_ortho_2d_col_major(w: f64, h: f64) -> [f32; 16] {
    let mut m = [0.0f32; 16];
    m[0] = (2.0 / w.max(1.0)) as f32;
    m[5] = (-2.0 / h.max(1.0)) as f32;
    m[10] = -1.0;
    m[12] = -1.0;
    m[13] = 1.0;
    m[15] = 1.0;
    m
}

/// Column-major centered world-space orthographic projection for `2D FLATTEN UI` mode.
pub fn mat4_ortho_world_col_major(half_w: f64, half_h: f64) -> [f32; 16] {
    let mut m = [0.0f32; 16];
    m[0] = (1.0 / half_w.max(1.0e-4)) as f32;
    m[5] = (1.0 / half_h.max(1.0e-4)) as f32;
    m[10] = -0.05;
    m[15] = 1.0;
    m
}

// ============================================================================
// Analytical 3D Solid Tessellators (VUX-EQ)
// ============================================================================

/// Precomputed Z->X->Y Euler rotation (exact bit-for-bit match to `rot_euler_xyz`, 1x trig per solid!).
#[derive(Clone, Copy)]
struct EulerRot {
    has_z: bool,
    sz: f64,
    cz: f64,
    has_x: bool,
    sx: f64,
    cx: f64,
    has_y: bool,
    sy: f64,
    cy: f64,
}

impl EulerRot {
    #[inline]
    fn new(rot: [f64; 3]) -> Self {
        let has_z = rot[2] != 0.0;
        let (sz, cz) = if has_z { sin_cos_f64(rot[2]) } else { (0.0, 1.0) };
        let has_x = rot[0] != 0.0;
        let (sx, cx) = if has_x { sin_cos_f64(rot[0]) } else { (0.0, 1.0) };
        let has_y = rot[1] != 0.0;
        let (sy, cy) = if has_y { sin_cos_f64(rot[1]) } else { (0.0, 1.0) };
        Self { has_z, sz, cz, has_x, sx, cx, has_y, sy, cy }
    }

    #[inline]
    fn apply(&self, p: Vec3) -> Vec3 {
        let mut x = p.x;
        let mut y = p.y;
        let mut z = p.z;
        if self.has_z {
            let nx = x * self.cz - y * self.sz;
            let ny = x * self.sz + y * self.cz;
            x = nx;
            y = ny;
        }
        if self.has_x {
            let ny = y * self.cx - z * self.sx;
            let nz = y * self.sx + z * self.cx;
            y = ny;
            z = nz;
        }
        if self.has_y {
            let nx = x * self.cy + z * self.sy;
            let nz = -x * self.sy + z * self.cy;
            x = nx;
            z = nz;
        }
        Vec3::new(x, y, z)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_sphere(
    col: &mut Scene3DTessellator,
    center: Vec3,
    radius: f64,
    seg_u: usize,
    seg_v: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let su = seg_u.max(6);
    let sv = seg_v.max(4);
    let mut u_sc = Vec::with_capacity(su + 1);
    for iu in 0..=su {
        u_sc.push(sin_cos_f64((iu as f64 / su as f64) * (2.0 * PI)));
    }
    let mut v_sc = Vec::with_capacity(sv + 1);
    for iv in 0..=sv {
        v_sc.push(sin_cos_f64((iv as f64 / sv as f64) * PI));
    }
    let stride = su + 1;
    let mut grid = Vec::with_capacity((sv + 1) * stride);
    for &(sp, cp) in &v_sc {
        for &(st, ct) in &u_sc {
            let n = Vec3::new(sp * ct, cp, sp * st);
            grid.push((center + n * radius, n));
        }
    }
    let merid_step = (su / 4).max(1);
    for iv in 0..sv {
        let row0 = iv * stride;
        let row1 = (iv + 1) * stride;
        let is_eq = if iv == sv / 2 { 1.0 } else { 0.4 };
        for iu in 0..su {
            let (ap, an) = grid[row0 + iu];
            let (bp, bn) = grid[row0 + iu + 1];
            let (cp, cn) = grid[row1 + iu + 1];
            let (dp, dn) = grid[row1 + iu];
            let is_mer = if iu % merid_step == 0 { 1.0 } else { 0.4 };
            if iv > 0 {
                col.add_tri(ap, cp, bp, an, cn, bn, color, 0.35, 0.4, is_eq, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            }
            if iv + 1 < sv {
                col.add_tri(ap, dp, cp, an, dn, cn, color, is_mer, 0.4, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_torus(
    col: &mut Scene3DTessellator,
    center: Vec3,
    major_r: f64,
    minor_r: f64,
    rot: [f64; 3],
    seg_u: usize,
    seg_v: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let su = seg_u.max(8);
    let sv = seg_v.max(6);
    let erot = EulerRot::new(rot);
    let mut u_sc = Vec::with_capacity(su + 1);
    for iu in 0..=su {
        u_sc.push(sin_cos_f64((iu as f64 / su as f64) * (2.0 * PI)));
    }
    let mut v_sc = Vec::with_capacity(sv + 1);
    for iv in 0..=sv {
        v_sc.push(sin_cos_f64((iv as f64 / sv as f64) * (2.0 * PI)));
    }
    let stride = sv + 1;
    let mut grid = Vec::with_capacity((su + 1) * stride);
    for &(su_v, cu_v) in &u_sc {
        for &(sv_v, cv_v) in &v_sc {
            let r = major_r + minor_r * cv_v;
            let lp = Vec3::new(r * cu_v, minor_r * sv_v, r * su_v);
            let ln = Vec3::new(cv_v * cu_v, sv_v, cv_v * su_v);
            grid.push((center + erot.apply(lp), vec3_norm_det(erot.apply(ln))));
        }
    }
    let maj_step = (sv / 4).max(1);
    let min_step = (su / 8).max(1);
    for iu in 0..su {
        let row0 = iu * stride;
        let row1 = (iu + 1) * stride;
        let min_e = if iu % min_step == 0 { 1.0 } else { 0.4 };
        for iv in 0..sv {
            let (ap, an) = grid[row0 + iv];
            let (bp, bn) = grid[row1 + iv];
            let (cp, cn) = grid[row1 + iv + 1];
            let (dp, dn) = grid[row0 + iv + 1];
            let maj = if iv % maj_step == 0 { 1.0 } else { 0.4 };
            col.add_tri(ap, bp, cp, an, bn, cn, color, maj, 0.4, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            col.add_tri(ap, cp, dp, an, cn, dn, color, 0.35, 0.4, min_e, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_superquadric(
    col: &mut Scene3DTessellator,
    center: Vec3,
    axes: Vec3,
    eps1: f64,
    eps2: f64,
    rot: [f64; 3],
    seg_u: usize,
    seg_v: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let su = seg_u.max(8);
    let sv = seg_v.max(6);
    let e1 = eps1.clamp(0.2, 2.0);
    let e2 = eps2.clamp(0.2, 2.0);
    let ax = axes.x.max(1.0e-4);
    let ay = axes.y.max(1.0e-4);
    let az = axes.z.max(1.0e-4);
    let inv_ax = 1.0 / ax;
    let inv_ay = 1.0 / ay;
    let inv_az = 1.0 / az;
    let erot = EulerRot::new(rot);

    let mut v_tab = Vec::with_capacity(sv + 1);
    for iv in 0..=sv {
        let eta = -PI * 0.5 + (iv as f64 / sv as f64) * PI;
        let (se, ce) = sin_cos_f64(eta);
        v_tab.push((
            signed_pow_f64(ce, e1),
            ay * signed_pow_f64(se, e1),
            signed_pow_f64(ce, 2.0 - e1),
            signed_pow_f64(se, 2.0 - e1) * inv_ay,
        ));
    }
    let mut u_tab = Vec::with_capacity(su + 1);
    for iu in 0..=su {
        let omg = -PI + (iu as f64 / su as f64) * (2.0 * PI);
        let (so, co) = sin_cos_f64(omg);
        u_tab.push((
            ax * signed_pow_f64(co, e2),
            az * signed_pow_f64(so, e2),
            signed_pow_f64(co, 2.0 - e2) * inv_ax,
            signed_pow_f64(so, 2.0 - e2) * inv_az,
        ));
    }
    let stride = su + 1;
    let mut grid = Vec::with_capacity((sv + 1) * stride);
    for &(cee, py, cen, ny) in &v_tab {
        for &(ax_co, az_so, n_co, n_so) in &u_tab {
            let lp = Vec3::new(ax_co * cee, py, az_so * cee);
            let ln = vec3_norm_det(Vec3::new(cen * n_co, ny, cen * n_so));
            grid.push((center + erot.apply(lp), vec3_norm_det(erot.apply(ln))));
        }
    }
    for iv in 0..sv {
        let row0 = iv * stride;
        let row1 = (iv + 1) * stride;
        let eq = if iv == sv / 2 { 1.0 } else { 0.4 };
        for iu in 0..su {
            let (ap, an) = grid[row0 + iu];
            let (bp, bn) = grid[row0 + iu + 1];
            let (cp, cn) = grid[row1 + iu + 1];
            let (dp, dn) = grid[row1 + iu];
            if iv > 0 {
                col.add_tri(ap, bp, cp, an, bn, cn, color, eq, 0.4, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            }
            if iv + 1 < sv {
                col.add_tri(ap, cp, dp, an, cn, dn, color, 0.35, 0.4, 0.4, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_extruded_rounded_rect(
    col: &mut Scene3DTessellator,
    center: Vec3,
    hx: f64,
    hy: f64,
    hz: f64,
    radius: f64,
    rot: [f64; 3],
    corner_segs: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let cs = corner_segs.max(2);
    let r = radius.min(hx * 0.95).min(hy * 0.95).max(0.0);
    let corners = [
        (hx - r, hy - r, 0.0, PI * 0.5),
        (-hx + r, hy - r, PI * 0.5, PI),
        (-hx + r, -hy + r, PI, PI * 1.5),
        (hx - r, -hy + r, PI * 1.5, PI * 2.0),
    ];
    let mut ring = Vec::with_capacity(4 * (cs + 1));
    for &(cx, cy, a0, a1) in &corners {
        for i in 0..=cs {
            let a = a0 + (a1 - a0) * (i as f64 / cs as f64);
            let (sa, ca) = sin_cos_f64(a);
            ring.push((cx + ca * r, cy + sa * r));
        }
    }
    let n_front = vec3_norm_det(rot_euler_xyz(Vec3::Z, rot));
    let n_back = vec3_norm_det(rot_euler_xyz(Vec3::new(0.0, 0.0, -1.0), rot));
    let c_front = center + rot_euler_xyz(Vec3::new(0.0, 0.0, hz), rot);
    let c_back = center + rot_euler_xyz(Vec3::new(0.0, 0.0, -hz), rot);
    let front_pts: Vec<Vec3> = ring
        .iter()
        .map(|&(x, y)| center + rot_euler_xyz(Vec3::new(x, y, hz), rot))
        .collect();
    let back_pts: Vec<Vec3> = ring
        .iter()
        .map(|&(x, y)| center + rot_euler_xyz(Vec3::new(x, y, -hz), rot))
        .collect();
    let side_col = [color[0] * 0.82, color[1] * 0.82, color[2] * 0.82, color[3]];
    let n = ring.len();
    for i in 0..n {
        let j = (i + 1) % n;
        col.add_tri(c_front, front_pts[i], front_pts[j], n_front, n_front, n_front, color, 0.35, 1.0, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        col.add_tri(c_back, back_pts[j], back_pts[i], n_back, n_back, n_back, color, 0.35, 1.0, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        let p0 = front_pts[i];
        let p1 = back_pts[i];
        let p2 = back_pts[j];
        let p3 = front_pts[j];
        let sn = vec3_norm_det((p1 - p0).cross(p2 - p0));
        col.add_tri(p0, p1, p2, sn, sn, sn, side_col, 0.4, 1.0, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        col.add_tri(p0, p2, p3, sn, sn, sn, side_col, 0.35, 0.4, 1.0, opaque, LAYER_SCENE_SOLID, true, mode, eye);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_capsule(
    col: &mut Scene3DTessellator,
    a_pt: Vec3,
    b_pt: Vec3,
    radius: f64,
    seg_u: usize,
    seg_cap: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let su = seg_u.max(6);
    let sc = seg_cap.max(3);
    let axis = b_pt - a_pt;
    let len = sqrt_f64(axis.dot(axis));
    let up = if len > 1.0e-8 { axis * (1.0 / len) } else { Vec3::Y };
    let tmp = if abs_f64(up.y) < 0.9 { Vec3::Y } else { Vec3::X };
    let right = vec3_norm_det(tmp.cross(up));
    let fwd = up.cross(right);

    let make_ring = |base: Vec3, rad: f64, z_off: f64| -> Vec<(Vec3, Vec3)> {
        let mut pts = Vec::with_capacity(su + 1);
        for i in 0..=su {
            let th = (i as f64 / su as f64) * (2.0 * PI);
            let (st, ct) = sin_cos_f64(th);
            let dir = right * ct + fwd * st;
            let off = dir * rad + up * z_off;
            pts.push((base + off, vec3_norm_det(off)));
        }
        pts
    };

    let mut rings = Vec::with_capacity(2 * sc + 2);
    for iv in 0..=sc {
        let phi = -PI * 0.5 + (iv as f64 / sc as f64) * (PI * 0.5);
        let (sp, cp) = sin_cos_f64(phi);
        rings.push(make_ring(a_pt, radius * cp, radius * sp));
    }
    for iv in 0..=sc {
        let phi = (iv as f64 / sc as f64) * (PI * 0.5);
        let (sp, cp) = sin_cos_f64(phi);
        rings.push(make_ring(b_pt, radius * cp, radius * sp));
    }
    for r in 0..(rings.len() - 1) {
        let seam = if r == sc { 1.0 } else { 0.4 };
        for i in 0..su {
            let (ap, an) = rings[r][i];
            let (bp, bn) = rings[r][i + 1];
            let (cp, cn) = rings[r + 1][i + 1];
            let (dp, dn) = rings[r + 1][i];
            col.add_tri(ap, bp, cp, an, bn, cn, color, seam, 0.4, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            col.add_tri(ap, cp, dp, an, cn, dn, color, 0.35, seam, 0.4, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        }
    }
}

/// Precision closed CAD cylinder with structural rim edges & flat machined end-caps.
#[allow(clippy::too_many_arguments)]
pub fn tessellate_cylinder(
    col: &mut Scene3DTessellator,
    a_pt: Vec3,
    b_pt: Vec3,
    radius: f64,
    seg_u: usize,
    color: [f32; 4],
    layer: f32,
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let su = seg_u.max(8);
    let axis = b_pt - a_pt;
    let len = sqrt_f64(axis.dot(axis));
    if len <= 1.0e-8 || radius <= 1.0e-6 {
        return;
    }
    let up = axis * (1.0 / len);
    let down = up * -1.0;
    let tmp = if abs_f64(up.y) < 0.9 { Vec3::Y } else { Vec3::X };
    let right = vec3_norm_det(tmp.cross(up));
    let fwd = up.cross(right);

    let mut ring_a = Vec::with_capacity(su + 1);
    let mut ring_b = Vec::with_capacity(su + 1);
    let mut normals = Vec::with_capacity(su + 1);
    for i in 0..=su {
        let th = (i as f64 / su as f64) * (2.0 * PI);
        let (st, ct) = sin_cos_f64(th);
        let dir = right * ct + fwd * st;
        normals.push(dir);
        ring_a.push(a_pt + dir * radius);
        ring_b.push(b_pt + dir * radius);
    }

    for i in 0..su {
        let a0 = ring_a[i];
        let a1 = ring_a[i + 1];
        let b0 = ring_b[i];
        let b1 = ring_b[i + 1];
        let n0 = normals[i];
        let n1 = normals[i + 1];
        col.add_tri(a0, a1, b1, n0, n1, n1, color, 1.0, 0.35, 0.35, opaque, layer, true, mode, eye);
        col.add_tri(a0, b1, b0, n0, n1, n0, color, 0.35, 1.0, 0.35, opaque, layer, true, mode, eye);
        // Machined bottom & top end-caps (outward CCW normals)
        col.add_tri(a_pt, a1, a0, down, down, down, color, 0.3, 1.0, 0.3, opaque, layer, true, mode, eye);
        col.add_tri(b_pt, b0, b1, up, up, up, color, 0.3, 1.0, 0.3, opaque, layer, true, mode, eye);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_bsp_plane(
    col: &mut Scene3DTessellator,
    center: Vec3,
    u_vec: Vec3,
    v_vec: Vec3,
    half_u: f64,
    half_v: f64,
    grid_n: usize,
    color: [f32; 4],
    mode: TessRenderMode,
    eye: Vec3,
) {
    let gn = grid_n.max(2);
    let n = vec3_norm_det(u_vec.cross(v_vec));
    for iu in 0..gn {
        for iv in 0..gn {
            let u0 = -half_u + (2.0 * half_u * iu as f64) / gn as f64;
            let u1 = -half_u + (2.0 * half_u * (iu + 1) as f64) / gn as f64;
            let v0 = -half_v + (2.0 * half_v * iv as f64) / gn as f64;
            let v1 = -half_v + (2.0 * half_v * (iv + 1) as f64) / gn as f64;
            let pt = |u: f64, v: f64| center + u_vec * u + v_vec * v;
            let p00 = pt(u0, v0);
            let p10 = pt(u1, v0);
            let p11 = pt(u1, v1);
            let p01 = pt(u0, v1);
            let b_bot = if iv == 0 { 1.0 } else { 0.78 };
            let b_top = if iv + 1 == gn { 1.0 } else { 0.78 };
            let b_lft = if iu == 0 { 1.0 } else { 0.78 };
            let b_rgt = if iu + 1 == gn { 1.0 } else { 0.78 };
            // Transparent (opaque = false, back_face_cull = false): never obscures behind it!
            col.add_tri(p00, p10, p11, n, n, n, color, b_bot, b_rgt, 0.30, false, LAYER_BSP_ACCENT, false, mode, eye);
            col.add_tri(p00, p11, p01, n, n, n, color, 0.30, b_top, b_lft, false, LAYER_BSP_ACCENT, false, mode, eye);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tessellate_bezier_ribbon(
    col: &mut Scene3DTessellator,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    steps: usize,
    half_w: f64,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let st = steps.max(4);
    let mut pts = Vec::with_capacity(st + 1);
    for i in 0..=st {
        let t = i as f64 / st as f64;
        let mt = 1.0 - t;
        let c0 = mt * mt * mt;
        let c1 = 3.0 * mt * mt * t;
        let c2 = 3.0 * mt * t * t;
        let c3 = t * t * t;
        pts.push(p0 * c0 + p1 * c1 + p2 * c2 + p3 * c3);
    }
    for i in 0..st {
        let a = pts[i];
        let b = pts[i + 1];
        let tang = vec3_norm_det(b - a);
        let side = vec3_norm_det(tang.cross(Vec3::new(0.0, 1.0, 0.2)));
        let norm = vec3_norm_det(side.cross(tang));
        let al = a - side * half_w;
        let ar = a + side * half_w;
        let bl = b - side * half_w;
        let br = b + side * half_w;
        col.add_tri(al, ar, br, norm, norm, norm, color, 0.4, 1.0, 0.35, opaque, LAYER_BSP_ACCENT, false, mode, eye);
        col.add_tri(al, br, bl, norm, norm, norm, color, 0.35, 0.4, 1.0, opaque, LAYER_BSP_ACCENT, false, mode, eye);
    }
}

// ============================================================================
// Deterministic Hole-Bridging Ear-Clipping & Real vux-font Mode 2 3D Extrusion
// ============================================================================

#[inline]
fn signed_area_2d(poly: &[Vec2]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += a.x * b.y - b.x * a.y;
    }
    0.5 * sum
}

#[inline]
fn cross_2d(o: Vec2, a: Vec2, b: Vec2) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

#[inline]
fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c1 = cross_2d(a, b, p);
    let c2 = cross_2d(b, c, p);
    let c3 = cross_2d(c, a, p);
    c1 >= -1.0e-11 && c2 >= -1.0e-11 && c3 >= -1.0e-11
}

#[inline]
fn all_finite_2d(pts: &[Vec2]) -> bool {
    pts.iter().all(|p| p.x.is_finite() && p.y.is_finite())
}

/// Filters non-finite vertices, collapses consecutive duplicates, and strips collinear
/// or zero-area hairpin vertices while preserving simple closed winding.
fn sanitize_polygon_ring(ring: &[Vec2]) -> Vec<Vec2> {
    let mut pts: Vec<Vec2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        if pts
            .last()
            .is_none_or(|&prev| (p - prev).length_sq() > 1.0e-18)
        {
            pts.push(p);
        }
    }
    while pts.len() > 1 && (pts[0] - pts[pts.len() - 1]).length_sq() <= 1.0e-18 {
        pts.pop();
    }
    if pts.len() < 3 {
        return Vec::new();
    }

    let mut changed = true;
    let mut passes = 0usize;
    while changed && pts.len() >= 3 && passes < 64 {
        changed = false;
        passes += 1;
        let mut next_pts: Vec<Vec2> = Vec::with_capacity(pts.len());
        let n = pts.len();
        for i in 0..n {
            let prev = pts[(i + n - 1) % n];
            let curr = pts[i];
            let next = pts[(i + 1) % n];
            let scale = ((curr - prev).length_sq() + (next - curr).length_sq()).max(1.0e-18);
            if abs_f64(cross_2d(prev, curr, next)) <= 1.0e-12 * scale {
                changed = true;
                continue;
            }
            if next_pts
                .last()
                .is_none_or(|&p| (curr - p).length_sq() > 1.0e-18)
            {
                next_pts.push(curr);
            }
        }
        while next_pts.len() > 1
            && (next_pts[0] - next_pts[next_pts.len() - 1]).length_sq() <= 1.0e-18
        {
            next_pts.pop();
        }
        pts = next_pts;
    }
    if pts.len() >= 3 { pts } else { Vec::new() }
}

/// Computes the strict interior intersection point of segments `a->b` and `c->d`, if any.
fn segment_proper_intersection_2d(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let ab = b - a;
    let cd = d - c;
    let denom = ab.x * cd.y - ab.y * cd.x;
    let scale = (ab.length_sq() * cd.length_sq()).max(1.0e-24);
    if denom * denom <= 1.0e-20 * scale {
        return None;
    }
    let ac = c - a;
    let t = (ac.x * cd.y - ac.y * cd.x) / denom;
    let u = (ac.x * ab.y - ac.y * ab.x) / denom;
    if t > 1.0e-9 && t < 1.0 - 1.0e-9 && u > 1.0e-9 && u < 1.0 - 1.0e-9 {
        let ix = Vec2::new(a.x + t * ab.x, a.y + t * ab.y);
        if ix.x.is_finite() && ix.y.is_finite() {
            return Some(ix);
        }
    }
    None
}

fn find_first_self_intersection_2d(ring: &[Vec2]) -> Option<(usize, usize, Vec2)> {
    let n = ring.len();
    if n < 4 {
        return None;
    }
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let c = ring[j];
            let d = ring[(j + 1) % n];
            if let Some(ix) = segment_proper_intersection_2d(a, b, c, d) {
                return Some((i, j, ix));
            }
        }
    }
    None
}

/// Splits any self-intersecting ring (bowtie / figure-8) into simple closed sub-rings.
fn split_self_intersecting_ring(ring: &[Vec2]) -> Vec<Vec<Vec2>> {
    const MAX_SPLITS: usize = 64;
    let initial = sanitize_polygon_ring(ring);
    if initial.len() < 3 {
        return Vec::new();
    }
    let mut pending: Vec<Vec<Vec2>> = vec![initial];
    let mut simple: Vec<Vec<Vec2>> = Vec::new();
    let mut splits = 0usize;

    while let Some(cur) = pending.pop() {
        let cur = sanitize_polygon_ring(&cur);
        if cur.len() < 3 {
            continue;
        }
        if splits < MAX_SPLITS
            && let Some((i, j, ix)) = find_first_self_intersection_2d(&cur)
        {
            splits += 1;
            let mut lobe_a = Vec::with_capacity(j - i + 1);
            lobe_a.push(ix);
            lobe_a.extend_from_slice(&cur[(i + 1)..=j]);

            let mut lobe_b = Vec::with_capacity(cur.len() - (j - i) + 1);
            lobe_b.push(ix);
            if j + 1 < cur.len() {
                lobe_b.extend_from_slice(&cur[(j + 1)..]);
            }
            lobe_b.extend_from_slice(&cur[..=i]);

            pending.push(lobe_b);
            pending.push(lobe_a);
        } else if abs_f64(signed_area_2d(&cur)) > 1.0e-12 {
            simple.push(cur);
        }
    }
    simple
}

/// Returns `true` iff segment `curr -> target` enters the local CCW polygon interior around `curr`.
#[inline]
fn locally_inside_2d(prev: Vec2, curr: Vec2, next: Vec2, target: Vec2) -> bool {
    if cross_2d(prev, curr, next) >= 0.0 {
        cross_2d(prev, curr, target) >= -1.0e-12 && cross_2d(curr, next, target) >= -1.0e-12
    } else {
        cross_2d(prev, curr, target) >= -1.0e-12 || cross_2d(curr, next, target) >= -1.0e-12
    }
}

/// Bridges a CW hole ring into a CCW outer polygon ring using Eberly's mutually-visible
/// rightmost-hole-vertex ray cast, producing a single simple CCW polygon.
fn bridge_hole_into_outer(outer: &[Vec2], hole: &[Vec2]) -> Vec<Vec2> {
    if outer.len() < 3 || hole.len() < 3 || !all_finite_2d(outer) || !all_finite_2d(hole) {
        return outer.to_vec();
    }
    // 1. Find rightmost vertex M of hole (tie-break by highest y).
    let mut hm = 0usize;
    for i in 1..hole.len() {
        if hole[i].x > hole[hm].x || (hole[i].x == hole[hm].x && hole[i].y > hole[hm].y) {
            hm = i;
        }
    }
    let m = hole[hm];

    // 2. Cast +X horizontal ray from M against strictly upward CCW outer edges (interior lies left).
    let n = outer.len();
    let mut best_x = f64::INFINITY;
    let mut best_edge = 0usize;
    let mut best_is_vert: Option<usize> = None;

    for i in 0..n {
        let a = outer[i];
        let b = outer[(i + 1) % n];
        if b.y <= a.y + 1.0e-12 {
            continue;
        }
        if m.y < a.y - 1.0e-12 || m.y > b.y + 1.0e-12 {
            continue;
        }
        let t = (m.y - a.y) / (b.y - a.y);
        if (-1.0e-12..=1.0 + 1.0e-12).contains(&t) {
            let ix = a.x + t * (b.x - a.x);
            if ix >= m.x - 1.0e-12 && ix < best_x - 1.0e-12 {
                best_x = ix;
                best_edge = i;
                if abs_f64(t) < 1.0e-9 {
                    best_is_vert = Some(i);
                } else if abs_f64(t - 1.0) < 1.0e-9 {
                    best_is_vert = Some((i + 1) % n);
                } else {
                    best_is_vert = None;
                }
            }
        }
    }

    // 3. Pick visible outer vertex P (either hit vertex, rightmost endpoint of hit edge, or reflex vertex in MIP).
    let mut p_idx = if let Some(vi) = best_is_vert {
        let mut chosen = vi;
        for (j, &vk) in outer.iter().enumerate() {
            if abs_f64(vk.y - m.y) <= 1.0e-12
                && vk.x >= m.x - 1.0e-12
                && vk.x < outer[chosen].x - 1.0e-12
                && locally_inside_2d(outer[(j + n - 1) % n], vk, outer[(j + 1) % n], m)
            {
                chosen = j;
            }
        }
        chosen
    } else if best_x.is_finite() {
        let i0 = best_edge;
        let i1 = (best_edge + 1) % n;
        let p_cand = if outer[i0].x >= outer[i1].x { i0 } else { i1 };
        let i_pt = Vec2::new(best_x, m.y);
        let p_pt = outer[p_cand];
        let mut chosen = p_cand;
        let mut best_cos = -2.0;
        let mut best_d2 = f64::INFINITY;
        // Check strictly reflex outer vertices inside triangle (M, I, P) that face M locally inside outer.
        let tri_ccw = cross_2d(m, i_pt, p_pt) >= 0.0;
        for (j, &r) in outer.iter().enumerate() {
            if j == p_cand || (r - p_pt).length_sq() <= 1.0e-18 {
                continue;
            }
            let prev_v = outer[(j + n - 1) % n];
            let next_v = outer[(j + 1) % n];
            if cross_2d(prev_v, r, next_v) > 1.0e-12 {
                continue;
            }
            if !locally_inside_2d(prev_v, r, next_v, m) {
                continue;
            }
            let inside = if tri_ccw {
                point_in_tri_2d(r, m, i_pt, p_pt)
            } else {
                point_in_tri_2d(r, m, p_pt, i_pt)
            };
            if inside {
                let d = r - m;
                let d2 = d.x * d.x + d.y * d.y;
                if d2 > 1.0e-16 {
                    let cos_a = d.x / sqrt_f64(d2);
                    if cos_a > best_cos + 1.0e-9
                        || (abs_f64(cos_a - best_cos) <= 1.0e-9 && d2 < best_d2)
                    {
                        best_cos = cos_a;
                        best_d2 = d2;
                        chosen = j;
                    }
                }
            }
        }
        chosen
    } else {
        // Fallback: nearest visible outer vertex to M.
        let mut nearest = 0usize;
        let mut min_d2 = f64::INFINITY;
        for (i, &v) in outer.iter().enumerate() {
            if !locally_inside_2d(outer[(i + n - 1) % n], v, outer[(i + 1) % n], m) {
                continue;
            }
            let d = v - m;
            let d2 = d.x * d.x + d.y * d.y;
            if d2 < min_d2 {
                min_d2 = d2;
                nearest = i;
            }
        }
        nearest
    };
    if p_idx >= n {
        p_idx = 0;
    }

    // Disambiguate repeated bridge vertices so multi-hole bridges splice into the valid local sector.
    let target_p = outer[p_idx];
    for (k, &v) in outer.iter().enumerate() {
        if (v - target_p).length_sq() <= 1.0e-18
            && locally_inside_2d(outer[(k + n - 1) % n], v, outer[(k + 1) % n], m)
        {
            p_idx = k;
            break;
        }
    }

    // 4. Splice outer[0..=p_idx] + hole[hm..hm+len] + hole[hm] + outer[p_idx..n]
    let mut merged = Vec::with_capacity(n + hole.len() + 2);
    for &v in &outer[..=p_idx] {
        merged.push(v);
    }
    for k in 0..hole.len() {
        merged.push(hole[(hm + k) % hole.len()]);
    }
    merged.push(hole[hm]);
    for &v in &outer[p_idx..] {
        merged.push(v);
    }
    merged
}

/// Ear-clips a single simple (or cleanly hole-bridged) CCW polygon ring.
fn ear_clip_simple_ccw(poly: &[Vec2], tris: &mut Vec<[Vec2; 3]>) {
    if poly.len() < 3 || !all_finite_2d(poly) {
        return;
    }
    let mut indices: Vec<usize> = (0..poly.len()).collect();

    let mut guard = indices.len().saturating_mul(indices.len()).saturating_add(16);
    while indices.len() > 3 && guard > 0 {
        guard -= 1;
        let m = indices.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = indices[(i + m - 1) % m];
            let curr = indices[i];
            let next = indices[(i + 1) % m];
            let a = poly[prev];
            let b = poly[curr];
            let c = poly[next];
            let area2 = cross_2d(a, b, c);
            if !area2.is_finite() || area2 <= 1.0e-11 {
                continue;
            }
            let mut any_inside = false;
            for &other in &indices {
                if other == prev || other == curr || other == next {
                    continue;
                }
                let p = poly[other];
                // Skip exact coincident bridge vertices.
                if (p - a).length_sq() < 1.0e-18
                    || (p - b).length_sq() < 1.0e-18
                    || (p - c).length_sq() < 1.0e-18
                {
                    continue;
                }
                if point_in_tri_2d(p, a, b, c) {
                    any_inside = true;
                    break;
                }
            }
            if !any_inside {
                tris.push([a, b, c]);
                indices.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Degenerate collinear vertex removal fallback.
            let mut removed_collinear = false;
            for i in 0..m {
                let prev = indices[(i + m - 1) % m];
                let curr = indices[i];
                let next = indices[(i + 1) % m];
                if abs_f64(cross_2d(poly[prev], poly[curr], poly[next])) <= 1.0e-10 {
                    indices.remove(i);
                    removed_collinear = true;
                    break;
                }
            }
            if !removed_collinear {
                // Emergency convex ear pick with largest strictly positive area.
                let mut best_i = 0usize;
                let mut best_a = f64::NEG_INFINITY;
                for i in 0..m {
                    let prev = indices[(i + m - 1) % m];
                    let curr = indices[i];
                    let next = indices[(i + 1) % m];
                    let a2 = cross_2d(poly[prev], poly[curr], poly[next]);
                    if a2.is_finite() && a2 > best_a {
                        best_a = a2;
                        best_i = i;
                    }
                }
                let prev = indices[(best_i + m - 1) % m];
                let curr = indices[best_i];
                let next = indices[(best_i + 1) % m];
                if best_a.is_finite() && best_a > 1.0e-12 {
                    tris.push([poly[prev], poly[curr], poly[next]]);
                }
                indices.remove(best_i);
            }
        }
    }
    if indices.len() == 3 {
        let a = poly[indices[0]];
        let b = poly[indices[1]];
        let c = poly[indices[2]];
        let area2 = cross_2d(a, b, c);
        if area2.is_finite() && area2 > 1.0e-12 {
            tris.push([a, b, c]);
        }
    }
}

/// Deterministic ear-clipping triangulation of a 2D polygon returning `[(Vec2; 3)]`.
///
/// Sanitizes non-finite/coincident/collinear vertices and deterministically splits
/// self-intersecting rings (bowties / figure-8s) into positive-area CCW lobes.
pub fn ear_clip_polygon_2d(poly: &[Vec2]) -> Vec<[Vec2; 3]> {
    let lobes = split_self_intersecting_ring(poly);
    let mut tris = Vec::with_capacity(poly.len().saturating_sub(2));
    for mut lobe in lobes {
        if signed_area_2d(&lobe) < 0.0 {
            lobe.reverse();
        }
        ear_clip_simple_ccw(&lobe, &mut tris);
    }
    tris
}

/// Triangulates a set of closed 2D rings (CCW outer contours + CW hole contours) via
/// sanitization, deterministic self-intersection splitting, rightmost-first hole bridging,
/// and ear-clipping.
pub fn triangulate_closed_contours_2d(rings: &[Vec<Vec2>]) -> Vec<[Vec2; 3]> {
    let mut outers: Vec<Vec<Vec2>> = Vec::new();
    let mut holes: Vec<Vec<Vec2>> = Vec::new();
    for raw in rings {
        let san = sanitize_polygon_ring(raw);
        if san.len() < 3 {
            continue;
        }
        if find_first_self_intersection_2d(&san).is_some() {
            for mut lobe in split_self_intersecting_ring(&san) {
                if signed_area_2d(&lobe) < 0.0 {
                    lobe.reverse();
                }
                outers.push(lobe);
            }
        } else {
            let area = signed_area_2d(&san);
            if area > 1.0e-10 {
                outers.push(san);
            } else if area < -1.0e-10 {
                holes.push(san);
            }
        }
    }
    // Sort holes strictly descending by (max_x DESC, max_y DESC) so nested bridges never cross!
    holes.sort_by(|a, b| {
        let key_a = a.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(mx, my), p| {
            if p.x > mx || (p.x == mx && p.y > my) {
                (p.x, p.y)
            } else {
                (mx, my)
            }
        });
        let key_b = b.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |(mx, my), p| {
            if p.x > mx || (p.x == mx && p.y > my) {
                (p.x, p.y)
            } else {
                (mx, my)
            }
        });
        key_b.0.total_cmp(&key_a.0).then_with(|| key_b.1.total_cmp(&key_a.1))
    });

    // Attach each hole to its containing outer ring (point-in-polygon winding check).
    let mut attached: Vec<Vec<Vec<Vec2>>> = vec![Vec::new(); outers.len()];
    for hole in holes {
        let probe = hole[0];
        let mut owner: Option<usize> = None;
        let mut best_area = f64::INFINITY;
        for (oi, outer) in outers.iter().enumerate() {
            if point_in_polygon_evenodd(probe, outer) {
                let a = abs_f64(signed_area_2d(outer));
                if a < best_area {
                    best_area = a;
                    owner = Some(oi);
                }
            }
        }
        if let Some(oi) = owner {
            attached[oi].push(hole);
        }
    }

    let mut all_tris = Vec::new();
    for (oi, outer) in outers.into_iter().enumerate() {
        let mut combined = outer;
        for hole in &attached[oi] {
            combined = bridge_hole_into_outer(&combined, hole);
        }
        ear_clip_simple_ccw(&combined, &mut all_tris);
    }
    all_tris
}

fn point_in_polygon_evenodd(p: Vec2, poly: &[Vec2]) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > p.y) != (b.y > p.y) {
            let x_int = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x_int {
                inside = !inside;
            }
        }
    }
    inside
}

/// Flattens a single `vux-font` Mode 2 closed quadratic Bézier contour into a closed 2D ring.
fn flatten_mode2_contour(curves: &[vux_font::QuadCurve2D], curve_steps: usize) -> Vec<Vec2> {
    let st = curve_steps.max(1);
    let mut ring = Vec::with_capacity(curves.len() * st);
    for c in curves {
        // Straight line shortcut when p1 is midpoint of p0..p2.
        let mid = Vec2::new(0.5 * (c.p0.x + c.p2.x), 0.5 * (c.p0.y + c.p2.y));
        let dev_sq = (c.p1 - mid).length_sq();
        let segs = if dev_sq < 1.0e-8 { 1 } else { st };
        for s in 0..segs {
            let t = s as f64 / segs as f64;
            let mt = 1.0 - t;
            let pt = Vec2::new(
                mt * mt * c.p0.x + 2.0 * mt * t * c.p1.x + t * t * c.p2.x,
                mt * mt * c.p0.y + 2.0 * mt * t * c.p1.y + t * t * c.p2.y,
            );
            if ring
                .last()
                .map(|last: &Vec2| (*last - pt).length_sq() > 1.0e-12)
                .unwrap_or(true)
            {
                ring.push(pt);
            }
        }
    }
    if ring.len() > 1 && (ring[0] - ring[ring.len() - 1]).length_sq() < 1.0e-12 {
        ring.pop();
    }
    ring
}

/// Extrudes a REAL `vux-font` Mode 2 Multi-Master closed Bézier glyph (complete with ear-clipped
/// front/back faces and exact inner hole walls!) directly into 3D triangles!
#[allow(clippy::too_many_arguments)]
pub fn tessellate_vux_font_mode2_glyph_3d(
    col: &mut Scene3DTessellator,
    ch: char,
    weight: u16,
    origin: Vec3,
    scale: f64,
    half_depth: f64,
    rot: [f64; 3],
    curve_steps: usize,
    color: [f32; 4],
    opaque: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let (glyph_idx, meta, _) = lookup_glyph_mode1(ch as u32);
    let contours = build_mode2_contours(glyph_idx, weight);
    if contours.is_empty() {
        return;
    }
    let cx_em = meta.advance_em() * 0.5;
    let cy_em = 0.36;
    let mut rings: Vec<Vec<Vec2>> = Vec::with_capacity(contours.len());
    for c in &contours {
        let mut ring = flatten_mode2_contour(&c.curves, curve_steps);
        for pt in &mut ring {
            pt.x = (pt.x - cx_em) * scale;
            pt.y = (pt.y - cy_em) * scale;
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }

    let tris_2d = triangulate_closed_contours_2d(&rings);
    let xf = |x: f64, y: f64, z: f64| origin + rot_euler_xyz(Vec3::new(x, y, z), rot);
    let nf = vec3_norm_det(rot_euler_xyz(Vec3::Z, rot));
    let nb = vec3_norm_det(rot_euler_xyz(Vec3::new(0.0, 0.0, -1.0), rot));
    let side_col = [color[0] * 0.78, color[1] * 0.78, color[2] * 0.78, color[3]];

    // Helper: check if edge (a, b) is a true contour boundary edge.
    let is_boundary_edge = |a: Vec2, b: Vec2| -> bool {
        for r in &rings {
            let n = r.len();
            for i in 0..n {
                let u = r[i];
                let v = r[(i + 1) % n];
                if ((a - u).length_sq() < 1.0e-10 && (b - v).length_sq() < 1.0e-10)
                    || ((a - v).length_sq() < 1.0e-10 && (b - u).length_sq() < 1.0e-10)
                {
                    return true;
                }
            }
        }
        false
    };

    for [a, b, c] in tris_2d {
        let e0 = if is_boundary_edge(a, b) { 1.0 } else { 0.38 };
        let e1 = if is_boundary_edge(b, c) { 1.0 } else { 0.38 };
        let e2 = if is_boundary_edge(c, a) { 1.0 } else { 0.38 };
        let af = xf(a.x, a.y, half_depth);
        let bf = xf(b.x, b.y, half_depth);
        let cf = xf(c.x, c.y, half_depth);
        let ab = xf(a.x, a.y, -half_depth);
        let bb = xf(b.x, b.y, -half_depth);
        let cb = xf(c.x, c.y, -half_depth);
        col.add_tri(af, bf, cf, nf, nf, nf, color, e0, e1, e2, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        col.add_tri(cb, bb, ab, nb, nb, nb, color, e1, e0, e2, opaque, LAYER_SCENE_SOLID, true, mode, eye);
    }

    // Extruded perimeter + inner hole walls
    for r in &rings {
        let n = r.len();
        for i in 0..n {
            let a = r[i];
            let b = r[(i + 1) % n];
            let p0 = xf(a.x, a.y, half_depth);
            let p1 = xf(a.x, a.y, -half_depth);
            let p2 = xf(b.x, b.y, -half_depth);
            let p3 = xf(b.x, b.y, half_depth);
            let sn = vec3_norm_det((p1 - p0).cross(p2 - p0));
            col.add_tri(p0, p1, p2, sn, sn, sn, side_col, 0.4, 1.0, 0.35, opaque, LAYER_SCENE_SOLID, true, mode, eye);
            col.add_tri(p0, p2, p3, sn, sn, sn, side_col, 0.35, 0.4, 1.0, opaque, LAYER_SCENE_SOLID, true, mode, eye);
        }
    }
}

// ============================================================================
// Analytical 2D UI & REAL vux-font Typography Tessellators
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub fn emit_rounded_rect_2d(
    out: &mut TriBuffer,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: [f32; 4],
    opaque: bool,
    layer: f32,
    corner_segs: usize,
) {
    let cs = corner_segs.max(2);
    let r = radius.min(w * 0.48).min(h * 0.48).max(0.0);
    let corners = [
        (x + w - r, y + r, -PI * 0.5, 0.0),
        (x + w - r, y + h - r, 0.0, PI * 0.5),
        (x + r, y + h - r, PI * 0.5, PI),
        (x + r, y + r, PI, PI * 1.5),
    ];
    let mut pts = Vec::with_capacity(4 * (cs + 1));
    for &(cx, cy, a0, a1) in &corners {
        for i in 0..=cs {
            let a = a0 + (a1 - a0) * (i as f64 / cs as f64);
            let (sa, ca) = sin_cos_f64(a);
            pts.push([(cx + ca * r) as f32, (cy + sa * r) as f32, 0.0]);
        }
    }
    let ctr = [(x + w * 0.5) as f32, (y + h * 0.5) as f32, 0.0];
    let n = [0.0f32, 0.0, 1.0];
    let len = pts.len();
    for i in 0..len {
        out.push_tri(ctr, pts[i], pts[(i + 1) % len], n, n, n, color, 0.35, 1.0, 0.35, opaque, layer);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn emit_circle_2d(
    out: &mut TriBuffer,
    cx: f64,
    cy: f64,
    r: f64,
    segs: usize,
    color: [f32; 4],
    opaque: bool,
    layer: f32,
) {
    let s = segs.max(6);
    let ctr = [cx as f32, cy as f32, 0.0];
    let n = [0.0f32, 0.0, 1.0];
    for i in 0..s {
        let a0 = (i as f64 / s as f64) * (2.0 * PI);
        let a1 = ((i + 1) as f64 / s as f64) * (2.0 * PI);
        let (s0, c0) = sin_cos_f64(a0);
        let (s1, c1) = sin_cos_f64(a1);
        let p0 = [(cx + c0 * r) as f32, (cy + s0 * r) as f32, 0.0];
        let p1 = [(cx + c1 * r) as f32, (cy + s1 * r) as f32, 0.0];
        out.push_tri(ctr, p0, p1, n, n, n, color, 0.35, 1.0, 0.35, opaque, layer);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn emit_line_2d(
    out: &mut TriBuffer,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    thick: f64,
    color: [f32; 4],
    layer: f32,
) {
    let dx = bx - ax;
    let dy = by - ay;
    let l = sqrt_f64(dx * dx + dy * dy);
    if l < 1.0e-4 {
        return;
    }
    let nx = (-dy / l) * thick * 0.5;
    let ny = (dx / l) * thick * 0.5;
    let n = [0.0f32, 0.0, 1.0];
    let p0 = [(ax + nx) as f32, (ay + ny) as f32, 0.0];
    let p1 = [(ax - nx) as f32, (ay - ny) as f32, 0.0];
    let p2 = [(bx - nx) as f32, (by - ny) as f32, 0.0];
    let p3 = [(bx + nx) as f32, (by + ny) as f32, 0.0];
    out.push_tri(p0, p1, p2, n, n, n, color, 1.0, 1.0, 0.35, true, layer);
    out.push_tri(p0, p2, p3, n, n, n, color, 0.35, 1.0, 1.0, true, layer);
}

/// Recursively flattens a circular arc defined by endpoint chord + bulge via exact midpoint bisection.
fn flatten_arc_f64<F: FnMut(Vec2, Vec2)>(p0: Vec2, p1: Vec2, bulge: f64, depth: u8, emit: &mut F) {
    if depth == 0 || abs_f64(bulge) < 0.06 {
        emit(p0, p1);
        return;
    }
    let mid = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
    let dx = p1.x - p0.x;
    let dy = p1.y - p0.y;
    // Perpendicular offset for bulge `tan(theta / 4)`
    let sag = Vec2::new(mid.x + 0.5 * bulge * dy, mid.y - 0.5 * bulge * dx);
    let b_half = bulge / (1.0 + sqrt_f64(1.0 + bulge * bulge));
    flatten_arc_f64(p0, sag, b_half, depth - 1, emit);
    flatten_arc_f64(sag, p1, b_half, depth - 1, emit);
}

#[inline]
fn emit_stroke_ribbon_2d(
    out: &mut TriBuffer,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    hw: f64,
    color: [f32; 4],
) {
    let dx = bx - ax;
    let dy = by - ay;
    let l = sqrt_f64(dx * dx + dy * dy);
    if l < 1.0e-4 {
        return;
    }
    let tx = dx / l;
    let ty = dy / l;
    let nx = -ty * hw;
    let ny = tx * hw;
    let ex = tx * (hw * 0.72);
    let ey = ty * (hw * 0.72);
    let n = [0.0f32, 0.0, 1.0];
    let p0 = [(ax - ex + nx) as f32, (ay - ey + ny) as f32, 0.0];
    let p1 = [(ax - ex - nx) as f32, (ay - ey - ny) as f32, 0.0];
    let p2 = [(bx + ex - nx) as f32, (by + ey - ny) as f32, 0.0];
    let p3 = [(bx + ex + nx) as f32, (by + ey + ny) as f32, 0.0];
    out.push_tri(p0, p1, p2, n, n, n, color, 1.0, 1.0, 0.35, true, LAYER_GLYPH);
    out.push_tri(p0, p2, p3, n, n, n, color, 0.35, 1.0, 1.0, true, LAYER_GLYPH);
}

const CAP_HEIGHT_EM: f64 = 46.0 / 64.0; // Exact vux-font cap height (0.71875 em)

/// Fast, zero-transcendental optical kerning advance using real `vux-font` `K=8` integer bands
/// (`kern_pair_em_q16` — 100% deterministic, zero `exp_f64`/`ln_f64`, crisp punctuation spacing).
#[inline]
fn ui_glyph_step_em(prev_idx: Option<(u16, char)>, ch: char, idx: u16) -> f64 {
    match prev_idx {
        Some((l_idx, l_ch))
            if l_ch != '.' && ch != '.' && l_ch != ':' && ch != ':' && l_ch != ' ' && ch != ' ' =>
        {
            q16_to_f64(kern_pair_em_q16(l_idx, idx, 500, Q16_ZERO)).clamp(-0.14, 0.04)
        }
        _ => 0.0,
    }
}

/// Measures pixel width of a text string shaped with REAL `vux-font` 486-glyph ROM & Q16 bandwise kerning.
pub fn measure_vux_font_text_2d(text: &str, cap_px: f64) -> f64 {
    let em_px = cap_px / CAP_HEIGHT_EM;
    let tracking = 0.055;
    let mut pen_em = 0.0;
    let mut prev: Option<(u16, char)> = None;
    for ch in text.chars() {
        let (idx, meta, _) = lookup_glyph_mode1(ch as u32);
        pen_em += ui_glyph_step_em(prev, ch, idx);
        pen_em += meta.advance_em().max(0.28) + tracking;
        prev = Some((idx, ch));
    }
    (pen_em - if prev.is_some() { tracking } else { 0.0 }).max(0.0) * em_px
}

/// Emits triangulated vector stroke ribbons using REAL `vux-font` 486-glyph Mode 1 ROM
/// and zero-transcendental `K=8` bandwise Q16 optical kerning — ZERO OS/browser fonts!
pub fn emit_vux_font_text_2d(
    out: &mut TriBuffer,
    text: &str,
    x: f64,
    top_y: f64,
    cap_px: f64,
    stroke_px: f64,
    color: [f32; 4],
) -> f64 {
    let em_px = cap_px / CAP_HEIGHT_EM;
    let tracking = 0.055;
    let hw = stroke_px * 0.5;
    let baseline_y = top_y + cap_px;
    let mut pen_em = 0.0;
    let mut prev: Option<(u16, char)> = None;

    for ch in text.chars() {
        let (glyph_idx, meta, _) = lookup_glyph_mode1(ch as u32);
        pen_em += ui_glyph_step_em(prev, ch, glyph_idx);
        let gx = x + pen_em * em_px;
        let gy = baseline_y;
        let sc = em_px;

        for_each_stroke_f64(glyph_idx, |seg| match seg {
            StrokeSegmentF64::Line { p0, p1 } => {
                emit_stroke_ribbon_2d(
                    out,
                    gx + p0.x * sc,
                    gy - p0.y * sc,
                    gx + p1.x * sc,
                    gy - p1.y * sc,
                    hw,
                    color,
                );
            }
            StrokeSegmentF64::Quad { p0, p1, p2 } => {
                let steps = 3usize;
                let mut prev_pt = p0;
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let cur = Vec2::new(
                        mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                        mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
                    );
                    emit_stroke_ribbon_2d(
                        out,
                        gx + prev_pt.x * sc,
                        gy - prev_pt.y * sc,
                        gx + cur.x * sc,
                        gy - cur.y * sc,
                        hw,
                        color,
                    );
                    prev_pt = cur;
                }
            }
            StrokeSegmentF64::Arc { p0, p1, bulge } => {
                flatten_arc_f64(p0, p1, bulge, 2, &mut |a, b| {
                    emit_stroke_ribbon_2d(
                        out,
                        gx + a.x * sc,
                        gy - a.y * sc,
                        gx + b.x * sc,
                        gy - b.y * sc,
                        hw,
                        color,
                    );
                });
            }
        });

        pen_em += meta.advance_em().max(0.28) + tracking;
        prev = Some((glyph_idx, ch));
    }
    (pen_em - if prev.is_some() { tracking } else { 0.0 }).max(0.0) * em_px
}

/// Emits a rounded 2D rectangle plus an optional crisp analytical hairline border contour (`1.1 px`).
#[allow(clippy::too_many_arguments)]
pub fn emit_rounded_rect_bordered_2d(
    out: &mut TriBuffer,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    fill_col: [f32; 4],
    border_col: Option<[f32; 4]>,
    opaque: bool,
    layer: f32,
    corner_segs: usize,
) {
    let cs = corner_segs.max(2);
    let r = radius.min(w * 0.48).min(h * 0.48).max(0.0);
    if r < 0.75 {
        let n = [0.0f32, 0.0, 1.0];
        let p0 = [x as f32, y as f32, 0.0];
        let p1 = [(x + w) as f32, y as f32, 0.0];
        let p2 = [(x + w) as f32, (y + h) as f32, 0.0];
        let p3 = [x as f32, (y + h) as f32, 0.0];
        out.push_tri(p0, p1, p2, n, n, n, fill_col, 1.0, 1.0, 0.25, opaque, layer);
        out.push_tri(p0, p2, p3, n, n, n, fill_col, 0.25, 1.0, 1.0, opaque, layer);
        if let Some(bc) = border_col {
            emit_line_2d(out, x, y, x + w, y, 1.05, bc, layer);
            emit_line_2d(out, x + w, y, x + w, y + h, 1.05, bc, layer);
            emit_line_2d(out, x + w, y + h, x, y + h, 1.05, bc, layer);
            emit_line_2d(out, x, y + h, x, y, 1.05, bc, layer);
        }
        return;
    }
    let corners = [
        (x + w - r, y + r, -PI * 0.5, 0.0),
        (x + w - r, y + h - r, 0.0, PI * 0.5),
        (x + r, y + h - r, PI * 0.5, PI),
        (x + r, y + r, PI, PI * 1.5),
    ];
    let mut pts = Vec::with_capacity(4 * (cs + 1));
    for &(cx, cy, a0, a1) in &corners {
        for i in 0..=cs {
            let a = a0 + (a1 - a0) * (i as f64 / cs as f64);
            let (sa, ca) = sin_cos_f64(a);
            pts.push((cx + ca * r, cy + sa * r));
        }
    }
    let ctr = [(x + w * 0.5) as f32, (y + h * 0.5) as f32, 0.0];
    let n = [0.0f32, 0.0, 1.0];
    let len = pts.len();
    for i in 0..len {
        let a = pts[i];
        let b = pts[(i + 1) % len];
        out.push_tri(
            ctr,
            [a.0 as f32, a.1 as f32, 0.0],
            [b.0 as f32, b.1 as f32, 0.0],
            n,
            n,
            n,
            fill_col,
            0.25,
            1.0,
            0.25,
            opaque,
            layer,
        );
    }
    if let Some(bc) = border_col {
        for i in 0..len {
            let a = pts[i];
            let b = pts[(i + 1) % len];
            emit_line_2d(out, a.0, a.1, b.0, b.1, 1.05, bc, layer);
        }
    }
}

/// Emits a 2-layer soft analytical vector drop shadow behind a `05 WEB UI` SaaS card.
pub fn emit_web_shadow_2d(out: &mut TriBuffer, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let sh_outer = [0.004f32, 0.008, 0.022, 0.045];
    let sh_inner = [0.004f32, 0.008, 0.022, 0.055];
    emit_rounded_rect_2d(out, x - 1.0, y + 3.0, w + 2.0, h + 2.0, r + 1.0, sh_outer, false, LAYER_UI_PANEL, 3);
    emit_rounded_rect_2d(out, x, y + 1.5, w, h + 1.0, r, sh_inner, false, LAYER_UI_PANEL, 3);
}

// ============================================================================
// Live Compiled HTML5/CSS/SVG/MathML -> 3D BSP / 2D Flatten Vector Tessellator
// ============================================================================

/// Borrowed compiled `vux-html` Scene IR slices consumed by `studio_app` Scene 05
/// without introducing a circular dependency between `vux-render` and `vux-html`.
#[derive(Debug, Clone, Copy)]
pub struct LiveHtmlSceneInput<'a> {
    pub primitives: &'a [RenderPrimitive],
    pub top_layer_primitives: &'a [RenderPrimitive],
    pub dynamic_slabs: &'a [DynamicSlab],
    pub positioned_glyphs: &'a [PositionedGlyph],
    pub glyph_runs: &'a [GlyphRunSpan],
    pub gradient_stops: &'a [GradientStop],
    pub contour_segs: &'a [ContourSeg2D],
    pub background: OklchColor,
    pub layout_width: f64,
    pub layout_height: f64,
    pub bsp_max_depth: u32,
    pub dom_node_count: u32,
    pub aria_node_count: u32,
    pub rev: u32,
}

#[inline]
fn paint_to_lin_f32(paint: PaintStyle, stops: &[GradientStop]) -> [f32; 4] {
    match eval_paint_style(paint, Vec2::new(0.5, 0.5), stops, &[]) {
        Ok(c) => [c.r as f32, c.g as f32, c.b as f32, c.a as f32],
        Err(_) => [0.5, 0.5, 0.5, 1.0],
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_stage_quad(
    col3d: &mut Scene3DTessellator,
    flat_out: Option<&mut TriBuffer>,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    n: Vec3,
    col: [f32; 4],
    opaque: bool,
    layer: f32,
    z_layer: f64,
    cull: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    if let Some(buf) = flat_out {
        let nf = [0.0f32, 0.0, 1.0];
        let a = [p0.x as f32, p0.y as f32, 0.0];
        let b = [p1.x as f32, p1.y as f32, 0.0];
        let c = [p2.x as f32, p2.y as f32, 0.0];
        let d = [p3.x as f32, p3.y as f32, 0.0];
        buf.push_tri(a, b, c, nf, nf, nf, col, 1.0, 1.0, 0.25, opaque, layer);
        buf.push_tri(a, c, d, nf, nf, nf, col, 0.25, 1.0, 1.0, opaque, layer);
    } else {
        col3d.add_tri_layered(
            p0, p1, p2, n, n, n, col, 1.0, 1.0, 0.25, opaque, layer, cull, mode, eye, z_layer,
        );
        col3d.add_tri_layered(
            p0, p2, p3, n, n, n, col, 0.25, 1.0, 1.0, opaque, layer, cull, mode, eye, z_layer,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_stage_box(
    col3d: &mut Scene3DTessellator,
    flat_out: Option<&mut TriBuffer>,
    cx: f64,
    cy: f64,
    cz: f64,
    w: f64,
    h: f64,
    d: f64,
    fill_col: [f32; 4],
    border_col: Option<[f32; 4]>,
    opaque: bool,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let hx = w * 0.5;
    let hy = h * 0.5;
    let x0 = cx - hx;
    let x1 = cx + hx;
    let y0 = cy - hy;
    let y1 = cy + hy;
    if let Some(buf) = flat_out {
        // 2D FLATTEN MODE: strictly front quad only (2 tris vs 12 — 83% slab reduction, O(N) direct!)
        emit_stage_quad(
            col3d,
            Some(buf),
            Vec3::new(x0, y0, 0.0),
            Vec3::new(x1, y0, 0.0),
            Vec3::new(x1, y1, 0.0),
            Vec3::new(x0, y1, 0.0),
            Vec3::Z,
            fill_col,
            opaque,
            LAYER_SCENE_SOLID,
            z_layer,
            false,
            mode,
            eye,
        );
        if let Some(bc) = border_col {
            let bw = (w.min(h) * 0.014 + 0.008).min(0.016);
            emit_stage_quad(col3d, Some(buf), Vec3::new(x0, y1 - bw, 0.0), Vec3::new(x1, y1 - bw, 0.0), Vec3::new(x1, y1, 0.0), Vec3::new(x0, y1, 0.0), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, z_layer, false, mode, eye);
            emit_stage_quad(col3d, Some(buf), Vec3::new(x0, y0, 0.0), Vec3::new(x1, y0, 0.0), Vec3::new(x1, y0 + bw, 0.0), Vec3::new(x0, y0 + bw, 0.0), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, z_layer, false, mode, eye);
            emit_stage_quad(col3d, Some(buf), Vec3::new(x0, y0 + bw, 0.0), Vec3::new(x0 + bw, y0 + bw, 0.0), Vec3::new(x0 + bw, y1 - bw, 0.0), Vec3::new(x0, y1 - bw, 0.0), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, z_layer, false, mode, eye);
            emit_stage_quad(col3d, Some(buf), Vec3::new(x1 - bw, y0 + bw, 0.0), Vec3::new(x1, y0 + bw, 0.0), Vec3::new(x1, y1 - bw, 0.0), Vec3::new(x1 - bw, y1 - bw, 0.0), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, z_layer, false, mode, eye);
        }
        return;
    }

    let hz = (d * 0.5).max(0.008);
    let z0 = cz - hz;
    let z1 = cz + hz;
    let side_col = [fill_col[0] * 0.80, fill_col[1] * 0.80, fill_col[2] * 0.80, fill_col[3]];
    // Disjoint per-slab z_layer offsets prevent oblique centroid slicing!
    emit_stage_quad(col3d, None, Vec3::new(x1, y0, z0), Vec3::new(x0, y0, z0), Vec3::new(x0, y1, z0), Vec3::new(x1, y1, z0), Vec3::new(0.0, 0.0, -1.0), fill_col, opaque, LAYER_SCENE_SOLID, z_layer - 0.0004, opaque, mode, eye);
    emit_stage_quad(col3d, None, Vec3::new(x0, y1, z1), Vec3::new(x1, y1, z1), Vec3::new(x1, y1, z0), Vec3::new(x0, y1, z0), Vec3::Y, side_col, opaque, LAYER_SCENE_SOLID, z_layer - 0.0002, opaque, mode, eye);
    emit_stage_quad(col3d, None, Vec3::new(x0, y0, z0), Vec3::new(x1, y0, z0), Vec3::new(x1, y0, z1), Vec3::new(x0, y0, z1), Vec3::new(0.0, -1.0, 0.0), side_col, opaque, LAYER_SCENE_SOLID, z_layer - 0.0002, opaque, mode, eye);
    emit_stage_quad(col3d, None, Vec3::new(x1, y0, z1), Vec3::new(x1, y0, z0), Vec3::new(x1, y1, z0), Vec3::new(x1, y1, z1), Vec3::X, side_col, opaque, LAYER_SCENE_SOLID, z_layer - 0.0002, opaque, mode, eye);
    emit_stage_quad(col3d, None, Vec3::new(x0, y0, z0), Vec3::new(x0, y0, z1), Vec3::new(x0, y1, z1), Vec3::new(x0, y1, z0), Vec3::new(-1.0, 0.0, 0.0), side_col, opaque, LAYER_SCENE_SOLID, z_layer - 0.0002, opaque, mode, eye);
    emit_stage_quad(col3d, None, Vec3::new(x0, y0, z1), Vec3::new(x1, y0, z1), Vec3::new(x1, y1, z1), Vec3::new(x0, y1, z1), Vec3::Z, fill_col, opaque, LAYER_SCENE_SOLID, z_layer, opaque, mode, eye);

    if let Some(bc) = border_col {
        let bw = (w.min(h) * 0.015 + 0.009).min(0.019);
        let zf = z1 + 0.003;
        let zb = z_layer + 0.0002;
        emit_stage_quad(col3d, None, Vec3::new(x0, y1 - bw, zf), Vec3::new(x1, y1 - bw, zf), Vec3::new(x1, y1, zf), Vec3::new(x0, y1, zf), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, zb, false, mode, eye);
        emit_stage_quad(col3d, None, Vec3::new(x0, y0, zf), Vec3::new(x1, y0, zf), Vec3::new(x1, y0 + bw, zf), Vec3::new(x0, y0 + bw, zf), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, zb, false, mode, eye);
        emit_stage_quad(col3d, None, Vec3::new(x0, y0 + bw, zf), Vec3::new(x0 + bw, y0 + bw, zf), Vec3::new(x0 + bw, y1 - bw, zf), Vec3::new(x0, y1 - bw, zf), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, zb, false, mode, eye);
        emit_stage_quad(col3d, None, Vec3::new(x1 - bw, y0 + bw, zf), Vec3::new(x1, y0 + bw, zf), Vec3::new(x1, y1 - bw, zf), Vec3::new(x1 - bw, y1 - bw, zf), Vec3::Z, bc, opaque, LAYER_SCENE_SOLID, zb, false, mode, eye);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_stage_disk(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    cx: f64,
    cy: f64,
    cz: f64,
    r: f64,
    segs: usize,
    col: [f32; 4],
    opaque: bool,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let sc = segs.max(10);
    let c3 = Vec3::new(cx, cy, cz);
    for i in 0..sc {
        let a0 = (i as f64 / sc as f64) * 2.0 * PI;
        let a1 = ((i + 1) as f64 / sc as f64) * 2.0 * PI;
        let (s0, c0) = sin_cos_f64(a0);
        let (s1, c1) = sin_cos_f64(a1);
        let p1 = Vec3::new(cx + c0 * r, cy + s0 * r, cz);
        let p2 = Vec3::new(cx + c1 * r, cy + s1 * r, cz);
        if let Some(buf) = flat_out.as_deref_mut() {
            let nf = [0.0f32, 0.0, 1.0];
            buf.push_tri(
                [cx as f32, cy as f32, 0.0],
                [p1.x as f32, p1.y as f32, 0.0],
                [p2.x as f32, p2.y as f32, 0.0],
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
        } else {
            col3d.add_tri_layered(
                c3, p1, p2, Vec3::Z, Vec3::Z, Vec3::Z, col, 0.25, 1.0, 0.25, opaque,
                LAYER_SCENE_SOLID, false, mode, eye, z_layer,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tessellate_live_html_primitive<Fxy, Fz>(
    p: &RenderPrimitive,
    gradient_stops: &[GradientStop],
    contour_segs: &[ContourSeg2D],
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    scale: f64,
    z_explode: f64,
    is_flat: bool,
    map_xy: Fxy,
    map_z_fn: Fz,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) where
    Fxy: Fn(f64, f64) -> (f64, f64),
    Fz: Fn(f64) -> f64,
{
    let fill = paint_to_lin_f32(p.material.fill, gradient_stops);
    let stroke = paint_to_lin_f32(p.material.stroke, gradient_stops);
    let border = if stroke[3] > 0.04 && p.material.stroke_width > 0.0 {
        Some(stroke)
    } else {
        None
    };
    let opaque = p.material.opaque && fill[3] >= 0.99;

    match p.geom {
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            half_depth_z,
            ..
        } => {
            if fill[3] < 0.02 && border.is_none() {
                return;
            }
            let w_pt = p.transform.transform_point(center);
            let (wx, wy) = map_xy(w_pt.x, w_pt.y);
            let wz = map_z_fn(w_pt.z);
            let rw = (half_extents_xy[0] * 2.0 * scale).max(0.014);
            let rh = (half_extents_xy[1] * 2.0 * scale).max(0.014);
            let rd = ((half_depth_z * 2.0 * scale).max(0.036) * z_explode.clamp(0.4, 2.0)).min(0.16);
            let use_fill = if fill[3] > 0.02 { fill } else { [0.0, 0.0, 0.0, 0.0] };
            if use_fill[3] > 0.02 {
                emit_stage_box(
                    col3d,
                    flat_out,
                    wx,
                    wy,
                    wz,
                    rw,
                    rh,
                    rd,
                    use_fill,
                    border,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            } else if let Some(bc) = border {
                emit_stage_box(
                    col3d,
                    flat_out,
                    wx,
                    wy,
                    wz,
                    rw,
                    rh,
                    0.02,
                    [bc[0], bc[1], bc[2], 0.12],
                    Some(bc),
                    false,
                    z_layer,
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
            if fill[3] < 0.02 && border.is_none() {
                return;
            }
            let w_pt = p.transform.transform_point(center);
            let (wx, wy) = map_xy(w_pt.x, w_pt.y);
            let wz = map_z_fn(w_pt.z);
            let rw = (half_extents.x * 2.0 * scale).max(0.014);
            let rh = (half_extents.y * 2.0 * scale).max(0.014);
            let rd = (half_extents.z * 2.0 * scale).clamp(0.032, 0.16);
            emit_stage_box(
                col3d,
                flat_out,
                wx,
                wy,
                wz,
                rw,
                rh,
                rd,
                fill,
                border,
                opaque,
                z_layer,
                mode,
                eye,
            );
        }
        PrimitiveGeom::QuadPanel { corners, .. } => {
            if fill[3] < 0.02 {
                return;
            }
            let mut cs = [Vec3::ZERO; 4];
            for (i, c) in corners.iter().enumerate() {
                let wp = p.transform.transform_point(*c);
                let (wx, wy) = map_xy(wp.x, wp.y);
                cs[i] = Vec3::new(wx, wy, map_z_fn(wp.z));
            }
            emit_stage_quad(
                col3d,
                flat_out,
                cs[0],
                cs[1],
                cs[2],
                cs[3],
                Vec3::Z,
                fill,
                opaque,
                LAYER_SCENE_SOLID,
                z_layer,
                false,
                mode,
                eye,
            );
        }
        PrimitiveGeom::Sphere { center, radius } => {
            let wp = p.transform.transform_point(center);
            let (wx, wy) = map_xy(wp.x, wp.y);
            let wz = map_z_fn(wp.z) + if is_flat { 0.0 } else { 0.045 };
            let r = (radius * scale).max(0.025);
            emit_stage_disk(
                col3d,
                flat_out,
                wx,
                wy,
                wz,
                r,
                if is_flat { 16 } else { 22 },
                if fill[3] > 0.02 { fill } else { stroke },
                opaque,
                z_layer + 0.002,
                mode,
                eye,
            );
        }
        PrimitiveGeom::Superellipse(se) => {
            let wp = p.transform.transform_point(se.center);
            let (wx, wy) = map_xy(wp.x, wp.y);
            let wz = map_z_fn(wp.z) + if is_flat { 0.0 } else { 0.045 };
            let rx = (se.a * scale).max(0.020);
            let ry = (se.b * scale).max(0.020);
            let col = if fill[3] > 0.02 { fill } else { stroke };
            let segs = if is_flat { 18 } else { 24 };
            let c3 = Vec3::new(wx, wy, wz);
            for i in 0..segs {
                let a0 = (i as f64 / segs as f64) * 2.0 * PI;
                let a1 = ((i + 1) as f64 / segs as f64) * 2.0 * PI;
                let (s0, c0) = sin_cos_f64(a0);
                let (s1, c1) = sin_cos_f64(a1);
                let p1 = Vec3::new(
                    wx + rx * signed_pow_f64(c0, se.eps),
                    wy + ry * signed_pow_f64(s0, se.eps),
                    wz,
                );
                let p2 = Vec3::new(
                    wx + rx * signed_pow_f64(c1, se.eps),
                    wy + ry * signed_pow_f64(s1, se.eps),
                    wz,
                );
                if let Some(buf) = flat_out.as_deref_mut() {
                    let nf = [0.0f32, 0.0, 1.0];
                    buf.push_tri(
                        [wx as f32, wy as f32, 0.0],
                        [p1.x as f32, p1.y as f32, 0.0],
                        [p2.x as f32, p2.y as f32, 0.0],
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
                } else {
                    col3d.add_tri_layered(
                        c3, p1, p2, Vec3::Z, Vec3::Z, Vec3::Z, col, 0.25, 1.0, 0.25, opaque,
                        LAYER_SCENE_SOLID, false, mode, eye, z_layer + 0.002,
                    );
                }
            }
        }
        PrimitiveGeom::Line(line) => {
            let a = p.transform.transform_point(line.p0);
            let b = p.transform.transform_point(line.p1);
            let (ax, ay) = map_xy(a.x, a.y);
            let (bx, by) = map_xy(b.x, b.y);
            let wz = map_z_fn(0.5 * (a.z + b.z)) + if is_flat { 0.0 } else { 0.03 };
            let c = if stroke[3] > 0.02 { stroke } else { fill };
            if c[3] > 0.02 {
                let thick = (p.material.stroke_width * scale).clamp(0.012, 0.045);
                let dx = bx - ax;
                let dy = by - ay;
                let len = sqrt_f64(dx * dx + dy * dy);
                if len > 1.0e-5 {
                    let nx = (-dy / len) * (thick * 0.5);
                    let ny = (dx / len) * (thick * 0.5);
                    emit_stage_quad(
                        col3d,
                        flat_out,
                        Vec3::new(ax + nx, ay + ny, wz),
                        Vec3::new(bx + nx, by + ny, wz),
                        Vec3::new(bx - nx, by - ny, wz),
                        Vec3::new(ax - nx, ay - ny, wz),
                        Vec3::Z,
                        c,
                        c[3] >= 0.99,
                        LAYER_GLYPH,
                        z_layer + 0.001,
                        false,
                        mode,
                        eye,
                    );
                }
            }
        }
        PrimitiveGeom::QuadBezier(q) => {
            let a = p.transform.transform_point(q.p0);
            let b = p.transform.transform_point(q.p1);
            let c = p.transform.transform_point(q.p2);
            let (ax, ay) = map_xy(a.x, a.y);
            let (bx, by) = map_xy(b.x, b.y);
            let (cx, cy) = map_xy(c.x, c.y);
            let wz = map_z_fn(a.z) + if is_flat { 0.0 } else { 0.045 };
            let col = if stroke[3] > 0.02 { stroke } else { fill };
            let steps = if is_flat { 10 } else { 16 };
            let mut spine = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let mt = 1.0 - t;
                spine.push(Vec2::new(
                    mt * mt * ax + 2.0 * mt * t * bx + t * t * cx,
                    mt * mt * ay + 2.0 * mt * t * by + t * t * cy,
                ));
            }
            let thick = (p.material.stroke_width * scale).clamp(0.016, 0.048);
            let poly = build_closed_band_outline(&spine, thick * 0.5, thick * 0.5);
            let tris = triangulate_closed_contours_2d(&[poly]);
            for [u, v, wv] in tris {
                if let Some(buf) = flat_out.as_deref_mut() {
                    let nf = [0.0f32, 0.0, 1.0];
                    buf.push_tri(
                        [u.x as f32, u.y as f32, 0.0],
                        [v.x as f32, v.y as f32, 0.0],
                        [wv.x as f32, wv.y as f32, 0.0],
                        nf,
                        nf,
                        nf,
                        col,
                        0.8,
                        0.8,
                        0.8,
                        true,
                        LAYER_GLYPH,
                    );
                } else {
                    col3d.add_tri_layered(
                        Vec3::new(u.x, u.y, wz),
                        Vec3::new(v.x, v.y, wz),
                        Vec3::new(wv.x, wv.y, wz),
                        Vec3::Z,
                        Vec3::Z,
                        Vec3::Z,
                        col,
                        0.8,
                        0.8,
                        0.8,
                        true,
                        LAYER_GLYPH,
                        false,
                        mode,
                        eye,
                        z_layer + 0.001,
                    );
                }
            }
        }
        PrimitiveGeom::CubicBezier(cb) => {
            let p0 = p.transform.transform_point(cb.p0);
            let p1 = p.transform.transform_point(cb.p1);
            let p2 = p.transform.transform_point(cb.p2);
            let p3 = p.transform.transform_point(cb.p3);
            let (x0, y0) = map_xy(p0.x, p0.y);
            let (x1, y1) = map_xy(p1.x, p1.y);
            let (x2, y2) = map_xy(p2.x, p2.y);
            let (x3, y3) = map_xy(p3.x, p3.y);
            let wz = map_z_fn(p0.z) + if is_flat { 0.0 } else { 0.045 };
            let col = if stroke[3] > 0.02 { stroke } else { fill };
            let steps = if is_flat { 12 } else { 18 };
            let mut spine = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let mt = 1.0 - t;
                let c0 = mt * mt * mt;
                let c1 = 3.0 * mt * mt * t;
                let c2 = 3.0 * mt * t * t;
                let c3 = t * t * t;
                spine.push(Vec2::new(
                    c0 * x0 + c1 * x1 + c2 * x2 + c3 * x3,
                    c0 * y0 + c1 * y1 + c2 * y2 + c3 * y3,
                ));
            }
            let thick = (p.material.stroke_width * scale).clamp(0.016, 0.048);
            let poly = build_closed_band_outline(&spine, thick * 0.5, thick * 0.5);
            let tris = triangulate_closed_contours_2d(&[poly]);
            for [u, v, wv] in tris {
                if let Some(buf) = flat_out.as_deref_mut() {
                    let nf = [0.0f32, 0.0, 1.0];
                    buf.push_tri(
                        [u.x as f32, u.y as f32, 0.0],
                        [v.x as f32, v.y as f32, 0.0],
                        [wv.x as f32, wv.y as f32, 0.0],
                        nf,
                        nf,
                        nf,
                        col,
                        0.8,
                        0.8,
                        0.8,
                        true,
                        LAYER_GLYPH,
                    );
                } else {
                    col3d.add_tri_layered(
                        Vec3::new(u.x, u.y, wz),
                        Vec3::new(v.x, v.y, wz),
                        Vec3::new(wv.x, wv.y, wz),
                        Vec3::Z,
                        Vec3::Z,
                        Vec3::Z,
                        col,
                        0.8,
                        0.8,
                        0.8,
                        true,
                        LAYER_GLYPH,
                        false,
                        mode,
                        eye,
                        z_layer + 0.001,
                    );
                }
            }
        }
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            ..
        } => {
            let start = seg_offset as usize;
            let end = start.saturating_add(seg_len as usize).min(contour_segs.len());
            if start < end {
                let mut ring = Vec::with_capacity((end - start) * 2);
                for seg in &contour_segs[start..end] {
                    match *seg {
                        ContourSeg2D::Line { p0, .. } => {
                            let (ax, ay) = map_xy(p0.x, p0.y);
                            ring.push(Vec2::new(ax, ay));
                        }
                        ContourSeg2D::Quad { p0, p1, p2 } => {
                            for step in 0..3 {
                                let t = step as f64 / 3.0;
                                let mt = 1.0 - t;
                                let x = mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x;
                                let y = mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y;
                                let (ax, ay) = map_xy(x, y);
                                ring.push(Vec2::new(ax, ay));
                            }
                        }
                        ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                            for step in 0..4 {
                                let t = step as f64 / 4.0;
                                let mt = 1.0 - t;
                                let c0 = mt * mt * mt;
                                let c1 = 3.0 * mt * mt * t;
                                let c2 = 3.0 * mt * t * t;
                                let c3 = t * t * t;
                                let (ax, ay) = map_xy(
                                    c0 * p0.x + c1 * p1.x + c2 * p2.x + c3 * p3.x,
                                    c0 * p0.y + c1 * p1.y + c2 * p2.y + c3 * p3.y,
                                );
                                ring.push(Vec2::new(ax, ay));
                            }
                        }
                    }
                }
                if signed_area_2d(&ring) < 0.0 {
                    ring.reverse();
                }
                let wz = map_z_fn(z_center) + if is_flat { 0.0 } else { 0.04 };
                let col = if fill[3] > 0.02 { fill } else { stroke };
                let tris = triangulate_closed_contours_2d(&[ring]);
                for [u, v, wv] in tris {
                    if let Some(buf) = flat_out.as_deref_mut() {
                        let nf = [0.0f32, 0.0, 1.0];
                        buf.push_tri(
                            [u.x as f32, u.y as f32, 0.0],
                            [v.x as f32, v.y as f32, 0.0],
                            [wv.x as f32, wv.y as f32, 0.0],
                            nf,
                            nf,
                            nf,
                            col,
                            0.8,
                            0.8,
                            0.8,
                            opaque,
                            LAYER_SCENE_SOLID,
                        );
                    } else {
                        col3d.add_tri_layered(
                            Vec3::new(u.x, u.y, wz),
                            Vec3::new(v.x, v.y, wz),
                            Vec3::new(wv.x, wv.y, wz),
                            Vec3::Z,
                            Vec3::Z,
                            Vec3::Z,
                            col,
                            0.8,
                            0.8,
                            0.8,
                            opaque,
                            LAYER_SCENE_SOLID,
                            false,
                            mode,
                            eye,
                            z_layer + 0.001,
                        );
                    }
                }
            }
        }
        _ => {
            // Fallback AABB card for any remaining analytical primitive
            if fill[3] > 0.02 {
                let c = (p.aabb.min + p.aabb.max) * 0.5;
                let ext = p.aabb.max - p.aabb.min;
                let (wx, wy) = map_xy(c.x, c.y);
                emit_stage_box(
                    col3d,
                    flat_out,
                    wx,
                    wy,
                    map_z_fn(c.z),
                    (ext.x * scale).max(0.015),
                    (ext.y * scale).max(0.015),
                    0.03,
                    fill,
                    border,
                    opaque,
                    z_layer,
                    mode,
                    eye,
                );
            }
        }
    }
}

/// Tessellates a live compiled `vux-html` `SceneIr` into EITHER full 3D BSP extruded geometry
/// (`flatten_2d == false`) OR direct zero-sort `O(N)` 2D Flatten quads (`flatten_2d == true`).
#[allow(clippy::too_many_arguments)]
pub fn tessellate_live_html_scene(
    html: &LiveHtmlSceneInput<'_>,
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    glyphs: &mut GlyphMeshCache,
    z_explode: f64,
    show_bsp: bool,
    show_aria: bool,
    web_mode: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    // Compute content X/Y bounds across normal + top_layer primitives, while keeping Z normalization
    // strictly on normal primitives so TOP_LAYER_Z_OFFSET (100+) does not squash 3D card relief.
    let mut min_x = 0.0f64;
    let mut min_y = 0.0f64;
    let mut max_x = html.layout_width.max(120.0);
    let mut max_y = html.layout_height.max(90.0);
    let mut min_z = 0.0f64;
    let mut max_z = 1.0f64;
    let mut bx0 = f64::INFINITY;
    let mut by0 = f64::INFINITY;
    let mut bx1 = f64::NEG_INFINITY;
    let mut by1 = f64::NEG_INFINITY;
    for p in html.primitives.iter().chain(html.top_layer_primitives.iter()) {
        if p.aabb.min.x.is_finite()
            && p.aabb.max.x.is_finite()
            && p.aabb.min.y.is_finite()
            && p.aabb.max.y.is_finite()
        {
            bx0 = bx0.min(p.aabb.min.x);
            by0 = by0.min(p.aabb.min.y);
            bx1 = bx1.max(p.aabb.max.x);
            by1 = by1.max(p.aabb.max.y);
        }
    }
    if bx0.is_finite() && bx1 > bx0 + 1.0 && by1 > by0 + 1.0 {
        min_x = bx0;
        min_y = by0;
        max_x = bx1;
        max_y = by1;
    }
    if !html.primitives.is_empty() {
        let mut bz0 = f64::INFINITY;
        let mut bz1 = f64::NEG_INFINITY;
        for p in html.primitives {
            if p.aabb.min.z.is_finite() && p.aabb.max.z.is_finite() {
                bz0 = bz0.min(p.aabb.min.z);
                bz1 = bz1.max(p.aabb.max.z);
            }
        }
        if bz0.is_finite() {
            min_z = bz0;
            max_z = bz1.max(bz0 + 1.0);
        }
    }

    let mut top_min_z = 100.0f64;
    let mut top_max_z = 101.0f64;
    if !html.top_layer_primitives.is_empty() {
        let mut tz0 = f64::INFINITY;
        let mut tz1 = f64::NEG_INFINITY;
        for p in html.top_layer_primitives {
            if p.aabb.min.z.is_finite() && p.aabb.max.z.is_finite() {
                tz0 = tz0.min(p.aabb.min.z);
                tz1 = tz1.max(p.aabb.max.z);
            }
        }
        if tz0.is_finite() {
            top_min_z = tz0;
            top_max_z = tz1.max(tz0 + 1.0);
        }
    }

    let span_x = (max_x - min_x).max(64.0);
    let span_y = (max_y - min_y).max(48.0);
    let cx_html = 0.5 * (min_x + max_x);
    let cy_html = 0.5 * (min_y + max_y);
    let scale = (4.28 / span_x).min(2.62 / span_y);
    let z_exp_c = z_explode.clamp(0.15, 3.0);
    let z_span = (max_z - min_z).max(12.0);
    let z_scale = (0.72 / z_span) * z_exp_c;
    let is_flat = flat_out.is_some();

    // `vux-html::layout3d` uses right-handed `+Y UP` coordinates — preserve +Y directly!
    let map_xy = |x: f64, y: f64| ((x - cx_html) * scale, (y - cy_html) * scale);
    let map_z = |z: f64, rank: usize| -> f64 {
        if is_flat {
            0.0
        } else {
            ((z - min_z) * z_scale) + (rank as f64) * 0.0022 * z_explode - 0.25
        }
    };
    let max_normal_wz = if is_flat {
        0.0
    } else {
        ((max_z - min_z) * z_scale) + (html.primitives.len() as f64) * 0.0022 * z_explode - 0.25
    };
    let top_z_span = (top_max_z - top_min_z).max(1.0);
    let top_wz_base = max_normal_wz + 0.12 * z_exp_c;
    let top_wz_range = 0.24 * z_exp_c;
    let map_z_top = |z: f64, top_rank: usize| -> f64 {
        if is_flat {
            0.0
        } else {
            let frac = ((z - top_min_z) / top_z_span).clamp(0.0, 1.5);
            top_wz_base + frac * top_wz_range + (top_rank as f64) * 0.0022 * z_exp_c
        }
    };

    // Base page container card with soft analytical vector drop shadow in WEB UI mode
    let page_w = (span_x * scale + 0.16).min(4.78);
    let page_h = (span_y * scale + 0.16).min(2.84);
    let bg_lin = match oklch_to_linear_srgb_clamped(html.background) {
        Ok(c) => [c.r as f32, c.g as f32, c.b as f32, 1.0],
        Err(_) => [0.97, 0.98, 0.99, 1.0],
    };
    let page_bg = if web_mode && (bg_lin[0] + bg_lin[1] + bg_lin[2]) < 0.08 {
        // Keep explicitly styled CSS backgrounds intact; lift pure-black default canvas subtly in WEB UI
        [0.972, 0.980, 0.992, 1.0]
    } else {
        bg_lin
    };
    let page_bd = if web_mode {
        Some([0.76, 0.81, 0.88, 1.0])
    } else {
        Some([0.12, 0.24, 0.42, 1.0])
    };
    let z_stage = if is_flat { 0.0 } else { -0.34 };
    if web_mode {
        let sx = page_w * 0.5;
        let sy = page_h * 0.5;
        emit_stage_quad(
            col3d,
            flat_out.as_deref_mut(),
            Vec3::new(-sx + 0.03, -sy - 0.05, z_stage - 0.04),
            Vec3::new(sx + 0.05, -sy - 0.05, z_stage - 0.04),
            Vec3::new(sx + 0.05, sy - 0.03, z_stage - 0.04),
            Vec3::new(-sx + 0.03, sy - 0.03, z_stage - 0.04),
            Vec3::Z,
            [0.004, 0.008, 0.022, 0.075],
            false,
            LAYER_BSP_ACCENT,
            -0.02,
            false,
            mode,
            eye,
        );
    }
    emit_stage_box(
        col3d,
        flat_out.as_deref_mut(),
        0.0,
        0.0,
        z_stage,
        page_w,
        page_h,
        0.05,
        page_bg,
        page_bd,
        true,
        0.0,
        mode,
        eye,
    );

    // 1. Emit normal primitives preserving CSS z-center + DOM painter order!
    let mut order: Vec<usize> = (0..html.primitives.len()).collect();
    order.sort_by(|&a, &b| {
        let za = 0.5 * (html.primitives[a].aabb.min.z + html.primitives[a].aabb.max.z);
        let zb = 0.5 * (html.primitives[b].aabb.min.z + html.primitives[b].aabb.max.z);
        za.total_cmp(&zb).then_with(|| a.cmp(&b))
    });

    for (rank, &idx) in order.iter().enumerate() {
        let p = &html.primitives[idx];
        let z_center_p = 0.5 * (p.aabb.min.z + p.aabb.max.z);
        let z_layer = 0.01 + (rank as f64) * 0.002 + ((z_center_p - min_z) / z_span) * 0.5;
        tessellate_live_html_primitive(
            p,
            html.gradient_stops,
            html.contour_segs,
            col3d,
            flat_out.as_deref_mut(),
            scale,
            z_explode,
            is_flat,
            map_xy,
            |z| map_z(z, rank),
            z_layer,
            mode,
            eye,
        );
    }

    // 2. Emit top-layer primitives (<title> HUD bezel, <dialog open> scrim/modal, popover)
    // strictly above normal primitives in both 2D Flatten and 3D BSP!
    let norm_end_zlayer = 0.52 + (html.primitives.len() as f64) * 0.002;
    let top_base_zlayer = norm_end_zlayer + 0.04;
    let mut top_order: Vec<(u32, f64, usize)> = (0..html.top_layer_primitives.len())
        .map(|i| {
            let layer_ord = html
                .dynamic_slabs
                .iter()
                .find(|s| s.is_top_layer && (s.prim_index as usize) == i)
                .map(|s| s.layer_order)
                .unwrap_or(u32::MAX);
            let p = &html.top_layer_primitives[i];
            let zc = 0.5 * (p.aabb.min.z + p.aabb.max.z);
            (layer_ord, zc, i)
        })
        .collect();
    top_order.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    for (top_rank, &(_, z_center_p, idx)) in top_order.iter().enumerate() {
        let p = &html.top_layer_primitives[idx];
        let frac = ((z_center_p - top_min_z) / top_z_span).clamp(0.0, 1.5);
        let z_layer = top_base_zlayer + (top_rank as f64) * 0.02 + frac * 0.01;
        tessellate_live_html_primitive(
            p,
            html.gradient_stops,
            html.contour_segs,
            col3d,
            flat_out.as_deref_mut(),
            scale,
            z_explode,
            is_flat,
            map_xy,
            |z| map_z_top(z, top_rank),
            z_layer,
            mode,
            eye,
        );
    }

    // 3. Emit every compiled HTML/SVG/MathML glyph run on top using VectorFontMaster!
    let top_end_zlayer = top_base_zlayer + (top_order.len() as f64) * 0.02 + 0.02;
    let base_text_zlayer = top_end_zlayer + 0.08;
    for (r_idx, run) in html.glyph_runs.iter().enumerate() {
        let start = run.start as usize;
        let end = start.saturating_add(run.len as usize).min(html.positioned_glyphs.len());
        if start >= end {
            continue;
        }
        let col = match oklch_to_linear_srgb_clamped(run.color) {
            Ok(c) => [c.r as f32, c.g as f32, c.b as f32, c.a.max(0.95) as f32],
            Err(_) => [0.95, 0.97, 1.0, 1.0],
        };
        for g in &html.positioned_glyphs[start..end] {
            let Some(ch) = char::from_u32(g.codepoint) else {
                continue;
            };
            if ch == ' ' || ch.is_control() {
                continue;
            }
            let lp = run.transform.transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
            let (wx, wy) = map_xy(lp.x, lp.y);
            let cap_h = (g.scale * 0.72 * scale).clamp(0.024, 0.34);
            let (wz, zl) = if !html.top_layer_primitives.is_empty() && lp.z >= top_min_z - 2.0 {
                let top_wz = map_z_top(lp.z, top_order.len() + r_idx) + if is_flat { 0.0 } else { 0.06 };
                let top_zl = base_text_zlayer
                    + 0.5
                    + ((lp.z - top_min_z) / top_z_span).clamp(0.0, 1.5) * 0.1
                    + 0.004;
                (top_wz, top_zl)
            } else {
                let norm_wz = map_z(lp.z, html.primitives.len() + r_idx) + if is_flat { 0.0 } else { 0.06 };
                let norm_zl = base_text_zlayer + ((lp.z - min_z) / z_span) * 0.5 + 0.004;
                (norm_wz, norm_zl)
            };
            if let Some(buf) = flat_out.as_deref_mut() {
                glyphs.emit_codepoint_flat_world(buf, ch, wx, wy, cap_h, col);
            } else {
                glyphs.emit_codepoint_3d(col3d, ch, wx, wy, wz, cap_h, col, zl, mode, eye);
            }
        }
    }

    // Optional Tier-2 BSP Split Plane & ARIA Overlay (3D mode)
    if show_bsp && !is_flat && !web_mode {
        let bsp_col = oklch_deg_to_lin_f32(0.76, 0.14, 78.0, 0.18);
        emit_stage_quad(
            col3d,
            None,
            Vec3::new(0.0, -1.50, -0.45),
            Vec3::new(0.0, 1.50, -0.45),
            Vec3::new(0.0, 1.50, 0.95),
            Vec3::new(0.0, -1.50, 0.95),
            Vec3::X,
            bsp_col,
            false,
            LAYER_BSP_ACCENT,
            0.005,
            false,
            mode,
            eye,
        );
    }
    if show_aria {
        let ac = [0.06f32, 0.65, 0.85, 0.78];
        let sx = page_w * 0.5 + 0.03;
        let sy = page_h * 0.5 + 0.03;
        let az = if is_flat { 0.0 } else { 0.62 };
        let t = 0.015;
        let zl = base_text_zlayer + 0.80;
        emit_stage_quad(col3d, flat_out.as_deref_mut(), Vec3::new(-sx, sy - t, az), Vec3::new(sx, sy - t, az), Vec3::new(sx, sy, az), Vec3::new(-sx, sy, az), Vec3::Z, ac, false, LAYER_BSP_ACCENT, zl, false, mode, eye);
        emit_stage_quad(col3d, flat_out.as_deref_mut(), Vec3::new(-sx, -sy, az), Vec3::new(sx, -sy, az), Vec3::new(sx, -sy + t, az), Vec3::new(-sx, -sy + t, az), Vec3::Z, ac, false, LAYER_BSP_ACCENT, zl, false, mode, eye);
        emit_stage_quad(col3d, flat_out.as_deref_mut(), Vec3::new(-sx, -sy, az), Vec3::new(-sx + t, -sy, az), Vec3::new(-sx + t, sy, az), Vec3::new(-sx, sy, az), Vec3::Z, ac, false, LAYER_BSP_ACCENT, zl, false, mode, eye);
        emit_stage_quad(col3d, flat_out, Vec3::new(sx - t, -sy, az), Vec3::new(sx, -sy, az), Vec3::new(sx, sy, az), Vec3::new(sx - t, sy, az), Vec3::Z, ac, false, LAYER_BSP_ACCENT, zl, false, mode, eye);
    }
}

// ============================================================================
// Feature F6 Pure-Vector Visual Builder & Physical Preview Tessellators
// ============================================================================

/// Tessellates a rational quadratic Bézier conic arc (`RationalConicArc3`) into pure-vector ribbon quads.
#[allow(clippy::too_many_arguments)]
pub fn tessellate_rational_arc_3d(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    w0: f64,
    w1: f64,
    w2: f64,
    steps: usize,
    half_w: f64,
    color: [f32; 4],
    opaque: bool,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let st = steps.max(6);
    let mut pts = Vec::with_capacity(st + 1);
    for i in 0..=st {
        let t = i as f64 / st as f64;
        let mt = 1.0 - t;
        let b0 = mt * mt * w0;
        let b1 = 2.0 * mt * t * w1;
        let b2 = t * t * w2;
        let denom = b0 + b1 + b2;
        let pt = if abs_f64(denom) > 1.0e-12 {
            (p0 * b0 + p1 * b1 + p2 * b2) * (1.0 / denom)
        } else {
            p0.lerp(p2, t)
        };
        pts.push(pt);
    }
    let hw = half_w.max(0.012);
    for i in 0..st {
        let a = pts[i];
        let b = pts[i + 1];
        let d = b - a;
        if d.length_sq() < 1.0e-12 {
            continue;
        }
        let tang = vec3_norm_det(d);
        let side = if flat_out.is_some() {
            vec3_norm_det(Vec3::new(-tang.y, tang.x, 0.0))
        } else {
            let up = if abs_f64(tang.z) < 0.9 { Vec3::Z } else { Vec3::Y };
            vec3_norm_det(tang.cross(up))
        };
        let norm = if flat_out.is_some() {
            Vec3::Z
        } else {
            vec3_norm_det(side.cross(tang))
        };
        let al = a - side * hw;
        let ar = a + side * hw;
        let bl = b - side * hw;
        let br = b + side * hw;
        emit_stage_quad(
            col3d,
            flat_out.as_deref_mut(),
            al,
            ar,
            br,
            bl,
            norm,
            color,
            opaque,
            LAYER_SCENE_SOLID,
            z_layer,
            false,
            mode,
            eye,
        );
    }
}

/// Extrudes a 4-corner `QuadPanel` along its analytical face normal into a 3D slab with
/// `back_face_cull = true` in 3D mode (supporting `OCCLUDED WIRE` vs `X-RAY WIRE` proofs),
/// or emits a single front quad in `2D FLATTEN` mode.
#[allow(clippy::too_many_arguments)]
pub fn tessellate_quad_panel_slab_3d(
    col3d: &mut Scene3DTessellator,
    flat_out: Option<&mut TriBuffer>,
    corners: [Vec3; 4],
    thickness: f64,
    fill_col: [f32; 4],
    border_col: Option<[f32; 4]>,
    opaque: bool,
    back_face_cull: bool,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let raw_n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let n = if raw_n.length_sq() > 1.0e-12 {
        vec3_norm_det(raw_n)
    } else {
        Vec3::Z
    };
    if let Some(buf) = flat_out {
        emit_stage_quad(
            col3d,
            Some(buf),
            Vec3::new(corners[0].x, corners[0].y, 0.0),
            Vec3::new(corners[1].x, corners[1].y, 0.0),
            Vec3::new(corners[2].x, corners[2].y, 0.0),
            Vec3::new(corners[3].x, corners[3].y, 0.0),
            Vec3::Z,
            fill_col,
            opaque,
            LAYER_SCENE_SOLID,
            z_layer,
            false,
            mode,
            eye,
        );
        if let Some(bc) = border_col {
            for i in 0..4 {
                let a = corners[i];
                let b = corners[(i + 1) % 4];
                let d = b - a;
                if d.length_sq() > 1.0e-12 {
                    let perp = vec3_norm_det(Vec3::new(-d.y, d.x, 0.0)) * 0.012;
                    emit_stage_quad(
                        col3d,
                        Some(buf),
                        Vec3::new(a.x - perp.x, a.y - perp.y, 0.0),
                        Vec3::new(b.x - perp.x, b.y - perp.y, 0.0),
                        Vec3::new(b.x + perp.x, b.y + perp.y, 0.0),
                        Vec3::new(a.x + perp.x, a.y + perp.y, 0.0),
                        Vec3::Z,
                        bc,
                        opaque,
                        LAYER_SCENE_SOLID,
                        z_layer,
                        false,
                        mode,
                        eye,
                    );
                }
            }
        }
        return;
    }

    let ht = (thickness * 0.5).max(0.025);
    let f = [
        corners[0] + n * ht,
        corners[1] + n * ht,
        corners[2] + n * ht,
        corners[3] + n * ht,
    ];
    let b = [
        corners[0] - n * ht,
        corners[1] - n * ht,
        corners[2] - n * ht,
        corners[3] - n * ht,
    ];
    let side_col = [
        fill_col[0] * 0.78,
        fill_col[1] * 0.78,
        fill_col[2] * 0.78,
        fill_col[3],
    ];
    emit_stage_quad(
        col3d,
        None,
        b[3],
        b[2],
        b[1],
        b[0],
        -n,
        fill_col,
        opaque,
        LAYER_SCENE_SOLID,
        z_layer - 0.0004,
        back_face_cull,
        mode,
        eye,
    );
    for i in 0..4 {
        let j = (i + 1) % 4;
        let sn = vec3_norm_det((b[i] - f[i]).cross(f[j] - f[i]));
        emit_stage_quad(
            col3d,
            None,
            f[i],
            b[i],
            b[j],
            f[j],
            sn,
            side_col,
            opaque,
            LAYER_SCENE_SOLID,
            z_layer - 0.0002,
            back_face_cull,
            mode,
            eye,
        );
    }
    emit_stage_quad(
        col3d,
        None,
        f[0],
        f[1],
        f[2],
        f[3],
        n,
        fill_col,
        opaque,
        LAYER_SCENE_SOLID,
        z_layer,
        back_face_cull,
        mode,
        eye,
    );
    if let Some(bc) = border_col {
        for i in 0..4 {
            let j = (i + 1) % 4;
            let e_dir = vec3_norm_det(f[j] - f[i]);
            let perp = vec3_norm_det(n.cross(e_dir)) * 0.012;
            let zf = n * 0.003;
            emit_stage_quad(
                col3d,
                None,
                f[i] - perp + zf,
                f[j] - perp + zf,
                f[j] + perp + zf,
                f[i] + perp + zf,
                n,
                bc,
                opaque,
                LAYER_SCENE_SOLID,
                z_layer + 0.0002,
                false,
                mode,
                eye,
            );
        }
    }
}

/// Public stage-quad helper for `studio_app` multi-runtime rendering.
#[allow(clippy::too_many_arguments)]
pub fn emit_stage_quad_pub(
    col3d: &mut Scene3DTessellator,
    flat_out: Option<&mut TriBuffer>,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    n: Vec3,
    col: [f32; 4],
    opaque: bool,
    layer: f32,
    z_layer: f64,
    cull: bool,
    mode: TessRenderMode,
    eye: Vec3,
) {
    emit_stage_quad(
        col3d, flat_out, p0, p1, p2, p3, n, col, opaque, layer, z_layer, cull, mode, eye,
    );
}

/// Public stage-box helper for `studio_app` multi-runtime rendering.
#[allow(clippy::too_many_arguments)]
pub fn emit_stage_box_pub(
    col3d: &mut Scene3DTessellator,
    flat_out: Option<&mut TriBuffer>,
    cx: f64,
    cy: f64,
    cz: f64,
    w: f64,
    h: f64,
    d: f64,
    fill_col: [f32; 4],
    border_col: Option<[f32; 4]>,
    opaque: bool,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    emit_stage_box(
        col3d, flat_out, cx, cy, cz, w, h, d, fill_col, border_col, opaque, z_layer, mode, eye,
    );
}

/// Tessellates an analytical OKLCH `(L, C)` color slice grid at `hue_rad` for `ColorSlice2D`.
#[allow(clippy::too_many_arguments)]
pub fn tessellate_color_slice_2d(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    cx: f64,
    cy: f64,
    cz: f64,
    half_w: f64,
    half_h: f64,
    hue_rad: f64,
    z_layer: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    const COLS: usize = 6;
    const ROWS: usize = 5;
    let cw = (2.0 * half_w.max(0.02)) / COLS as f64;
    let ch = (2.0 * half_h.max(0.02)) / ROWS as f64;
    let x0 = cx - half_w.max(0.02);
    let y0 = cy - half_h.max(0.02);
    let hue_deg = crate::backend::rem_euclid_f64(hue_rad * (180.0 / PI), 360.0);
    for r in 0..ROWS {
        let l = 0.25 + 0.65 * ((r as f64 + 0.5) / ROWS as f64);
        for c in 0..COLS {
            let chroma = 0.02 + 0.14 * ((c as f64 + 0.5) / COLS as f64);
            let col = oklch_deg_to_lin_f32(l, chroma, hue_deg, 1.0);
            let px0 = x0 + (c as f64) * cw;
            let px1 = px0 + cw;
            let py0 = y0 + (r as f64) * ch;
            let py1 = py0 + ch;
            emit_stage_quad(
                col3d,
                flat_out.as_deref_mut(),
                Vec3::new(px0, py0, cz),
                Vec3::new(px1, py0, cz),
                Vec3::new(px1, py1, cz),
                Vec3::new(px0, py1, cz),
                Vec3::Z,
                col,
                true,
                LAYER_SCENE_SOLID,
                z_layer,
                false,
                mode,
                eye,
            );
        }
    }
}

/// Pure-vector WebGL2 preview of Class 1A `Mono1BitBackend` (`128x64` packed 1-bit VRAM).
#[allow(clippy::too_many_arguments)]
pub fn tessellate_mono_1bit_oled_preview(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    packed_vram: &[u8],
    width: u32,
    height: u32,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let stage_w = 3.84;
    let stage_h = stage_w * (h as f64 / w as f64);
    let bezel_bg = [0.008f32, 0.015, 0.028, 1.0];
    let bezel_bd = Some([0.12f32, 0.62, 0.92, 1.0]);
    let pixel_col = [0.18f32, 0.94, 0.98, 1.0];

    emit_stage_box(
        col3d,
        flat_out.as_deref_mut(),
        0.0,
        0.0,
        -0.06,
        stage_w + 0.24,
        stage_h + 0.24,
        0.08,
        bezel_bg,
        bezel_bd,
        true,
        0.0,
        mode,
        eye,
    );

    let cell_w = stage_w / w as f64;
    let cell_h = stage_h / h as f64;
    let dot_w = cell_w * 0.84;
    let dot_h = cell_h * 0.84;
    let ox = -stage_w * 0.5 + (cell_w - dot_w) * 0.5;
    let oy = stage_h * 0.5 - cell_h + (cell_h - dot_h) * 0.5;
    let row_stride = w.div_ceil(8);
    let pz = if flat_out.is_some() { 0.0 } else { 0.01 };

    for py in 0..h {
        let row_off = py * row_stride;
        if row_off >= packed_vram.len() {
            break;
        }
        let y0 = oy - (py as f64) * cell_h;
        let y1 = y0 + dot_h;
        for px in 0..w {
            let b_idx = row_off + (px >> 3);
            if b_idx >= packed_vram.len() {
                break;
            }
            let mask = 0x80u8 >> (px & 7);
            if (packed_vram[b_idx] & mask) != 0 {
                let x0 = ox + (px as f64) * cell_w;
                let x1 = x0 + dot_w;
                emit_stage_quad(
                    col3d,
                    flat_out.as_deref_mut(),
                    Vec3::new(x0, y0, pz),
                    Vec3::new(x1, y0, pz),
                    Vec3::new(x1, y1, pz),
                    Vec3::new(x0, y1, pz),
                    Vec3::Z,
                    pixel_col,
                    true,
                    LAYER_SCENE_SOLID,
                    0.02,
                    false,
                    mode,
                    eye,
                );
            }
        }
    }
}

/// Pure-vector WebGL2 preview of Class 0 `BrailleTtyBackend` (`80x24` UTF-8 Braille `U+2800..U+28FF`).
#[allow(clippy::too_many_arguments)]
pub fn tessellate_braille_tty_preview(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    braille_utf8: &[u8],
    cols: usize,
    rows: usize,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let c_max = cols.max(1);
    let r_max = rows.max(1);
    let stage_w = 3.92;
    let stage_h = 2.36;
    let term_bg = [0.006f32, 0.018, 0.012, 1.0];
    let term_bd = Some([0.10f32, 0.72, 0.36, 1.0]);
    let dot_col = [0.16f32, 0.96, 0.44, 1.0];

    emit_stage_box(
        col3d,
        flat_out.as_deref_mut(),
        0.0,
        0.0,
        -0.06,
        stage_w + 0.22,
        stage_h + 0.22,
        0.08,
        term_bg,
        term_bd,
        true,
        0.0,
        mode,
        eye,
    );

    let cell_w = stage_w / c_max as f64;
    let cell_h = stage_h / r_max as f64;
    let sub_w = cell_w * 0.40;
    let sub_h = cell_h * 0.20;
    let ox = -stage_w * 0.5;
    let oy = stage_h * 0.5;
    let pz = if flat_out.is_some() { 0.0 } else { 0.01 };

    const DOT_BITS: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

    if let Ok(text) = core::str::from_utf8(braille_utf8) {
        for (ry, line) in text.split('\n').take(r_max).enumerate() {
            for (cx, ch) in line.chars().take(c_max).enumerate() {
                let code = ch as u32;
                let bits = if (0x2800..=0x28FF).contains(&code) {
                    (code - 0x2800) as u8
                } else if ch != ' ' {
                    0xFF
                } else {
                    0
                };
                if bits == 0 {
                    continue;
                }
                let base_x = ox + (cx as f64) * cell_w;
                let base_y = oy - (ry as f64) * cell_h;
                for (dy, row_bits) in DOT_BITS.iter().enumerate() {
                    for (dx, &bit) in row_bits.iter().enumerate() {
                        if (bits & bit) != 0 {
                            let x0 = base_x + (dx as f64) * (cell_w * 0.48) + cell_w * 0.06;
                            let x1 = x0 + sub_w;
                            let y1 = base_y - (dy as f64) * (cell_h * 0.24) - cell_h * 0.03;
                            let y0 = y1 - sub_h;
                            emit_stage_quad(
                                col3d,
                                flat_out.as_deref_mut(),
                                Vec3::new(x0, y0, pz),
                                Vec3::new(x1, y0, pz),
                                Vec3::new(x1, y1, pz),
                                Vec3::new(x0, y1, pz),
                                Vec3::Z,
                                dot_col,
                                true,
                                LAYER_SCENE_SOLID,
                                0.02,
                                false,
                                mode,
                                eye,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Pure-vector WebGL2 preview of Class 2 `PlotterHpglBackend` (FTB hidden-line-clipped strokes).
#[allow(clippy::too_many_arguments)]
pub fn tessellate_plotter_hpgl_preview(
    col3d: &mut Scene3DTessellator,
    mut flat_out: Option<&mut TriBuffer>,
    segments: &[(Vec2, Vec2)],
    vp_w: f64,
    vp_h: f64,
    mode: TessRenderMode,
    eye: Vec3,
) {
    let w = vp_w.max(1.0);
    let h = vp_h.max(1.0);
    let stage_w = 3.84;
    let stage_h = (stage_w * (h / w)).clamp(1.2, 2.5);
    let paper_bg = [0.95f32, 0.94, 0.90, 1.0];
    let paper_bd = Some([0.16f32, 0.26, 0.48, 1.0]);
    let pen_col = [0.06f32, 0.16, 0.58, 1.0];

    emit_stage_box(
        col3d,
        flat_out.as_deref_mut(),
        0.0,
        0.0,
        -0.06,
        stage_w + 0.18,
        stage_h + 0.18,
        0.06,
        paper_bg,
        paper_bd,
        true,
        0.0,
        mode,
        eye,
    );

    let sx = stage_w / w;
    let sy = stage_h / h;
    let pz = if flat_out.is_some() { 0.0 } else { 0.01 };
    let hw = 0.008;

    for &(a, b) in segments {
        let ax = (a.x - w * 0.5) * sx;
        let ay = (h * 0.5 - a.y) * sy;
        let bx = (b.x - w * 0.5) * sx;
        let by = (h * 0.5 - b.y) * sy;
        let dx = bx - ax;
        let dy = by - ay;
        let len = sqrt_f64(dx * dx + dy * dy);
        if len < 1.0e-5 {
            continue;
        }
        let nx = (-dy / len) * hw;
        let ny = (dx / len) * hw;
        emit_stage_quad(
            col3d,
            flat_out.as_deref_mut(),
            Vec3::new(ax + nx, ay + ny, pz),
            Vec3::new(bx + nx, by + ny, pz),
            Vec3::new(bx - nx, by - ny, pz),
            Vec3::new(ax - nx, ay - ny, pz),
            Vec3::Z,
            pen_col,
            true,
            LAYER_GLYPH,
            0.02,
            false,
            mode,
            eye,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode2_hole_bridging_triangulation_preserves_holes_for_all_holed_glyphs() {
        // Test real vux-font Mode 2 closed glyphs including native hole glyphs ('O') and synthesized holes ('0','8','B','A').
        for ch in ['O', 'E', 'H', 'L', 'T', 'V', 'A', '8', '0', 'B'] {
            let (idx, _, _) = lookup_glyph_mode1(ch as u32);
            let contours = build_mode2_contours(idx, 600);
            assert!(!contours.is_empty(), "glyph '{}' must emit Mode 2 contours", ch);
            let rings: Vec<Vec<Vec2>> = contours
                .iter()
                .map(|c| flatten_mode2_contour(&c.curves, 4))
                .filter(|r| r.len() >= 3)
                .collect();
            let tris = triangulate_closed_contours_2d(&rings);
            assert!(!tris.is_empty(), "glyph '{}' triangulation must be non-empty", ch);
            let mut total_area = 0.0;
            for [a, b, c] in &tris {
                let a2 = cross_2d(*a, *b, *c);
                assert!(a2 > 0.0, "glyph '{}' produced inverted/degenerate triangle", ch);
                total_area += 0.5 * a2;
            }
            let expected_area: f64 = rings.iter().map(|r| signed_area_2d(r)).sum();
            assert!(
                abs_f64(total_area - expected_area) <= 1.0e-5,
                "glyph '{}' triangulated area {:.6} != contour net area {:.6}",
                ch,
                total_area,
                expected_area
            );
            // Explicitly verify the center of native 'O' hole is NOT covered by any triangle!
            if ch == 'O' {
                let mut cx = 0.0;
                let mut cy = 0.0;
                let hole = rings.iter().find(|r| signed_area_2d(r) < 0.0).expect("O has CW hole");
                for p in hole {
                    cx += p.x;
                    cy += p.y;
                }
                let hole_center = Vec2::new(cx / hole.len() as f64, cy / hole.len() as f64);
                for [a, b, c] in &tris {
                    assert!(
                        !point_in_tri_2d(hole_center, *a, *b, *c),
                        "O hole center was erroneously covered by a triangle!"
                    );
                }
            }
        }
    }

    #[test]
    fn vertex_stride_and_xray_backface_invariants_hold() {
        let eye = Vec3::new(0.0, 0.0, 5.0);
        let mut solid_col = Scene3DTessellator::with_capacity(512);
        let mut xray_col = Scene3DTessellator::with_capacity(512);
        let col = oklch_deg_to_lin_f32(0.7, 0.14, 220.0, 1.0);
        tessellate_sphere(&mut solid_col, Vec3::ZERO, 1.0, 16, 10, col, true, TessRenderMode::SolidVector, eye);
        tessellate_sphere(&mut xray_col, Vec3::ZERO, 1.0, 16, 10, col, true, TessRenderMode::XRayWire, eye);

        let mut buf_s = TriBuffer::with_capacity_tris(512);
        let mut buf_x = TriBuffer::with_capacity_tris(512);
        solid_col.flush_back_to_front(&mut buf_s);
        xray_col.flush_back_to_front(&mut buf_x);

        assert_eq!(buf_s.data.len(), (buf_s.tri_count as usize) * 3 * VERTEX_STRIDE_F32);
        assert_eq!(buf_x.data.len(), (buf_x.tri_count as usize) * 3 * VERTEX_STRIDE_F32);
        assert!(
            buf_x.tri_count > buf_s.tri_count,
            "XRayWire ({}) must retain back-facing triangles culled in SolidVector ({})",
            buf_x.tri_count,
            buf_s.tri_count
        );
        assert!(buf_s.data.iter().all(|v| v.is_finite()));
        assert!(buf_x.data.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn vux_font_ui_text_emits_finite_glyph_triangles() {
        let mut ui = TriBuffer::with_capacity_tris(512);
        let w = emit_vux_font_text_2d(&mut ui, "VECTORUX 3D // Z-BUF: 0 B ∞ λ", 16.0, 20.0, 12.0, 1.5, [1.0; 4]);
        assert!(w > 80.0, "text width should be positive, got {}", w);
        assert!(ui.glyph_tris > 40, "expected glyph triangles, got {}", ui.glyph_tris);
        assert_eq!(ui.tri_count, ui.glyph_tris);
        assert!(ui.data.iter().all(|v| v.is_finite()));
    }
}
