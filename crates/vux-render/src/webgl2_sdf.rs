//! Backend 7 (Class 3): WebGL2 GLSL 300 es Analytical SDF & Lengyel/Slug Banded Vector
//! Shader Runtime with CPU `f64 -> f32` Camera-Relative Origin Rebasing (`VUX-SPEC-03` §3.5.2).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - Eliminates FP32 jitter at `1000x` zoom & `75 deg` tilt by subtracting `camera.eye` in
//!   exact IEEE-754 `f64` (`p_rel_f64 = p_world - camera.eye`) strictly BEFORE casting to `f32`.
//! - Stores ALL primitive, glyph, and Lengyel/Slug curve/band/index pools in WebGL2 `RGBA32F`
//!   data textures (`u_prim_tex`, `u_glyph_tex`, `u_slug_curve_tex`, `u_slug_band_tex`) accessed
//!   via `texelFetch`, keeping fragment uniform vectors strictly at `13` (`<< 224` WebGL2 spec
//!   minimum and `<< 1,024` ANGLE D3D11 cap) and lifting all fixed 128-prim / 64-glyph array caps
//!   (`DEF-RT-01`, `DEF-RT-02`, `DEF-RT-08`).
//! - Evaluates full 3D per-primitive & per-glyph inverse 3x3 orientation/scale transforms, exact
//!   analytical thin-panel plane intersections, hoisted ray differentials (zero `fwidth` inside
//!   divergent branches), and exact horizontal+vertical Lengyel/Slug quadratic root handling
//!   (`tRoot2 = tRoot1` on linear fallback, `DEF-RT-03`).
//! - ZERO `fillText`, ZERO raster texture atlases, passes `audit_js_banlist` with `0` violations.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use vux_bsp::BspTraverseOrder;
#[cfg(feature = "font-mode2")]
use vux_font::pack_slug_bands_f32;
#[cfg(not(feature = "font-mode2"))]
use vux_font::{StrokeSegmentF64, for_each_stroke_f64};
use vux_math::{
    DisplayClass, LinearRgba, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive, Transform3D,
    Vec2, Vec3, VuxError, abs_f64, oklch_to_linear_srgb_clamped, require_finite, sqrt_f64, tan_f64,
};

use crate::backend::{
    BackendId, CameraRig, DisplayBackend, RenderInput, RenderOutput, collect_bsp_order,
    eval_paint_style, push_f64_fixed, validate_render_input_finite,
};
use crate::canvas2d_js::audit_js_banlist;

/// Canonical WebGL2 `#version 300 es` full-screen analytical ray-generation vertex shader.
pub const WEBGL2_VERTEX_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;

out vec2 v_uv;
out vec2 v_ndc;

void main() {
  // Full-screen single triangle driven purely by gl_VertexID (zero VBO required).
  vec2 pos = vec2(
    float((gl_VertexID & 1) << 2) - 1.0,
    float((gl_VertexID & 2) << 1) - 1.0
  );
  v_ndc = pos;
  v_uv = pos * 0.5 + 0.5;
  gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

/// Canonical WebGL2 `#version 300 es` analytical 3D SDF & Lengyel/Slug banded quadratic Bézier
/// fragment shader executing Tier 2 BSP Back-to-Front OIT with zero hardware Z-buffer.
///
/// Uses 4 `RGBA32F` data textures (`u_prim_tex`, `u_glyph_tex`, `u_slug_curve_tex`,
/// `u_slug_band_tex`) and strictly `13` default-block uniform vectors (`<< 224` GLES 3.0 minimum).
pub const WEBGL2_FRAGMENT_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

in vec2 v_uv;
in vec2 v_ndc;

uniform vec3 u_cam_right;
uniform vec3 u_cam_up;
uniform vec3 u_cam_forward;
uniform vec4 u_cam_proj;   // (half_w, half_h, ortho_w, ortho_h)
uniform vec4 u_cam_meta;   // (z_near, z_far, orthographic_flag, viewport_w)
uniform vec4 u_bg_color;

uniform int u_prim_count;
uniform int u_glyph_count;
uniform int u_band_header_count;

// RGBA32F data textures packed at fixed width 512 (texelFetch, NEAREST, ZERO extensions needed).
uniform sampler2D u_prim_tex;       // 8 texels/prim: hdr, ctr, ext, fill, stroke, inv0, inv1, inv2
uniform sampler2D u_glyph_tex;      // 8 texels/glyph: origin, meta, bbox, color, inv0, inv1, inv2, pad
uniform sampler2D u_slug_curve_tex; // 2 texels/curve: (p0.xy, p1.xy), (p2.xy, 0, 0)
uniform sampler2D u_slug_band_tex;  // [0..H): band headers; [H..): curve indices packed 4/texel

out vec4 fragColor;

vec4 fetchTexel(sampler2D tex, int idx) {
  return texelFetch(tex, ivec2(idx & 511, idx >> 9), 0);
}

int fetchSlugIndex(int idxSlot) {
  vec4 pack = fetchTexel(u_slug_band_tex, u_band_header_count + (idxSlot >> 2));
  int lane = idxSlot & 3;
  float v = (lane == 0) ? pack.x : ((lane == 1) ? pack.y : ((lane == 2) ? pack.z : pack.w));
  return int(v + 0.5);
}

vec3 mulPrimInv(int base, vec3 v) {
  vec3 r0 = fetchTexel(u_prim_tex, base + 5).xyz;
  vec3 r1 = fetchTexel(u_prim_tex, base + 6).xyz;
  vec3 r2 = fetchTexel(u_prim_tex, base + 7).xyz;
  return vec3(dot(r0, v), dot(r1, v), dot(r2, v));
}

vec3 mulPrimInvT(int base, vec3 n) {
  vec3 r0 = fetchTexel(u_prim_tex, base + 5).xyz;
  vec3 r1 = fetchTexel(u_prim_tex, base + 6).xyz;
  vec3 r2 = fetchTexel(u_prim_tex, base + 7).xyz;
  return r0 * n.x + r1 * n.y + r2 * n.z;
}

vec3 mulGlyphInv(int gBase, vec3 v) {
  vec3 r0 = fetchTexel(u_glyph_tex, gBase + 4).xyz;
  vec3 r1 = fetchTexel(u_glyph_tex, gBase + 5).xyz;
  vec3 r2 = fetchTexel(u_glyph_tex, gBase + 6).xyz;
  return vec3(dot(r0, v), dot(r1, v), dot(r2, v));
}

float sdSphere(vec3 p, float r) {
  return length(p) - r;
}

float sdRoundedRect2D(vec2 p, vec2 b, float r) {
  vec2 q = abs(p) - (b - vec2(r));
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float sdRoundedBox(vec3 p, vec3 b, float r) {
  vec3 q = abs(p) - (b - vec3(r));
  return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0) - r;
}

float sdExtrudedRoundedRect(vec3 p, vec2 b, float r, float hz, float bev) {
  float d2 = sdRoundedRect2D(p.xy, b, r);
  vec2 w = vec2(d2 + bev, abs(p.z) - (hz - bev));
  return min(max(w.x, w.y), 0.0) + length(max(w, 0.0)) - bev;
}

float sdCapsule(vec3 p, vec3 a, vec3 b, float r) {
  vec3 pa = p - a;
  vec3 ba = b - a;
  float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-12), 0.0, 1.0);
  return length(pa - ba * h) - r;
}

float sdTorus(vec3 p, float majorR, float minorR) {
  vec2 q = vec2(length(p.xy) - majorR, p.z);
  return length(q) - minorR;
}

float evalPrimSdf(int base, vec3 p) {
  vec4 hdr = fetchTexel(u_prim_tex, base);
  int kind = int(hdr.x + 0.5);
  float sdfScale = max(hdr.w, 1e-5);
  vec4 c = fetchTexel(u_prim_tex, base + 1);
  vec4 e = fetchTexel(u_prim_tex, base + 2);
  vec3 lp = mulPrimInv(base, p - c.xyz);
  float dLocal;
  if (kind == 1) {
    dLocal = sdSphere(lp, max(c.w, 1e-5));
  } else if (kind == 2) {
    dLocal = sdRoundedBox(lp, max(e.xyz, vec3(1e-5)), clamp(e.w, 0.0, min(e.x, min(e.y, e.z))));
  } else if (kind == 3) {
    float hz = max(e.z, 1e-4);
    float cr = clamp(c.w, 0.0, min(e.x, e.y));
    float bv = clamp(e.w, 0.0, min(hz, cr));
    dLocal = sdExtrudedRoundedRect(lp, max(e.xy, vec2(1e-5)), cr, hz, bv);
  } else if (kind == 4) {
    dLocal = sdCapsule(lp, -e.xyz, e.xyz, max(c.w, 1e-5));
  } else if (kind == 5) {
    dLocal = sdTorus(lp, max(e.x, 1e-4), max(e.y, 1e-5));
  } else {
    dLocal = sdRoundedBox(lp, max(e.xyz, vec3(1e-4)), 0.0);
  }
  return dLocal * sdfScale;
}

vec3 calcPrimNormal(int base, vec3 p, float h) {
  vec3 g = vec3(
    evalPrimSdf(base, p + vec3(h, 0.0, 0.0)) - evalPrimSdf(base, p - vec3(h, 0.0, 0.0)),
    evalPrimSdf(base, p + vec3(0.0, h, 0.0)) - evalPrimSdf(base, p - vec3(0.0, h, 0.0)),
    evalPrimSdf(base, p + vec3(0.0, 0.0, h)) - evalPrimSdf(base, p - vec3(0.0, 0.0, h))
  );
  float len = length(g);
  return (len > 1e-6) ? (g / len) : vec3(0.0, 0.0, 1.0);
}

// Public-domain Lengyel/Slug banded quadratic Bezier ray-winding glyph evaluator
// (both horizontal + vertical bands, exact linear root fallback tRoot2 = tRoot1).
float evalSlugGlyphCoverage(int gBase, vec2 em, vec2 pxPerEm) {
  vec4 bbox = fetchTexel(u_glyph_tex, gBase + 2);
  vec2 pxScale = max(pxPerEm, vec2(1.0));
  vec2 margin = max(vec2(0.05), 1.5 / pxScale);
  if (em.x < bbox.x - margin.x || em.x > bbox.z + margin.x || em.y < bbox.y - margin.y || em.y > bbox.w + margin.y) {
    return 0.0;
  }
  vec4 meta = fetchTexel(u_glyph_tex, gBase + 1);
  int curveBase = int(meta.x + 0.5);
  int bandBase = int(meta.y + 0.5);
  int indexBase = int(meta.z + 0.5);

  float spanX = max(bbox.z - bbox.x, 1e-5);
  float spanY = max(bbox.w - bbox.y, 1e-5);

  // Horizontal band (+X ray)
  int hBand = clamp(int(floor(((em.y - bbox.y) / spanY) * 8.0)), 0, 7);
  vec4 bh = fetchTexel(u_slug_band_tex, bandBase + hBand);
  int hOff = int(bh.x + 0.5);
  int hCnt = int(bh.y + 0.5);
  float xcov = 0.0;
  float xwgt = 0.0;

  for (int i = 0; i < hCnt; ++i) {
    int cIdx = fetchSlugIndex(indexBase + hOff + i);
    int tIdx = curveBase + cIdx * 2;
    vec4 t0 = fetchTexel(u_slug_curve_tex, tIdx);
    vec4 t1 = fetchTexel(u_slug_curve_tex, tIdx + 1);
    vec2 p0 = t0.xy - em;
    vec2 p1 = t0.zw - em;
    vec2 p2 = t1.xy - em;

    // Early-exit: horizontal band curves are sorted strictly descending by max_x.
    if (max(p0.x, max(p1.x, p2.x)) * pxScale.x < -0.5) {
      break;
    }

    uint code = ((p0.y > 0.0) ? 2u : 0u) + ((p1.y > 0.0) ? 4u : 0u) + ((p2.y > 0.0) ? 8u : 0u);
    if (code == 0u || code == 14u) continue;

    vec2 a = p0 - 2.0 * p1 + p2;
    vec2 b = p0 - p1;
    float tRoot1;
    float tRoot2;
    if (abs(a.y) > 1e-6) {
      float ra = 1.0 / a.y;
      float d = sqrt(max(b.y * b.y - a.y * p0.y, 0.0));
      tRoot1 = (b.y - d) * ra;
      tRoot2 = (b.y + d) * ra;
    } else if (abs(b.y) > 1e-6) {
      tRoot1 = p0.y / (2.0 * b.y);
      tRoot2 = tRoot1;
    } else {
      tRoot1 = -1.0;
      tRoot2 = -1.0;
    }

    if ((code == 2u || code == 6u || code == 4u || code == 10u) && tRoot1 >= -1e-4 && tRoot1 <= 1.0 + 1e-4) {
      float tr = clamp(tRoot1, 0.0, 1.0);
      float x1 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      xcov += clamp(x1 * pxScale.x + 0.5, 0.0, 1.0);
      xwgt = max(xwgt, clamp(1.0 - abs(x1) * pxScale.x * 2.0, 0.0, 1.0));
    }
    if ((code == 8u || code == 12u || code == 4u || code == 10u) && tRoot2 >= -1e-4 && tRoot2 <= 1.0 + 1e-4) {
      float tr = clamp(tRoot2, 0.0, 1.0);
      float x2 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      xcov -= clamp(x2 * pxScale.x + 0.5, 0.0, 1.0);
      xwgt = max(xwgt, clamp(1.0 - abs(x2) * pxScale.x * 2.0, 0.0, 1.0));
    }
  }

  // Vertical band (+Y ray, swapping x <-> y and flipping winding signs to match xcov)
  int vBand = clamp(int(floor(((em.x - bbox.x) / spanX) * 8.0)), 0, 7);
  vec4 bv = fetchTexel(u_slug_band_tex, bandBase + 8 + vBand);
  int vOff = int(bv.x + 0.5);
  int vCnt = int(bv.y + 0.5);
  float ycov = 0.0;
  float ywgt = 0.0;

  for (int i = 0; i < vCnt; ++i) {
    int cIdx = fetchSlugIndex(indexBase + vOff + i);
    int tIdx = curveBase + cIdx * 2;
    vec4 t0 = fetchTexel(u_slug_curve_tex, tIdx);
    vec4 t1 = fetchTexel(u_slug_curve_tex, tIdx + 1);
    vec2 p0 = (t0.xy - em).yx;
    vec2 p1 = (t0.zw - em).yx;
    vec2 p2 = (t1.xy - em).yx;

    // Early-exit: vertical band curves are sorted strictly descending by max_y (now .x).
    if (max(p0.x, max(p1.x, p2.x)) * pxScale.y < -0.5) {
      break;
    }

    uint code = ((p0.y > 0.0) ? 2u : 0u) + ((p1.y > 0.0) ? 4u : 0u) + ((p2.y > 0.0) ? 8u : 0u);
    if (code == 0u || code == 14u) continue;

    vec2 a = p0 - 2.0 * p1 + p2;
    vec2 b = p0 - p1;
    float tRoot1;
    float tRoot2;
    if (abs(a.y) > 1e-6) {
      float ra = 1.0 / a.y;
      float d = sqrt(max(b.y * b.y - a.y * p0.y, 0.0));
      tRoot1 = (b.y - d) * ra;
      tRoot2 = (b.y + d) * ra;
    } else if (abs(b.y) > 1e-6) {
      tRoot1 = p0.y / (2.0 * b.y);
      tRoot2 = tRoot1;
    } else {
      tRoot1 = -1.0;
      tRoot2 = -1.0;
    }

    if ((code == 2u || code == 6u || code == 4u || code == 10u) && tRoot1 >= -1e-4 && tRoot1 <= 1.0 + 1e-4) {
      float tr = clamp(tRoot1, 0.0, 1.0);
      float y1 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      ycov -= clamp(y1 * pxScale.y + 0.5, 0.0, 1.0);
      ywgt = max(ywgt, clamp(1.0 - abs(y1) * pxScale.y * 2.0, 0.0, 1.0));
    }
    if ((code == 8u || code == 12u || code == 4u || code == 10u) && tRoot2 >= -1e-4 && tRoot2 <= 1.0 + 1e-4) {
      float tr = clamp(tRoot2, 0.0, 1.0);
      float y2 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      ycov += clamp(y2 * pxScale.y + 0.5, 0.0, 1.0);
      ywgt = max(ywgt, clamp(1.0 - abs(y2) * pxScale.y * 2.0, 0.0, 1.0));
    }
  }

  float cov = max(
    abs(xcov * xwgt + ycov * ywgt) / max(xwgt + ywgt, 1.0 / 65536.0),
    min(abs(xcov), abs(ycov))
  );
  return clamp(cov, 0.0, 1.0);
}

vec4 blendOver(vec4 dst, vec4 src, float cov) {
  float sa = clamp(src.a * cov, 0.0, 1.0);
  if (sa <= 0.0) return dst;
  float inv = 1.0 - sa;
  float outA = clamp(sa + dst.a * inv, 0.0, 1.0);
  if (outA <= 1e-6) return vec4(0.0);
  vec3 outRgb = (src.rgb * sa + dst.rgb * (dst.a * inv)) / outA;
  return vec4(clamp(outRgb, 0.0, 1.0), outA);
}

// Analytical Beer-Lambert / C1 smoothstep SDF edge feathering (CONTRA-04).
float sdfFeatherCov(float dWorld, float deltaD, float feather) {
  if (feather <= 1e-6) {
    return clamp(0.5 - dWorld / max(deltaD, 1e-6), 0.0, 1.0);
  }
  float effW = length(vec2(max(deltaD, 1e-6), feather));
  float u = clamp(0.5 - dWorld / (2.0 * effW), 0.0, 1.0);
  return u * u * (3.0 - 2.0 * u);
}

vec3 linearToSrgb(vec3 c) {
  vec3 cl = clamp(c, 0.0, 1.0);
  vec3 lo = cl * 12.92;
  vec3 hi = 1.055 * pow(cl, vec3(1.0 / 2.4)) - 0.055;
  return mix(hi, lo, step(cl, vec3(0.0031308)));
}

void main() {
  // Camera sits at exact camera-relative rebased origin vec3(0.0) (zero FP32 jitter at 1000x zoom!).
  bool ortho = u_cam_meta.z > 0.5;
  vec3 ro = ortho ? (u_cam_right * (v_ndc.x * u_cam_proj.z) + u_cam_up * (v_ndc.y * u_cam_proj.w)) : vec3(0.0);
  vec3 rd = ortho ? u_cam_forward : normalize(u_cam_right * (v_ndc.x * u_cam_proj.x) + u_cam_up * (v_ndc.y * u_cam_proj.y) + u_cam_forward);

  // Hoist screen-space ray differentials in 100% uniform control flow (zero fwidth inside loops!).
  vec3 roDx = dFdx(ro);
  vec3 roDy = dFdy(ro);
  vec3 rdDx = dFdx(rd);
  vec3 rdDy = dFdy(rd);

  vec3 lightDir = normalize(vec3(0.42, 0.68, 0.60));
  vec4 color = u_bg_color;
  float zNear = max(u_cam_meta.x, 1e-4);
  float zFar = max(u_cam_meta.y, zNear + 1.0);

  // Back-to-Front Tier 2 BSP order-independent compositing (0 B Z-buffer, arbitrary primitive count).
  for (int i = 0; i < u_prim_count; ++i) {
    int base = i * 8;
    vec4 hdr = fetchTexel(u_prim_tex, base);
    int kind = int(hdr.x + 0.5);
    vec4 fillCol = fetchTexel(u_prim_tex, base + 3);
    float sdfFeather = max(fetchTexel(u_prim_tex, base + 5).w, 0.0);

    // Exact analytical local-plane intersection for thin QuadPanel & 2D panels (kind == 7).
    if (kind == 7) {
      vec4 c = fetchTexel(u_prim_tex, base + 1);
      vec4 e = fetchTexel(u_prim_tex, base + 2);
      vec3 lro = mulPrimInv(base, ro - c.xyz);
      vec3 lrd = mulPrimInv(base, rd);
      if (abs(lrd.z) > 1e-6) {
        float t = -lro.z / lrd.z;
        if (t >= (ortho ? 0.0 : zNear) && t <= zFar) {
          vec3 lp = lro + lrd * t;
          vec3 wp = ro + rd * t;
          float d2 = sdRoundedRect2D(lp.xy, max(e.xy, vec2(1e-5)), clamp(c.w, 0.0, min(e.x, e.y)));
          float depth = max(dot(wp, u_cam_forward), zNear);
          float deltaD = (2.0 * depth * (ortho ? u_cam_proj.z / max(depth, 1e-4) : u_cam_proj.x)) / max(u_cam_meta.w, 1.0);
          float dWorld = d2 * max(hdr.w, 1e-5);
          float cov = sdfFeatherCov(dWorld, deltaD, sdfFeather);
          if (cov > 0.0) {
            vec3 n = normalize(mulPrimInvT(base, vec3(0.0, 0.0, 1.0)));
            if (dot(n, -rd) < 0.0) n = -n;
            float factor = 0.80 + 0.20 * max(dot(n, lightDir), 0.0);
            vec3 lit = clamp(fillCol.rgb * factor, 0.0, 1.0);
            color = blendOver(color, vec4(lit, fillCol.a), cov);
          }
        }
      }
      continue;
    }

    float t = zNear;
    float minD = 1e9;
    vec3 bestP = ro + rd * t;
    bool hit = false;
    for (int stepIdx = 0; stepIdx < 64; ++stepIdx) {
      if (t > zFar) break;
      vec3 p = ro + rd * t;
      float d = evalPrimSdf(base, p);
      if (d < minD) { minD = d; bestP = p; }
      float stepEps = clamp((t * u_cam_proj.x / max(u_cam_meta.w, 1.0)) * 0.05, 1e-6, 1e-3);
      if (d < stepEps) { hit = true; bestP = p; break; }
      t += max(d, stepEps);
    }
    float depth = max(dot(bestP, u_cam_forward), zNear);
    float deltaD = (2.0 * (ortho ? u_cam_proj.z : depth * u_cam_proj.x)) / max(u_cam_meta.w, 1.0);
    float cov;
    if (hit) {
      cov = 1.0;
    } else if (sdfFeather > 1e-6) {
      float effW = length(vec2(max(deltaD, 1e-6), sdfFeather));
      float u = clamp(1.0 - minD / effW, 0.0, 1.0);
      cov = u * u * (3.0 - 2.0 * u);
    } else {
      cov = clamp(0.5 - minD / max(deltaD, 1e-6), 0.0, 1.0);
    }
    if (cov > 0.0) {
      vec3 n = calcPrimNormal(base, bestP, clamp(deltaD * 0.25, 1e-6, 1e-2));
      if (dot(n, -rd) < 0.0) n = -n;
      float diff = 0.34 + 0.66 * max(dot(n, lightDir), 0.0);
      vec3 lit = clamp(fillCol.rgb * diff, 0.0, 1.0);
      color = blendOver(color, vec4(lit, fillCol.a), cov);
    }
  }

  // Analytical Lengyel/Slug banded vector glyphs in arbitrary 3D plane orientations (ZERO raster atlas!).
  for (int g = 0; g < u_glyph_count; ++g) {
    int gBase = g * 8;
    vec4 go = fetchTexel(u_glyph_tex, gBase);
    vec3 lro = mulGlyphInv(gBase, ro - go.xyz);
    vec3 lrd = mulGlyphInv(gBase, rd);
    if (abs(lrd.z) < 1e-6) continue;
    float t = -lro.z / lrd.z;
    if (t <= 0.0) continue;
    vec3 lp = lro + lrd * t;
    float invS = 1.0 / max(go.w, 1e-5);
    vec4 meta = fetchTexel(u_glyph_tex, gBase + 1);
    float slant = meta.w;
    vec2 em = vec2((lp.x - slant * lp.y) * invS, lp.y * invS);

    vec3 lroX = lro + mulGlyphInv(gBase, roDx);
    vec3 lrdX = lrd + mulGlyphInv(gBase, rdDx);
    float tX = (abs(lrdX.z) > 1e-6) ? (-lroX.z / lrdX.z) : t;
    vec2 lpX = (lroX + lrdX * tX).xy;
    vec2 emX = vec2((lpX.x - slant * lpX.y) * invS, lpX.y * invS);

    vec3 lroY = lro + mulGlyphInv(gBase, roDy);
    vec3 lrdY = lrd + mulGlyphInv(gBase, rdDy);
    float tY = (abs(lrdY.z) > 1e-6) ? (-lroY.z / lrdY.z) : t;
    vec2 lpY = (lroY + lrdY * tY).xy;
    vec2 emY = vec2((lpY.x - slant * lpY.y) * invS, lpY.y * invS);

    vec2 fw = max(abs(emX - em) + abs(emY - em), vec2(1e-5));
    float cov = evalSlugGlyphCoverage(gBase, em, 1.0 / fw);
    if (cov > 0.0) {
      vec4 gCol = fetchTexel(u_glyph_tex, gBase + 3);
      color = blendOver(color, gCol, cov);
    }
  }

  fragColor = vec4(linearToSrgb(color.rgb), color.a);
}
"#;

/// Canonical WebGL2 `#version 300 es` camera-relative EWA Gaussian Splat vertex shader
/// (`RGBA32F` data texture + `texelFetch`, `DEPTH_BITS = 0`, zero VBO via `gl_VertexID`).
#[cfg(feature = "splat")]
pub const WEBGL2_SPLAT_VERTEX_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

uniform vec3 u_cam_right;
uniform vec3 u_cam_up;
uniform vec3 u_cam_forward;
uniform vec4 u_cam_proj;   // (half_w, half_h, ortho_w, ortho_h)
uniform vec4 u_cam_meta;   // (z_near, z_far, orthographic_flag, viewport_w)
uniform vec2 u_viewport;   // (width, height)
uniform int u_splat_count;
uniform sampler2D u_splat_tex; // 4 RGBA32F texels/splat: (ctr_rel,alpha), (scale,is2d), (quat_or_conic), (rgba)

out vec2 v_delta_px;
out vec3 v_inv_cov;
out vec4 v_color;
out float v_opacity;

vec4 fetchSplatTexel(int idx) {
  return texelFetch(u_splat_tex, ivec2(idx & 511, idx >> 9), 0);
}

mat3 quatToMat3(vec4 q) {
  float n = max(length(q), 1e-12);
  vec4 u = q / n;
  float w = u.x, x = u.y, y = u.z, z = u.w;
  float xx = x * x, yy = y * y, zz = z * z;
  float xy = x * y, xz = x * z, yz = y * z;
  float wx = w * x, wy = w * y, wz = w * z;
  return mat3(
    vec3(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
    vec3(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
    vec3(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy))
  );
}

void main() {
  int splatIdx = gl_VertexID / 6;
  int cornerIdx = gl_VertexID % 6;
  if (splatIdx >= u_splat_count) {
    gl_Position = vec4(-2.0, -2.0, 0.0, 1.0);
    v_delta_px = vec2(0.0);
    v_inv_cov = vec3(1.0, 0.0, 1.0);
    v_color = vec4(0.0);
    v_opacity = 0.0;
    return;
  }

  int base = splatIdx * 4;
  vec4 t0 = fetchSplatTexel(base);
  vec4 t1 = fetchSplatTexel(base + 1);
  vec4 t2 = fetchSplatTexel(base + 2);
  vec4 t3 = fetchSplatTexel(base + 3);

  vec2 quadOffsets[6] = vec2[6](
    vec2(-1.0, -1.0), vec2( 1.0, -1.0), vec2( 1.0,  1.0),
    vec2(-1.0, -1.0), vec2( 1.0,  1.0), vec2(-1.0,  1.0)
  );
  vec2 corner = quadOffsets[cornerIdx];

  vec2 centerPx;
  vec3 invCov;
  float rad3;

  if (t1.w > 0.5) {
    centerPx = t1.xy;
    invCov = t2.xyz;
    rad3 = max(t2.w, 1.0);
  } else {
    vec3 pRel = t0.xyz;
    float tx = dot(pRel, u_cam_right);
    float ty = dot(pRel, u_cam_up);
    float zd = dot(pRel, u_cam_forward);
    if (u_cam_meta.z < 0.5 && zd < u_cam_meta.x) {
      gl_Position = vec4(-2.0, -2.0, 0.0, 1.0);
      v_delta_px = vec2(0.0);
      v_inv_cov = vec3(1.0, 0.0, 1.0);
      v_color = vec4(0.0);
      v_opacity = 0.0;
      return;
    }

    mat3 R = quatToMat3(t2);
    mat3 M = mat3(R[0] * t1.x, R[1] * t1.y, R[2] * t1.z);
    mat3 SigmaW = M * transpose(M);

    // View rotation rows: right, up, -forward (`-Z` forward convention).
    mat3 W = mat3(
      vec3(u_cam_right.x, u_cam_up.x, -u_cam_forward.x),
      vec3(u_cam_right.y, u_cam_up.y, -u_cam_forward.y),
      vec3(u_cam_right.z, u_cam_up.z, -u_cam_forward.z)
    );

    vec3 jRow0;
    vec3 jRow1;
    vec2 ndcC;
    if (u_cam_meta.z > 0.5) {
      float fx = (0.5 * u_viewport.x) / u_cam_proj.z;
      float fy = (0.5 * u_viewport.y) / u_cam_proj.w;
      ndcC = vec2(tx / u_cam_proj.z, ty / u_cam_proj.w);
      jRow0 = vec3(fx, 0.0, 0.0);
      jRow1 = vec3(0.0, -fy, 0.0);
    } else {
      float fx = (0.5 * u_viewport.x) / u_cam_proj.x;
      float fy = (0.5 * u_viewport.y) / u_cam_proj.y;
      float limX = 1.3 * u_cam_proj.x;
      float limY = 1.3 * u_cam_proj.y;
      float txc = zd * clamp(tx / zd, -limX, limX);
      float tyc = zd * clamp(ty / zd, -limY, limY);
      float invZ = 1.0 / zd;
      float invZ2 = invZ * invZ;
      ndcC = vec2(tx / (zd * u_cam_proj.x), ty / (zd * u_cam_proj.y));
      jRow0 = vec3(fx * invZ, 0.0, fx * txc * invZ2);
      jRow1 = vec3(0.0, -fy * invZ, -fy * tyc * invZ2);
    }
    centerPx = vec2((ndcC.x + 1.0) * 0.5 * u_viewport.x, (1.0 - ndcC.y) * 0.5 * u_viewport.y);

    vec3 tRow0 = jRow0.x * vec3(W[0][0], W[1][0], W[2][0]) + jRow0.z * vec3(W[0][2], W[1][2], W[2][2]);
    vec3 tRow1 = jRow1.y * vec3(W[0][1], W[1][1], W[2][1]) + jRow1.z * vec3(W[0][2], W[1][2], W[2][2]);
    vec3 ts0 = SigmaW * tRow0;
    vec3 ts1 = SigmaW * tRow1;
    float a = dot(tRow0, ts0) + 0.3;
    float b = dot(tRow0, ts1);
    float c = dot(tRow1, ts1) + 0.3;
    float det = max(a * c - b * b, 1e-12);
    invCov = vec3(c, -b, a) / det;
    float halfTr = 0.5 * (a + c);
    float disc = length(vec2(0.5 * (a - c), b));
    rad3 = 3.0 * sqrt(max(halfTr + disc, 0.0));
  }

  vec2 delta = corner * (rad3 + 1.0);
  vec2 pxPos = centerPx + delta;
  vec2 ndcPos = vec2((pxPos.x / u_viewport.x) * 2.0 - 1.0, 1.0 - (pxPos.y / u_viewport.y) * 2.0);
  gl_Position = vec4(ndcPos, 0.0, 1.0);
  v_delta_px = delta;
  v_inv_cov = invCov;
  v_color = t3;
  v_opacity = t0.w;
}
"#;

/// Canonical WebGL2 `#version 300 es` analytical Gaussian splat fragment shader
/// (`DEPTH_BITS = 0`, exact Mahalanobis EWA evaluation + `fwidth`-AA wireframe ring).
#[cfg(feature = "splat")]
pub const WEBGL2_SPLAT_FRAGMENT_SHADER_300_ES: &str = r#"#version 300 es
precision highp float;

in vec2 v_delta_px;
in vec3 v_inv_cov;
in vec4 v_color;
in float v_opacity;

uniform vec2 u_wireframe; // (enabled_flag, k_sigma)

out vec4 fragColor;

float linearToSrgbCh(float x) {
  float c = clamp(x, 0.0, 1.0);
  return (c <= 0.0031308) ? (12.92 * c) : (1.055 * pow(c, 1.0 / 2.4) - 0.055);
}

void main() {
  float q = 0.5 * (
    v_inv_cov.x * v_delta_px.x * v_delta_px.x +
    2.0 * v_inv_cov.y * v_delta_px.x * v_delta_px.y +
    v_inv_cov.z * v_delta_px.y * v_delta_px.y
  );
  if (q > 4.5) {
    discard;
  }
  float g = v_opacity * v_color.a * exp(-max(q, 0.0));
  vec3 rgb = vec3(linearToSrgbCh(v_color.r), linearToSrgbCh(v_color.g), linearToSrgbCh(v_color.b));
  if (u_wireframe.x > 0.5) {
    float targetQ = 0.5 * u_wireframe.y * u_wireframe.y;
    float fw = max(fwidth(q), 1e-4);
    float ring = 1.0 - smoothstep(0.0, fw * 1.5, abs(q - targetQ));
    rgb = mix(rgb, vec3(0.95, 0.97, 1.0), ring * 0.85);
    g = max(g, ring * 0.85);
  }
  fragColor = vec4(rgb, clamp(g, 0.0, 1.0));
}
"#;

/// Output container format for `Webgl2SdfBackend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Webgl2OutputFormat {
    /// Deterministic JSON bundle containing GLSL 300 es shaders + rebased `f32` texture/Slug buffers.
    Json,
    /// Deterministic self-contained ES module bootstrapping WebGL2 with `RGBA32F` data textures.
    JsModule,
}

/// Camera-relative `f64 -> f32` rebased camera descriptor (`eye_rebased == [0, 0, 0]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebasedCameraF32 {
    pub eye_world_f64: [f64; 3],
    pub eye_rebased_f32: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    pub half_w: f32,
    pub half_h: f32,
    pub ortho_w: f32,
    pub ortho_h: f32,
    pub z_near: f32,
    pub z_far: f32,
    pub zoom: f32,
    pub orthographic: bool,
}

/// Camera-relative `f64 -> f32` rebased analytical SDF primitive with full 3D inverse basis
/// (`inv_linear` + exact Lipschitz `sdf_scale`) ready for `RGBA32F` texture upload (`DEF-RT-08`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebasedPrimitiveF32 {
    pub id: u32,
    /// `1` Sphere, `2` RoundedBox, `3` ExtrudedRoundedRect (thick), `4` Capsule, `5` Torus,
    /// `6` Contour/Other Box, `7` Thin Panel (`QuadPanel` / 2D slab analytical plane).
    pub kind: u32,
    pub opaque: bool,
    pub stroke_width: f32,
    /// `(p_world_f64 - camera.eye_f64) as f32` — eliminates FP32 jitter at 1000x zoom!
    pub center_rel: [f32; 3],
    pub param0: f32,
    pub extents: [f32; 3],
    pub bevel_or_radius: f32,
    pub fill_rgba: [f32; 4],
    pub stroke_rgba: [f32; 4],
    /// Row-major 3x3 world-to-local linear transform (`inv(linear)` or panel basis transpose).
    pub inv_linear: [[f32; 3]; 3],
    /// Conservative Lipschitz distance scale (`1.0 / sigma_max(inv_linear)`) preserving exact sphere-tracing.
    pub sdf_scale: f32,
    /// Analytical SDF edge feather / Beer-Lambert blur radius (`CONTRA-04`, world units).
    pub sdf_feather: f32,
}

/// Camera-relative `f64 -> f32` rebased Lengyel/Slug glyph descriptor with 3D plane basis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebasedSlugGlyphF32 {
    pub codepoint: u32,
    pub glyph_idx: u16,
    pub origin_rel: [f32; 3],
    pub scale: f32,
    pub slant_tan: f32,
    pub curve_texel_base: u32,
    pub curve_count: u32,
    pub band_header_base: u32,
    pub band_index_base: u32,
    pub bbox_em: [f32; 4],
    pub color_rgba: [f32; 4],
    /// Row-major 3x3 world-to-run-local linear transform supporting arbitrarily tilted 3D text planes.
    pub inv_linear: [[f32; 3]; 3],
}

/// Complete CPU-rebased WebGL2 scene payload ready for deterministic `RGBA32F` upload.
#[derive(Debug, Clone, PartialEq)]
pub struct RebasedScenePayload {
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub camera: RebasedCameraF32,
    pub background_rgba: [f32; 4],
    pub primitives_btf: Vec<RebasedPrimitiveF32>,
    pub glyphs: Vec<RebasedSlugGlyphF32>,
    pub slug_curve_texels: Vec<[f32; 4]>,
    pub slug_band_headers: Vec<[u32; 4]>,
    pub slug_band_indices: Vec<u32>,
    pub z_buffer_bytes: usize,
    pub max_bsp_depth_visited: u8,
}

/// Class 3 WebGL2 GLSL 300 es Analytical SDF & Lengyel/Slug Banded Vector Backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Webgl2SdfBackend {
    pub format: Webgl2OutputFormat,
    pub decimals: u8,
}

impl Default for Webgl2SdfBackend {
    #[inline]
    fn default() -> Self {
        Self::json()
    }
}

const IDENTITY_MAT3_F64: [[f64; 3]; 3] = [
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
];

/// Extracts upper-left 3x3 row-major matrix from a `Transform3D`.
#[inline]
fn linear_3x3_f64(xf: &Transform3D) -> [[f64; 3]; 3] {
    [
        [xf.m[0][0], xf.m[0][1], xf.m[0][2]],
        [xf.m[1][0], xf.m[1][1], xf.m[1][2]],
        [xf.m[2][0], xf.m[2][1], xf.m[2][2]],
    ]
}

/// Fast-path 3x3 linear inverse metadata eliminating 4x4 Gauss-Jordan and power-iteration `sqrt_f64`
/// for identity, pure-translation, diagonal-scale, orthonormal, and uniform-scale-orthonormal
/// transforms while preserving 100% bit-exact parity and exact `SingularTransform` semantics.
#[derive(Debug, Clone, Copy)]
struct LinearInv3x3 {
    inv: [[f64; 3]; 3],
    /// Exact analytical `sdf_scale_from_inv_linear(inv)` when available without power iteration.
    known_sdf_scale: Option<f32>,
    /// True iff `xf.m` is exact `Transform3D::IDENTITY`.
    is_identity: bool,
    /// True iff `xf` is pure translation (`linear == I`, row 3 == `[0, 0, 0, 1]`).
    is_pure_translation: bool,
}

impl LinearInv3x3 {
    #[inline]
    fn transform_point(&self, xf: &Transform3D, p: Vec3) -> Vec3 {
        if self.is_identity {
            Vec3::new(p.x + 0.0, p.y + 0.0, p.z + 0.0)
        } else if self.is_pure_translation {
            Vec3::new(p.x + xf.m[0][3], p.y + xf.m[1][3], p.z + xf.m[2][3])
        } else {
            xf.transform_point(p)
        }
    }
}

/// Fast-path 3x3 linear inverse of `xf`:
/// 1. Identity / pure translation -> `I`, `sdf_scale = 1.0`.
/// 2. Diagonal scale (zero off-diagonals) -> `diag(1/a00, 1/a11, 1/a22)`, `sdf_scale = 1/max(|d_i|)`.
/// 3. Orthonormal (`R^T R = I`) -> `R^T`, `sdf_scale = 1.0`.
/// 4. Uniform-scale + orthonormal (`A A^T = s^2 I`) -> `(1/s^2) A^T`, `sdf_scale = |s|`.
/// 5. Well-conditioned affine 3x3 -> closed-form adjugate/cofactor inverse.
/// 6. Projective / ill-conditioned / singular -> exact `Transform3D::try_inverse()`.
#[inline]
fn invert_linear_3x3(xf: &Transform3D) -> Result<LinearInv3x3, VuxError> {
    let m = &xf.m;
    let is_affine = m[3][0] == 0.0 && m[3][1] == 0.0 && m[3][2] == 0.0 && m[3][3] == 1.0;
    if is_affine {
        let a00 = m[0][0];
        let a01 = m[0][1];
        let a02 = m[0][2];
        let a10 = m[1][0];
        let a11 = m[1][1];
        let a12 = m[1][2];
        let a20 = m[2][0];
        let a21 = m[2][1];
        let a22 = m[2][2];

        // Fast-path 1: Diagonal linear part (identity, pure translation, pure scale).
        if a01 == 0.0 && a02 == 0.0 && a10 == 0.0 && a12 == 0.0 && a20 == 0.0 && a21 == 0.0 {
            if a00 == 1.0 && a11 == 1.0 && a22 == 1.0 {
                let is_id = m[0][3] == 0.0 && m[1][3] == 0.0 && m[2][3] == 0.0;
                return Ok(LinearInv3x3 {
                    inv: IDENTITY_MAT3_F64,
                    known_sdf_scale: Some(1.0),
                    is_identity: is_id,
                    is_pure_translation: true,
                });
            }
            if abs_f64(a00) <= 1.0e-15
                || abs_f64(a11) <= 1.0e-15
                || abs_f64(a22) <= 1.0e-15
                || !a00.is_finite()
                || !a11.is_finite()
                || !a22.is_finite()
            {
                return Err(VuxError::SingularTransform);
            }
            let d0 = 1.0 / a00;
            let d1 = 1.0 / a11;
            let d2 = 1.0 / a22;
            let max_d = abs_f64(d0).max(abs_f64(d1)).max(abs_f64(d2));
            let known_sdf_scale = if max_d < 1.0e70 {
                let d2_max = max_d * max_d;
                let best_norm = d2_max * d2_max;
                Some(if best_norm <= 1.0e-30 {
                    1.0
                } else {
                    (1.0 / max_d.max(1.0e-9)) as f32
                })
            } else {
                None
            };
            return Ok(LinearInv3x3 {
                inv: [[d0, 0.0, 0.0], [0.0, d1, 0.0], [0.0, 0.0, d2]],
                known_sdf_scale,
                is_identity: false,
                is_pure_translation: false,
            });
        }

        // Fast-path 2: Orthonormal (A A^T == I) and uniform-scale orthonormal (A A^T == s^2 I).
        let d00 = a00 * a00 + a01 * a01 + a02 * a02;
        let d11 = a10 * a10 + a11 * a11 + a12 * a12;
        let d22 = a20 * a20 + a21 * a21 + a22 * a22;
        let d01 = a00 * a10 + a01 * a11 + a02 * a12;
        let d02 = a00 * a20 + a01 * a21 + a02 * a22;
        let d12 = a10 * a20 + a11 * a21 + a12 * a22;

        const ORTHO_EPS: f64 = 1.0e-14;
        if abs_f64(d00 - 1.0) <= ORTHO_EPS
            && abs_f64(d11 - 1.0) <= ORTHO_EPS
            && abs_f64(d22 - 1.0) <= ORTHO_EPS
            && abs_f64(d01) <= ORTHO_EPS
            && abs_f64(d02) <= ORTHO_EPS
            && abs_f64(d12) <= ORTHO_EPS
        {
            return Ok(LinearInv3x3 {
                inv: [[a00, a10, a20], [a01, a11, a21], [a02, a12, a22]],
                known_sdf_scale: Some(1.0),
                is_identity: false,
                is_pure_translation: false,
            });
        }

        if d00 > 1.0e-12 && d00 < 1.0e14 {
            let tol = 1.0e-13 * d00;
            if abs_f64(d00 - d11) <= tol
                && abs_f64(d00 - d22) <= tol
                && abs_f64(d01) <= tol
                && abs_f64(d02) <= tol
                && abs_f64(d12) <= tol
            {
                let inv_s2 = 1.0 / d00;
                let scale = sqrt_f64(d00) as f32;
                return Ok(LinearInv3x3 {
                    inv: [
                        [a00 * inv_s2, a10 * inv_s2, a20 * inv_s2],
                        [a01 * inv_s2, a11 * inv_s2, a21 * inv_s2],
                        [a02 * inv_s2, a12 * inv_s2, a22 * inv_s2],
                    ],
                    known_sdf_scale: Some(scale),
                    is_identity: false,
                    is_pure_translation: false,
                });
            }
        }

        // Fast-path 3: Well-conditioned general affine 3x3 closed-form adjugate inverse.
        if d00 > 1.0e-12 && d11 > 1.0e-12 && d22 > 1.0e-12 {
            let c00 = a11 * a22 - a12 * a21;
            let c01 = a12 * a20 - a10 * a22;
            let c02 = a10 * a21 - a11 * a20;
            let det = a00 * c00 + a01 * c01 + a02 * c02;
            if det.is_finite() && det * det > 1.0e-12 * d00 * d11 * d22 {
                let inv_det = 1.0 / det;
                let c10 = a02 * a21 - a01 * a22;
                let c11 = a00 * a22 - a02 * a20;
                let c12 = a01 * a20 - a00 * a21;
                let c20 = a01 * a12 - a02 * a11;
                let c21 = a02 * a10 - a00 * a12;
                let c22 = a00 * a11 - a01 * a10;
                return Ok(LinearInv3x3 {
                    inv: [
                        [c00 * inv_det, c10 * inv_det, c20 * inv_det],
                        [c01 * inv_det, c11 * inv_det, c21 * inv_det],
                        [c02 * inv_det, c12 * inv_det, c22 * inv_det],
                    ],
                    known_sdf_scale: None,
                    is_identity: false,
                    is_pure_translation: false,
                });
            }
        }
    }

    // Exact fallback for projective (row 3 != [0,0,0,1]), tiny-scale, or ill-conditioned/singular transforms.
    let inv_xf = xf.try_inverse()?;
    Ok(LinearInv3x3 {
        inv: linear_3x3_f64(&inv_xf),
        known_sdf_scale: None,
        is_identity: false,
        is_pure_translation: false,
    })
}

#[derive(Debug, Clone, Copy)]
struct ColorCacheEntry {
    valid: bool,
    key: [u64; 3],
    rgb: [f64; 3],
}

impl ColorCacheEntry {
    const EMPTY: Self = Self {
        valid: false,
        key: [0; 3],
        rgb: [0.0; 3],
    };
}

/// Zero-alloc stack cache for `oklch_to_linear_srgb_clamped`:
/// - Fast-paths achromatic colors (`c <= 0.0`) directly via exact `l^3` OKLab->sRGB matrix (zero trig).
/// - 1-entry hot register for consecutive repeated colors (3 integer compares).
/// - 32-entry direct-mapped table for alternating theme palettes without heap allocations.
struct OklchColorCache {
    has_last: bool,
    last_key: [u64; 3],
    last_rgb: [f64; 3],
    table: [ColorCacheEntry; 32],
}

impl OklchColorCache {
    #[inline]
    const fn new() -> Self {
        Self {
            has_last: false,
            last_key: [0; 3],
            last_rgb: [0.0; 3],
            table: [ColorCacheEntry::EMPTY; 32],
        }
    }

    #[inline]
    fn resolve(&mut self, c: OklchColor) -> Result<LinearRgba, VuxError> {
        // Fast-path achromatic colors (`c <= 0.0`): skip `sincos_f64` and gamut bisection while
        // executing the exact same OKLab -> linear sRGB matrix on `l_p = m_p = s_p = l_clamped`.
        if c.c <= 0.0 {
            c.require_finite()?;
            let l = c.l.clamp(0.0, 1.0);
            let y = l * l * l;
            let r = (4.076_741_662_1 * y - 3.307_711_591_3 * y + 0.230_969_929_2 * y)
                .clamp(0.0, 1.0);
            let g = (-1.268_438_004_6 * y + 2.609_757_401_1 * y - 0.341_319_396_5 * y)
                .clamp(0.0, 1.0);
            let b = (-0.004_196_086_3 * y - 0.703_418_614_7 * y + 1.707_614_701_0 * y)
                .clamp(0.0, 1.0);
            return Ok(LinearRgba::new(r, g, b, c.a.clamp(0.0, 1.0)));
        }

        let key = [c.l.to_bits(), c.c.to_bits(), c.h.to_bits()];
        if self.has_last && self.last_key == key {
            require_finite(c.a)?;
            return Ok(LinearRgba::new(
                self.last_rgb[0],
                self.last_rgb[1],
                self.last_rgb[2],
                c.a.clamp(0.0, 1.0),
            ));
        }

        let mix = (key[0] ^ key[1].rotate_left(21) ^ key[2].rotate_left(42))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let slot = ((mix >> 59) & 0x1F) as usize;
        let entry = &self.table[slot];
        if entry.valid && entry.key == key {
            require_finite(c.a)?;
            let rgb = entry.rgb;
            self.has_last = true;
            self.last_key = key;
            self.last_rgb = rgb;
            return Ok(LinearRgba::new(
                rgb[0],
                rgb[1],
                rgb[2],
                c.a.clamp(0.0, 1.0),
            ));
        }

        let lin = oklch_to_linear_srgb_clamped(c)?;
        let rgb = [lin.r, lin.g, lin.b];
        self.has_last = true;
        self.last_key = key;
        self.last_rgb = rgb;
        self.table[slot] = ColorCacheEntry {
            valid: true,
            key,
            rgb,
        };
        Ok(lin)
    }
}

/// Computes `1.0 / sigma_max(m)` (smallest world scale factor) via deterministic power iteration on `m^T m`.
fn sdf_scale_from_inv_linear(m: [[f64; 3]; 3]) -> f32 {
    // Form symmetric PSD matrix G = m^T * m (6 unique dot products).
    let g00 = m[0][0] * m[0][0] + m[1][0] * m[1][0] + m[2][0] * m[2][0];
    let g11 = m[0][1] * m[0][1] + m[1][1] * m[1][1] + m[2][1] * m[2][1];
    let g22 = m[0][2] * m[0][2] + m[1][2] * m[1][2] + m[2][2] * m[2][2];
    let g01 = m[0][0] * m[0][1] + m[1][0] * m[1][1] + m[2][0] * m[2][1];
    let g02 = m[0][0] * m[0][2] + m[1][0] * m[1][2] + m[2][0] * m[2][2];
    let g12 = m[0][1] * m[0][2] + m[1][1] * m[1][2] + m[2][1] * m[2][2];
    let g = [[g00, g01, g02], [g01, g11, g12], [g02, g12, g22]];

    // Pick starting vector as the row (= column, since G is symmetric) with largest squared norm.
    let mut best_row = 0usize;
    let mut best_norm = -1.0f64;
    for (r, row) in g.iter().enumerate() {
        let n2 = row[0] * row[0] + row[1] * row[1] + row[2] * row[2];
        if n2 > best_norm {
            best_norm = n2;
            best_row = r;
        }
    }
    if best_norm <= 1.0e-30 {
        return 1.0;
    }
    let mut v = Vec3::new(g[best_row][0], g[best_row][1], g[best_row][2]).normalized_or(Vec3::X);
    let mut lambda = 1.0f64;
    for _ in 0..8 {
        let gv = Vec3::new(
            g[0][0] * v.x + g[0][1] * v.y + g[0][2] * v.z,
            g[1][0] * v.x + g[1][1] * v.y + g[1][2] * v.z,
            g[2][0] * v.x + g[2][1] * v.y + g[2][2] * v.z,
        );
        let len = gv.length();
        if len <= 1.0e-30 {
            break;
        }
        lambda = len;
        v = gv / len;
    }
    let sigma_max = sqrt_f64(lambda.max(1.0e-18));
    (1.0 / sigma_max.max(1.0e-9)) as f32
}

#[inline]
fn mat3_f64_to_f32(m: [[f64; 3]; 3]) -> [[f32; 3]; 3] {
    [
        [m[0][0] as f32, m[0][1] as f32, m[0][2] as f32],
        [m[1][0] as f32, m[1][1] as f32, m[1][2] as f32],
        [m[2][0] as f32, m[2][1] as f32, m[2][2] as f32],
    ]
}

#[inline]
fn mul_mat3_f64(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

impl Webgl2SdfBackend {
    #[inline]
    pub const fn json() -> Self {
        Self {
            format: Webgl2OutputFormat::Json,
            decimals: 5,
        }
    }

    #[inline]
    pub const fn js_module() -> Self {
        Self {
            format: Webgl2OutputFormat::JsModule,
            decimals: 5,
        }
    }

    /// Performs exact IEEE-754 `f64` camera-relative origin rebasing (`p_world - cam.eye`) before
    /// quantizing to `f32` `RGBA32F` texture & Slug buffers for WebGL2 GPU upload.
    pub fn build_rebased_payload(
        &self,
        input: &RenderInput<'_>,
    ) -> Result<RebasedScenePayload, VuxError> {
        validate_render_input_finite(input)?;
        self.build_rebased_payload_validated(input)
    }

    /// Internal camera-relative rebasing & binary/numeric packing path assuming `input` already
    /// passed `validate_render_input_finite(input)`.
    fn build_rebased_payload_validated(
        &self,
        input: &RenderInput<'_>,
    ) -> Result<RebasedScenePayload, VuxError> {
        let rig = CameraRig::from_camera(input.camera, input.viewport)?;
        let mut color_cache = OklchColorCache::new();
        let bg = color_cache.resolve(input.background)?;

        let rebase = |p_world: Vec3| -> [f32; 3] {
            // Subtract in FULL 53-bit f64 precision FIRST, then cast to 24-bit f32!
            let rel = p_world - rig.eye;
            [rel.x as f32, rel.y as f32, rel.z as f32]
        };

        let camera = RebasedCameraF32 {
            eye_world_f64: [rig.eye.x, rig.eye.y, rig.eye.z],
            eye_rebased_f32: [0.0, 0.0, 0.0],
            right: [rig.right.x as f32, rig.right.y as f32, rig.right.z as f32],
            up: [rig.up.x as f32, rig.up.y as f32, rig.up.z as f32],
            forward: [
                rig.forward.x as f32,
                rig.forward.y as f32,
                rig.forward.z as f32,
            ],
            half_w: rig.half_w as f32,
            half_h: rig.half_h as f32,
            ortho_w: rig.ortho_w as f32,
            ortho_h: rig.ortho_h as f32,
            z_near: rig.z_near as f32,
            z_far: rig.z_far as f32,
            zoom: rig.zoom as f32,
            orthographic: rig.orthographic,
        };

        let (order, max_depth) = collect_bsp_order(input, BspTraverseOrder::BackToFront);
        let mut primitives_btf = Vec::with_capacity(order.len());

        for prim_idx in order {
            let prim: &RenderPrimitive = &input.primitives[prim_idx];
            let base_inv = invert_linear_3x3(&prim.transform)?;
            let base_inv_m = base_inv.inv;

            let fill_lin = match prim.material.fill {
                PaintStyle::Solid(c) => color_cache.resolve(c)?,
                other => eval_paint_style(
                    other,
                    Vec2::new(0.5, 0.5),
                    input.gradient_stops,
                    input.pattern_prims,
                )?,
            };
            let stroke_lin = match prim.material.stroke {
                PaintStyle::Solid(c) if c.a <= 0.0 => LinearRgba::new(0.0, 0.0, 0.0, 0.0),
                PaintStyle::Solid(c) => color_cache.resolve(c)?,
                other => eval_paint_style(
                    other,
                    Vec2::new(0.5, 0.5),
                    input.gradient_stops,
                    input.pattern_prims,
                )?,
            };

            let (kind, center_w, param0, extents, bevel_or_r, inv_m_f64, known_scale) =
                match prim.geom {
                    PrimitiveGeom::Sphere { center, radius } => (
                        1u32,
                        base_inv.transform_point(&prim.transform, center),
                        radius as f32,
                        [radius as f32, radius as f32, radius as f32],
                        radius as f32,
                        base_inv_m,
                        base_inv.known_sdf_scale,
                    ),
                    PrimitiveGeom::RoundedBox {
                        center,
                        half_extents,
                        radius,
                    } => (
                        2u32,
                        base_inv.transform_point(&prim.transform, center),
                        radius as f32,
                        [
                            half_extents.x as f32,
                            half_extents.y as f32,
                            half_extents.z as f32,
                        ],
                        radius as f32,
                        base_inv_m,
                        base_inv.known_sdf_scale,
                    ),
                    PrimitiveGeom::ExtrudedRoundedRect {
                        center,
                        half_extents_xy,
                        corner_radius,
                        half_depth_z,
                        bevel_radius,
                    } => {
                        let kind_id = if half_depth_z <= 1.0e-4 { 7u32 } else { 3u32 };
                        (
                            kind_id,
                            base_inv.transform_point(&prim.transform, center),
                            corner_radius as f32,
                            [
                                half_extents_xy[0] as f32,
                                half_extents_xy[1] as f32,
                                half_depth_z.max(1.0e-4) as f32,
                            ],
                            bevel_radius as f32,
                            base_inv_m,
                            base_inv.known_sdf_scale,
                        )
                    }
                    PrimitiveGeom::Capsule { a, b, radius } => {
                        let local_c = (a + b) * 0.5;
                        let half_v = (b - a) * 0.5;
                        (
                            4u32,
                            base_inv.transform_point(&prim.transform, local_c),
                            radius as f32,
                            [half_v.x as f32, half_v.y as f32, half_v.z as f32],
                            radius as f32,
                            base_inv_m,
                            base_inv.known_sdf_scale,
                        )
                    }
                    PrimitiveGeom::Torus {
                        center,
                        normal,
                        major_r,
                        minor_r,
                    } => {
                        let axis = normal.normalized_or(Vec3::Z);
                        let ref_v = if abs_f64(axis.z) < 0.9 { Vec3::Z } else { Vec3::X };
                        let u_ax = ref_v.cross(axis).normalized_or(Vec3::X);
                        let v_ax = axis.cross(u_ax);
                        let basis_t = [
                            [u_ax.x, u_ax.y, u_ax.z],
                            [v_ax.x, v_ax.y, v_ax.z],
                            [axis.x, axis.y, axis.z],
                        ];
                        // Left-multiplying by orthonormal `basis_t` preserves `m^T m` and singular values!
                        let inv_torus = if base_inv.is_pure_translation {
                            basis_t
                        } else {
                            mul_mat3_f64(basis_t, base_inv_m)
                        };
                        (
                            5u32,
                            base_inv.transform_point(&prim.transform, center),
                            minor_r as f32,
                            [major_r as f32, minor_r as f32, minor_r as f32],
                            minor_r as f32,
                            inv_torus,
                            base_inv.known_sdf_scale,
                        )
                    }
                    PrimitiveGeom::QuadPanel {
                        corners,
                        corner_radius,
                        thickness,
                    } => {
                        // Build exact world-space orthonormal panel frame so arbitrary 3D tilted QuadPanels
                        // preserve exact orientation & perspective foreshortening (`DEF-RT-08`)!
                        let wc = [
                            base_inv.transform_point(&prim.transform, corners[0]),
                            base_inv.transform_point(&prim.transform, corners[1]),
                            base_inv.transform_point(&prim.transform, corners[2]),
                            base_inv.transform_point(&prim.transform, corners[3]),
                        ];
                        let c_w = (wc[0] + wc[1] + wc[2] + wc[3]) * 0.25;
                        let e1 = wc[1] - wc[0];
                        let e2 = wc[3] - wc[0];
                        let w_panel = e1.length().max(1.0e-6);
                        let h_panel = e2.length().max(1.0e-6);
                        let u_ax = e1 / w_panel;
                        let n_ax = u_ax.cross(e2).normalized_or(Vec3::Z);
                        let v_ax = n_ax.cross(u_ax).normalized_or(e2 / h_panel);
                        let panel_inv = [
                            [u_ax.x, u_ax.y, u_ax.z],
                            [v_ax.x, v_ax.y, v_ax.z],
                            [n_ax.x, n_ax.y, n_ax.z],
                        ];
                        let panel_ortho = abs_f64(u_ax.length_sq() - 1.0) <= 1.0e-12
                            && abs_f64(v_ax.length_sq() - 1.0) <= 1.0e-12
                            && abs_f64(n_ax.length_sq() - 1.0) <= 1.0e-12
                            && abs_f64(u_ax.dot(v_ax)) <= 1.0e-12
                            && abs_f64(u_ax.dot(n_ax)) <= 1.0e-12
                            && abs_f64(v_ax.dot(n_ax)) <= 1.0e-12;
                        let hz = thickness * 0.5;
                        let kind_id = if hz <= 1.0e-4 { 7u32 } else { 3u32 };
                        (
                            kind_id,
                            c_w,
                            corner_radius as f32,
                            [(0.5 * w_panel) as f32, (0.5 * h_panel) as f32, hz.max(1.0e-4) as f32],
                            0.0f32,
                            panel_inv,
                            if panel_ortho { Some(1.0f32) } else { None },
                        )
                    }
                    _ => {
                        let c = base_inv.transform_point(&prim.transform, prim.aabb.center());
                        let he = prim.aabb.half_extents();
                        (
                            6u32,
                            c,
                            0.0f32,
                            [he.x as f32, he.y as f32, he.z as f32],
                            0.0f32,
                            base_inv_m,
                            base_inv.known_sdf_scale,
                        )
                    }
                };

            let sdf_scale = match known_scale {
                Some(s) => s,
                None => sdf_scale_from_inv_linear(inv_m_f64),
            };
            primitives_btf.push(RebasedPrimitiveF32 {
                id: prim.id,
                kind,
                opaque: prim.material.opaque,
                stroke_width: prim.material.stroke_width as f32,
                center_rel: rebase(center_w),
                param0,
                extents,
                bevel_or_radius: bevel_or_r,
                fill_rgba: [
                    fill_lin.r as f32,
                    fill_lin.g as f32,
                    fill_lin.b as f32,
                    fill_lin.a as f32,
                ],
                stroke_rgba: [
                    stroke_lin.r as f32,
                    stroke_lin.g as f32,
                    stroke_lin.b as f32,
                    stroke_lin.a as f32,
                ],
                inv_linear: mat3_f64_to_f32(inv_m_f64),
                sdf_scale,
                sdf_feather: prim.material.sdf_feather.max(0.0) as f32,
            });
        }

        // Pack Lengyel/Slug quadratic Bézier curves & horizontal/vertical band buffers for all glyphs!
        let total_glyphs: usize = input
            .glyph_runs
            .iter()
            .map(|run| {
                let s = run.start as usize;
                let e = s
                    .saturating_add(run.len as usize)
                    .min(input.positioned_glyphs.len());
                e.saturating_sub(s)
            })
            .sum();
        let mut glyphs = Vec::with_capacity(total_glyphs);
        let mut slug_curve_texels = Vec::with_capacity(total_glyphs.saturating_mul(48));
        let mut slug_band_headers = Vec::with_capacity(total_glyphs.saturating_mul(16));
        let mut slug_band_indices = Vec::with_capacity(total_glyphs.saturating_mul(64));

        for run in input.glyph_runs {
            let start = run.start as usize;
            let end = start
                .saturating_add(run.len as usize)
                .min(input.positioned_glyphs.len());
            if start >= end {
                continue;
            }
            let inv_run = invert_linear_3x3(&run.transform)?;
            let glyph_inv_f32 = mat3_f64_to_f32(inv_run.inv);
            let col = color_cache.resolve(run.color)?;
            let col_f32 = [col.r as f32, col.g as f32, col.b as f32, col.a as f32];

            for g in &input.positioned_glyphs[start..end] {
                if g.scale <= 0.0 || !g.scale.is_finite() {
                    continue;
                }
                let origin_w =
                    inv_run.transform_point(&run.transform, Vec3::new(g.pen_x, g.pen_y, g.pen_z));
                let curve_texel_base = slug_curve_texels.len() as u32;
                let band_header_base = slug_band_headers.len() as u32;
                let band_index_base = slug_band_indices.len() as u32;

                #[cfg(feature = "font-mode2")]
                let (curve_count, bbox_em) = {
                    let slug = pack_slug_bands_f32(g.glyph_idx, g.weight)?;
                    let c_cnt = (slug.curve_texels.len() / 2) as u32;
                    slug_curve_texels.extend_from_slice(&slug.curve_texels);
                    slug_band_headers.extend_from_slice(&slug.band_headers);
                    slug_band_indices.extend_from_slice(&slug.band_indices);
                    (c_cnt, slug.bbox_em)
                };

                #[cfg(not(feature = "font-mode2"))]
                let (curve_count, bbox_em) = {
                    let mut c_cnt = 0u32;
                    for_each_stroke_f64(g.glyph_idx, |seg| {
                        let (p0, p1, p2) = match seg {
                            StrokeSegmentF64::Line { p0, p1 } => {
                                (p0, Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y)), p1)
                            }
                            StrokeSegmentF64::Quad { p0, p1, p2 } => (p0, p1, p2),
                            StrokeSegmentF64::Arc { p0, p1, .. } => {
                                (p0, Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y)), p1)
                            }
                        };
                        slug_curve_texels.push([p0.x as f32, p0.y as f32, p1.x as f32, p1.y as f32]);
                        slug_curve_texels.push([p2.x as f32, p2.y as f32, 0.0, 0.0]);
                        slug_band_indices.push(c_cnt);
                        c_cnt += 1;
                    });
                    for axis in 0u32..2u32 {
                        for _ in 0..8 {
                            slug_band_headers.push([0, c_cnt, axis, 0]);
                        }
                    }
                    (c_cnt, [0.0f32, -0.25, 1.0, 1.0])
                };

                let slant_tan = if g.slant_rad == 0.0 {
                    0.0
                } else {
                    tan_f64(g.slant_rad.clamp(-1.0, 1.0)) as f32
                };

                glyphs.push(RebasedSlugGlyphF32 {
                    codepoint: g.codepoint,
                    glyph_idx: g.glyph_idx,
                    origin_rel: rebase(origin_w),
                    scale: g.scale as f32,
                    slant_tan,
                    curve_texel_base,
                    curve_count,
                    band_header_base,
                    band_index_base,
                    bbox_em,
                    color_rgba: col_f32,
                    inv_linear: glyph_inv_f32,
                });
            }
        }

        Ok(RebasedScenePayload {
            viewport_w: input.viewport.width,
            viewport_h: input.viewport.height,
            camera,
            background_rgba: [bg.r as f32, bg.g as f32, bg.b as f32, bg.a as f32],
            primitives_btf,
            glyphs,
            slug_curve_texels,
            slug_band_headers,
            slug_band_indices,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: max_depth,
        })
    }
}

/// Escapes a UTF-8 string cleanly into a valid JSON string literal.
fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn push_f32_arr(out: &mut String, vals: &[f32], decimals: u8) {
    out.push('[');
    for (i, &v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_f64_fixed(out, v as f64, decimals);
    }
    out.push(']');
}

fn push_mat3_f32(out: &mut String, m: &[[f32; 3]; 3], decimals: u8) {
    let flat = [
        m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2],
    ];
    push_f32_arr(out, &flat, decimals);
}

fn push_f64_arr(out: &mut String, vals: &[f64], decimals: u8) {
    out.push('[');
    for (i, &v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_f64_fixed(out, v, decimals);
    }
    out.push(']');
}

fn push_u32_arr(out: &mut String, vals: &[u32]) {
    out.push('[');
    for (i, &v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{v}");
    }
    out.push(']');
}

/// Serializes `RebasedScenePayload` + GLSL 300 es shaders into canonical deterministic JSON.
fn serialize_payload_json(payload: &RebasedScenePayload, decimals: u8) -> String {
    let est_cap = 16_384usize
        .saturating_add(payload.primitives_btf.len().saturating_mul(320))
        .saturating_add(payload.glyphs.len().saturating_mul(256))
        .saturating_add(payload.slug_curve_texels.len().saturating_mul(40))
        .saturating_add(payload.slug_band_headers.len().saturating_mul(20))
        .saturating_add(payload.slug_band_indices.len().saturating_mul(5));
    let mut j = String::with_capacity(est_cap);
    j.push_str("{\n  \"backend\": \"webgl2_sdf\",\n");
    j.push_str("  \"shader_version\": \"300 es\",\n");
    let _ = writeln!(j, "  \"viewport\": [{}, {}],", payload.viewport_w, payload.viewport_h);
    let _ = writeln!(j, "  \"z_buffer_bytes\": {},", payload.z_buffer_bytes);
    j.push_str("  \"vertex_shader\": ");
    push_json_str(&mut j, WEBGL2_VERTEX_SHADER_300_ES);
    j.push_str(",\n  \"fragment_shader\": ");
    push_json_str(&mut j, WEBGL2_FRAGMENT_SHADER_300_ES);
    j.push_str(",\n  \"camera_rebased\": {\n    \"eye_world_f64\": ");
    push_f64_arr(&mut j, &payload.camera.eye_world_f64, 6);
    j.push_str(",\n    \"eye_rebased_f32\": [0,0,0],\n    \"right\": ");
    push_f32_arr(&mut j, &payload.camera.right, decimals);
    j.push_str(",\n    \"up\": ");
    push_f32_arr(&mut j, &payload.camera.up, decimals);
    j.push_str(",\n    \"forward\": ");
    push_f32_arr(&mut j, &payload.camera.forward, decimals);
    j.push_str(",\n    \"proj\": ");
    push_f32_arr(
        &mut j,
        &[
            payload.camera.half_w,
            payload.camera.half_h,
            payload.camera.ortho_w,
            payload.camera.ortho_h,
        ],
        decimals,
    );
    j.push_str(",\n    \"z_near\": ");
    push_f64_fixed(&mut j, payload.camera.z_near as f64, decimals);
    j.push_str(",\n    \"z_far\": ");
    push_f64_fixed(&mut j, payload.camera.z_far as f64, decimals);
    j.push_str(",\n    \"zoom\": ");
    push_f64_fixed(&mut j, payload.camera.zoom as f64, decimals);
    let _ = writeln!(
        j,
        ",\n    \"orthographic\": {}\n  }},",
        if payload.camera.orthographic {
            "true"
        } else {
            "false"
        }
    );
    j.push_str("  \"background_rgba\": ");
    push_f32_arr(&mut j, &payload.background_rgba, decimals);
    j.push_str(",\n  \"primitives_btf\": [");
    for (i, p) in payload.primitives_btf.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        let _ = write!(
            j,
            "\n    {{\"id\":{},\"kind\":{},\"opaque\":{},\"stroke_width\":",
            p.id,
            p.kind,
            if p.opaque { "true" } else { "false" }
        );
        push_f64_fixed(&mut j, p.stroke_width as f64, decimals);
        j.push_str(",\"sdf_scale\":");
        push_f64_fixed(&mut j, p.sdf_scale as f64, decimals);
        j.push_str(",\"sdf_feather\":");
        push_f64_fixed(&mut j, p.sdf_feather as f64, decimals);
        j.push_str(",\"center_rel\":");
        push_f32_arr(&mut j, &p.center_rel, decimals);
        j.push_str(",\"param0\":");
        push_f64_fixed(&mut j, p.param0 as f64, decimals);
        j.push_str(",\"extents\":");
        push_f32_arr(&mut j, &p.extents, decimals);
        j.push_str(",\"bevel\":");
        push_f64_fixed(&mut j, p.bevel_or_radius as f64, decimals);
        j.push_str(",\"fill_rgba\":");
        push_f32_arr(&mut j, &p.fill_rgba, decimals);
        j.push_str(",\"stroke_rgba\":");
        push_f32_arr(&mut j, &p.stroke_rgba, decimals);
        j.push_str(",\"inv_linear\":");
        push_mat3_f32(&mut j, &p.inv_linear, decimals);
        j.push('}');
    }
    j.push_str("\n  ],\n  \"slug_glyphs\": [");
    for (i, g) in payload.glyphs.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        let _ = write!(
            j,
            "\n    {{\"codepoint\":{},\"glyph_idx\":{},\"origin_rel\":",
            g.codepoint, g.glyph_idx
        );
        push_f32_arr(&mut j, &g.origin_rel, decimals);
        j.push_str(",\"scale\":");
        push_f64_fixed(&mut j, g.scale as f64, decimals);
        j.push_str(",\"slant_tan\":");
        push_f64_fixed(&mut j, g.slant_tan as f64, decimals);
        let _ = write!(
            j,
            ",\"curve_texel_base\":{},\"curve_count\":{},\"band_header_base\":{},\"band_index_base\":{},\"bbox_em\":",
            g.curve_texel_base, g.curve_count, g.band_header_base, g.band_index_base
        );
        push_f32_arr(&mut j, &g.bbox_em, decimals);
        j.push_str(",\"color_rgba\":");
        push_f32_arr(&mut j, &g.color_rgba, decimals);
        j.push_str(",\"inv_linear\":");
        push_mat3_f32(&mut j, &g.inv_linear, decimals);
        j.push('}');
    }
    j.push_str("\n  ],\n  \"slug_curve_texels_len\": ");
    let _ = writeln!(j, "{},", payload.slug_curve_texels.len());
    j.push_str("  \"slug_curve_texels\": [");
    for (i, t) in payload.slug_curve_texels.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        push_f32_arr(&mut j, t, decimals);
    }
    j.push_str("],\n  \"slug_band_headers\": [");
    for (i, b) in payload.slug_band_headers.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        push_u32_arr(&mut j, b);
    }
    j.push_str("],\n  \"slug_band_indices\": ");
    push_u32_arr(&mut j, &payload.slug_band_indices);
    j.push_str("\n}\n");
    j
}

/// Wraps the deterministic JSON payload into an executable WebGL2 ES runtime module that creates,
/// binds, and uploads ALL 4 `RGBA32F` data textures + camera/count uniforms BEFORE `gl.drawArrays`
/// (`DEF-RT-01`, `DEF-RT-02`, `DEF-RT-08`).
fn serialize_payload_js_module(payload: &RebasedScenePayload, decimals: u8) -> String {
    let json = serialize_payload_json(payload, decimals);
    let mut js = String::with_capacity(json.len() + 3072);
    js.push_str("// VectorUX WebGL2 GLSL 300 es Analytical SDF & Slug Vector Runtime (Zero Z-Buffer)\n");
    js.push_str("export const VUX_WEBGL2_SCENE = ");
    js.push_str(&json);
    js.push_str(";\n");
    js.push_str(
        r#"export function mountVectorUXWebGL2(gl) {
  const compile = (type, src) => {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) || "GLSL compile error");
    }
    return sh;
  };
  const prog = gl.createProgram();
  gl.attachShader(prog, compile(gl.VERTEX_SHADER, VUX_WEBGL2_SCENE.vertex_shader));
  gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, VUX_WEBGL2_SCENE.fragment_shader));
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) || "GLSL link error");
  }
  gl.useProgram(prog);
  gl.disable(gl.DEPTH_TEST);
  gl.viewport(0, 0, VUX_WEBGL2_SCENE.viewport[0], VUX_WEBGL2_SCENE.viewport[1]);

  const TEX_W = 512;
  const uploadRgba32fTex = (unit, flatFloats) => {
    const texels = Math.max(1, Math.ceil(flatFloats.length / 4));
    const height = Math.max(1, Math.ceil(texels / TEX_W));
    const padded = new Float32Array(TEX_W * height * 4);
    if (flatFloats.length > 0) {
      padded.set(flatFloats);
    }
    const tex = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, TEX_W, height, 0, gl.RGBA, gl.FLOAT, padded);
    return tex;
  };

  // 1. Pack primitives_btf -> u_prim_tex (8 RGBA32F texels per primitive)
  const prims = VUX_WEBGL2_SCENE.primitives_btf;
  const primData = new Float32Array(Math.max(1, prims.length) * 8 * 4);
  for (let i = 0; i < prims.length; i++) {
    const p = prims[i];
    const o = i * 32;
    const inv = p.inv_linear;
    primData[o + 0] = p.kind;
    primData[o + 1] = p.opaque ? 1.0 : 0.0;
    primData[o + 2] = p.stroke_width;
    primData[o + 3] = p.sdf_scale;
    primData[o + 4] = p.center_rel[0];
    primData[o + 5] = p.center_rel[1];
    primData[o + 6] = p.center_rel[2];
    primData[o + 7] = p.param0;
    primData[o + 8] = p.extents[0];
    primData[o + 9] = p.extents[1];
    primData[o + 10] = p.extents[2];
    primData[o + 11] = p.bevel;
    primData[o + 12] = p.fill_rgba[0];
    primData[o + 13] = p.fill_rgba[1];
    primData[o + 14] = p.fill_rgba[2];
    primData[o + 15] = p.fill_rgba[3];
    primData[o + 16] = p.stroke_rgba[0];
    primData[o + 17] = p.stroke_rgba[1];
    primData[o + 18] = p.stroke_rgba[2];
    primData[o + 19] = p.stroke_rgba[3];
    primData[o + 20] = inv[0];
    primData[o + 21] = inv[1];
    primData[o + 22] = inv[2];
    primData[o + 23] = p.sdf_feather || 0.0;
    primData[o + 24] = inv[3];
    primData[o + 25] = inv[4];
    primData[o + 26] = inv[5];
    primData[o + 27] = 0.0;
    primData[o + 28] = inv[6];
    primData[o + 29] = inv[7];
    primData[o + 30] = inv[8];
    primData[o + 31] = 0.0;
  }
  uploadRgba32fTex(0, primData);

  // 2. Pack slug_glyphs -> u_glyph_tex (8 RGBA32F texels per glyph)
  const glyphs = VUX_WEBGL2_SCENE.slug_glyphs;
  const glyphData = new Float32Array(Math.max(1, glyphs.length) * 8 * 4);
  for (let i = 0; i < glyphs.length; i++) {
    const g = glyphs[i];
    const o = i * 32;
    const inv = g.inv_linear;
    glyphData[o + 0] = g.origin_rel[0];
    glyphData[o + 1] = g.origin_rel[1];
    glyphData[o + 2] = g.origin_rel[2];
    glyphData[o + 3] = g.scale;
    glyphData[o + 4] = g.curve_texel_base;
    glyphData[o + 5] = g.band_header_base;
    glyphData[o + 6] = g.band_index_base;
    glyphData[o + 7] = g.slant_tan;
    glyphData[o + 8] = g.bbox_em[0];
    glyphData[o + 9] = g.bbox_em[1];
    glyphData[o + 10] = g.bbox_em[2];
    glyphData[o + 11] = g.bbox_em[3];
    glyphData[o + 12] = g.color_rgba[0];
    glyphData[o + 13] = g.color_rgba[1];
    glyphData[o + 14] = g.color_rgba[2];
    glyphData[o + 15] = g.color_rgba[3];
    glyphData[o + 16] = inv[0];
    glyphData[o + 17] = inv[1];
    glyphData[o + 18] = inv[2];
    glyphData[o + 19] = 0.0;
    glyphData[o + 20] = inv[3];
    glyphData[o + 21] = inv[4];
    glyphData[o + 22] = inv[5];
    glyphData[o + 23] = 0.0;
    glyphData[o + 24] = inv[6];
    glyphData[o + 25] = inv[7];
    glyphData[o + 26] = inv[8];
    glyphData[o + 27] = 0.0;
    glyphData[o + 28] = 0.0;
    glyphData[o + 29] = 0.0;
    glyphData[o + 30] = 0.0;
    glyphData[o + 31] = 0.0;
  }
  uploadRgba32fTex(1, glyphData);

  // 3. Pack slug_curve_texels -> u_slug_curve_tex
  const curves = VUX_WEBGL2_SCENE.slug_curve_texels;
  const curveData = new Float32Array(Math.max(1, curves.length) * 4);
  for (let i = 0; i < curves.length; i++) {
    const c = curves[i];
    const o = i * 4;
    curveData[o + 0] = c[0];
    curveData[o + 1] = c[1];
    curveData[o + 2] = c[2];
    curveData[o + 3] = c[3];
  }
  uploadRgba32fTex(2, curveData);

  // 4. Pack slug_band_headers + packed slug_band_indices (4/texel) -> u_slug_band_tex
  const headers = VUX_WEBGL2_SCENE.slug_band_headers;
  const indices = VUX_WEBGL2_SCENE.slug_band_indices;
  const idxTexels = Math.ceil(indices.length / 4);
  const bandData = new Float32Array(Math.max(1, headers.length + idxTexels) * 4);
  for (let i = 0; i < headers.length; i++) {
    const h = headers[i];
    const o = i * 4;
    bandData[o + 0] = h[0];
    bandData[o + 1] = h[1];
    bandData[o + 2] = h[2];
    bandData[o + 3] = h[3];
  }
  const idxBaseFloat = headers.length * 4;
  for (let i = 0; i < indices.length; i++) {
    bandData[idxBaseFloat + i] = indices[i];
  }
  uploadRgba32fTex(3, bandData);

  // 5. Upload compact camera, viewport, count, and sampler uniforms (< 24 uniform vectors!)
  const cam = VUX_WEBGL2_SCENE.camera_rebased;
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_right"), new Float32Array(cam.right));
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_up"), new Float32Array(cam.up));
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_forward"), new Float32Array(cam.forward));
  gl.uniform4fv(gl.getUniformLocation(prog, "u_cam_proj"), new Float32Array(cam.proj));
  gl.uniform4f(
    gl.getUniformLocation(prog, "u_cam_meta"),
    cam.z_near,
    cam.z_far,
    cam.orthographic ? 1.0 : 0.0,
    VUX_WEBGL2_SCENE.viewport[0]
  );
  gl.uniform4fv(gl.getUniformLocation(prog, "u_bg_color"), new Float32Array(VUX_WEBGL2_SCENE.background_rgba));
  gl.uniform1i(gl.getUniformLocation(prog, "u_prim_count"), prims.length);
  gl.uniform1i(gl.getUniformLocation(prog, "u_glyph_count"), glyphs.length);
  gl.uniform1i(gl.getUniformLocation(prog, "u_band_header_count"), headers.length);
  gl.uniform1i(gl.getUniformLocation(prog, "u_prim_tex"), 0);
  gl.uniform1i(gl.getUniformLocation(prog, "u_glyph_tex"), 1);
  gl.uniform1i(gl.getUniformLocation(prog, "u_slug_curve_tex"), 2);
  gl.uniform1i(gl.getUniformLocation(prog, "u_slug_band_tex"), 3);

  gl.drawArrays(gl.TRIANGLES, 0, 3);
  return prog;
}
"#,
    );
    js
}

impl DisplayBackend for Webgl2SdfBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::Webgl2Sdf
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class3GpuSdf
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = match self.format {
            Webgl2OutputFormat::Json => "application/json; charset=utf-8",
            Webgl2OutputFormat::JsModule => "text/javascript; charset=utf-8",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::Webgl2Sdf,
                mime,
                input.viewport,
            ));
        }

        let payload = self.build_rebased_payload_validated(input)?;
        let out_str = match self.format {
            Webgl2OutputFormat::Json => serialize_payload_json(&payload, self.decimals),
            Webgl2OutputFormat::JsModule => serialize_payload_js_module(&payload, self.decimals),
        };

        // Self-audit zero-raster/zero-OS-font JS banlist!
        debug_assert!(audit_js_banlist(&out_str).is_ok());

        Ok(RenderOutput::from_bytes(
            BackendId::Webgl2Sdf,
            mime,
            input.viewport,
            out_str.into_bytes(),
            payload.primitives_btf.len() as u32,
            payload.glyphs.len() as u32,
            payload.max_bsp_depth_visited,
            None,
        ))
    }
}

/// Camera-relative `f64 -> f32` rebased Gaussian splat descriptor ready for `RGBA32F` upload.
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebasedSplatF32 {
    pub cluster_id: u32,
    pub is_2d: bool,
    /// `(center_f64 - camera.eye_f64) as f32` — eliminates FP32 jitter at 1000x zoom.
    pub center_rel: [f32; 3],
    pub scale: [f32; 3],
    pub rot_quat: [f32; 4],
    pub center_px: [f32; 2],
    pub inv_cov_px: [f32; 3],
    pub radius_3sigma_px: f32,
    pub depth_view: f32,
    pub opacity: f32,
    pub color_rgba: [f32; 4],
}

/// Complete CPU-rebased WebGL2 Gaussian splat payload (`depth_bits == 0`, `z_buffer_bytes == 0`).
#[cfg(feature = "splat")]
#[derive(Debug, Clone, PartialEq)]
pub struct RebasedSplatScenePayload {
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub depth_bits: u8,
    pub z_buffer_bytes: usize,
    pub mode: vux_math::splat::SplatRenderMode,
    pub wireframe: bool,
    pub wireframe_k_sigma: f32,
    pub wireframe_budget: u32,
    pub camera: RebasedCameraF32,
    pub background_rgba: [f32; 4],
    pub splats_btf: Vec<RebasedSplatF32>,
}

#[cfg(feature = "splat")]
impl Webgl2SdfBackend {
    /// Performs exact IEEE-754 `f64` camera-relative origin rebasing (`mu - eye`) before casting
    /// to `f32` `RGBA32F` texels for WebGL2 (`DEPTH_BITS = 0`, `z_buffer_bytes = 0`).
    pub fn build_rebased_splat_payload(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RebasedSplatScenePayload, VuxError> {
        use vux_math::splat::SplatRenderMode;

        crate::splat_render::validate_splat_render_input(input)?;
        let rig = &input.camera;
        let camera = RebasedCameraF32 {
            eye_world_f64: [rig.eye.x, rig.eye.y, rig.eye.z],
            eye_rebased_f32: [0.0, 0.0, 0.0],
            right: [rig.right.x as f32, rig.right.y as f32, rig.right.z as f32],
            up: [rig.up.x as f32, rig.up.y as f32, rig.up.z as f32],
            forward: [
                rig.forward.x as f32,
                rig.forward.y as f32,
                rig.forward.z as f32,
            ],
            half_w: rig.half_w as f32,
            half_h: rig.half_h as f32,
            ortho_w: rig.ortho_w as f32,
            ortho_h: rig.ortho_h as f32,
            z_near: rig.z_near as f32,
            z_far: rig.z_far as f32,
            zoom: rig.zoom as f32,
            orthographic: rig.orthographic,
        };

        let projected = crate::splat_render::project_and_sort_splats(input, false)?;
        let mut splats_btf = Vec::with_capacity(projected.len());

        for item in &projected {
            let p = &item.splat_2d;
            let col = if input.mode == SplatRenderMode::DataFieldAdditive {
                let d_ok = crate::splat_render::map_density_to_data_cylinder(p.opacity)?;
                oklch_to_linear_srgb_clamped(d_ok)?
            } else {
                item.linear_color
            };

            if item.from_2d {
                splats_btf.push(RebasedSplatF32 {
                    cluster_id: p.cluster_id,
                    is_2d: true,
                    center_rel: [0.0, 0.0, -(rig.z_near as f32)],
                    scale: [1.0, 1.0, 1.0],
                    rot_quat: [1.0, 0.0, 0.0, 0.0],
                    center_px: [p.center_px.x as f32, p.center_px.y as f32],
                    inv_cov_px: [
                        p.inv_cov_px[0] as f32,
                        p.inv_cov_px[1] as f32,
                        p.inv_cov_px[2] as f32,
                    ],
                    radius_3sigma_px: p.radius_3sigma_px as f32,
                    depth_view: p.depth_view as f32,
                    opacity: p.opacity as f32,
                    color_rgba: [col.r as f32, col.g as f32, col.b as f32, col.a as f32],
                });
            } else {
                let s = &input.splats_3d[item.source_index];
                let rel = s.center - rig.eye;
                splats_btf.push(RebasedSplatF32 {
                    cluster_id: s.cluster_id,
                    is_2d: false,
                    center_rel: [rel.x as f32, rel.y as f32, rel.z as f32],
                    scale: [s.scale.x as f32, s.scale.y as f32, s.scale.z as f32],
                    rot_quat: [
                        s.rot_quat[0] as f32,
                        s.rot_quat[1] as f32,
                        s.rot_quat[2] as f32,
                        s.rot_quat[3] as f32,
                    ],
                    center_px: [p.center_px.x as f32, p.center_px.y as f32],
                    inv_cov_px: [
                        p.inv_cov_px[0] as f32,
                        p.inv_cov_px[1] as f32,
                        p.inv_cov_px[2] as f32,
                    ],
                    radius_3sigma_px: p.radius_3sigma_px as f32,
                    depth_view: p.depth_view as f32,
                    opacity: p.opacity as f32,
                    color_rgba: [col.r as f32, col.g as f32, col.b as f32, col.a as f32],
                });
            }
        }

        Ok(RebasedSplatScenePayload {
            viewport_w: input.viewport.width,
            viewport_h: input.viewport.height,
            depth_bits: 0,
            z_buffer_bytes: 0,
            mode: input.mode,
            wireframe: input.wireframe,
            wireframe_k_sigma: input.wireframe_k_sigma as f32,
            wireframe_budget: input.wireframe_budget.min(u32::MAX as usize) as u32,
            camera,
            background_rgba: [
                input.background.r as f32,
                input.background.g as f32,
                input.background.b as f32,
                input.background.a as f32,
            ],
            splats_btf,
        })
    }

    /// Renders a Gaussian splat scene into deterministic WebGL2 GLSL 300 es JSON or ES module
    /// (`DEPTH_BITS = 0`, `RGBA32F` + `texelFetch`, passes `audit_js_banlist`).
    pub fn render_splats(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RenderOutput, VuxError> {
        crate::splat_render::validate_splat_render_input(input)?;
        let mime = match self.format {
            Webgl2OutputFormat::Json => "application/json; charset=utf-8",
            Webgl2OutputFormat::JsModule => "text/javascript; charset=utf-8",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::Webgl2Sdf,
                mime,
                input.viewport,
            ));
        }

        let payload = self.build_rebased_splat_payload(input)?;
        let json = serialize_splat_payload_json(&payload, self.decimals);
        let out_str = match self.format {
            Webgl2OutputFormat::Json => json,
            Webgl2OutputFormat::JsModule => serialize_splat_payload_js_module(&json),
        };

        debug_assert!(audit_js_banlist(&out_str).is_ok());

        Ok(RenderOutput::from_bytes(
            BackendId::Webgl2Sdf,
            mime,
            input.viewport,
            out_str.into_bytes(),
            payload.splats_btf.len() as u32,
            0,
            0,
            None,
        ))
    }
}

#[cfg(feature = "splat")]
fn serialize_splat_payload_json(payload: &RebasedSplatScenePayload, decimals: u8) -> String {
    let mut j = String::with_capacity(8192 + payload.splats_btf.len() * 192);
    j.push_str("{\n  \"backend\": \"webgl2_splat\",\n");
    j.push_str("  \"shader_version\": \"300 es\",\n");
    let _ = writeln!(j, "  \"viewport\": [{}, {}],", payload.viewport_w, payload.viewport_h);
    let _ = writeln!(j, "  \"depth_bits\": {},", payload.depth_bits);
    let _ = writeln!(j, "  \"z_buffer_bytes\": {},", payload.z_buffer_bytes);
    let _ = writeln!(j, "  \"mode\": \"{}\",", payload.mode.as_str());
    let _ = writeln!(
        j,
        "  \"wireframe\": {},\n  \"wireframe_k_sigma\": {},",
        if payload.wireframe { "true" } else { "false" },
        payload.wireframe_k_sigma
    );
    j.push_str("  \"vertex_shader\": ");
    push_json_str(&mut j, WEBGL2_SPLAT_VERTEX_SHADER_300_ES);
    j.push_str(",\n  \"fragment_shader\": ");
    push_json_str(&mut j, WEBGL2_SPLAT_FRAGMENT_SHADER_300_ES);
    j.push_str(",\n  \"camera_rebased\": {\n    \"eye_world_f64\": ");
    push_f64_arr(&mut j, &payload.camera.eye_world_f64, 6);
    j.push_str(",\n    \"eye_rebased_f32\": [0,0,0],\n    \"right\": ");
    push_f32_arr(&mut j, &payload.camera.right, decimals);
    j.push_str(",\n    \"up\": ");
    push_f32_arr(&mut j, &payload.camera.up, decimals);
    j.push_str(",\n    \"forward\": ");
    push_f32_arr(&mut j, &payload.camera.forward, decimals);
    j.push_str(",\n    \"proj\": ");
    push_f32_arr(
        &mut j,
        &[
            payload.camera.half_w,
            payload.camera.half_h,
            payload.camera.ortho_w,
            payload.camera.ortho_h,
        ],
        decimals,
    );
    j.push_str(",\n    \"z_near\": ");
    push_f64_fixed(&mut j, payload.camera.z_near as f64, decimals);
    j.push_str(",\n    \"z_far\": ");
    push_f64_fixed(&mut j, payload.camera.z_far as f64, decimals);
    j.push_str(",\n    \"zoom\": ");
    push_f64_fixed(&mut j, payload.camera.zoom as f64, decimals);
    let _ = writeln!(
        j,
        ",\n    \"orthographic\": {}\n  }},",
        if payload.camera.orthographic {
            "true"
        } else {
            "false"
        }
    );
    j.push_str("  \"background_rgba\": ");
    push_f32_arr(&mut j, &payload.background_rgba, decimals);
    j.push_str(",\n  \"splats_btf\": [");
    for (i, s) in payload.splats_btf.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        let _ = write!(
            j,
            "\n    {{\"cluster_id\":{},\"is_2d\":{},\"center_rel\":",
            s.cluster_id,
            if s.is_2d { "true" } else { "false" }
        );
        push_f32_arr(&mut j, &s.center_rel, decimals);
        j.push_str(",\"scale\":");
        push_f32_arr(&mut j, &s.scale, decimals);
        j.push_str(",\"rot_quat\":");
        push_f32_arr(&mut j, &s.rot_quat, decimals);
        j.push_str(",\"center_px\":");
        push_f32_arr(&mut j, &s.center_px, decimals);
        j.push_str(",\"inv_cov_px\":");
        push_f32_arr(&mut j, &s.inv_cov_px, decimals);
        j.push_str(",\"radius_3sigma_px\":");
        push_f64_fixed(&mut j, s.radius_3sigma_px as f64, decimals);
        j.push_str(",\"depth_view\":");
        push_f64_fixed(&mut j, s.depth_view as f64, decimals);
        j.push_str(",\"opacity\":");
        push_f64_fixed(&mut j, s.opacity as f64, decimals);
        j.push_str(",\"color_rgba\":");
        push_f32_arr(&mut j, &s.color_rgba, decimals);
        j.push('}');
    }
    j.push_str("\n  ]\n}\n");
    j
}

#[cfg(feature = "splat")]
fn serialize_splat_payload_js_module(json: &str) -> String {
    let mut js = String::with_capacity(json.len() + 2560);
    js.push_str("// VectorUX WebGL2 Analytical Gaussian Splat Runtime (DEPTH_BITS = 0, RGBA32F texelFetch)\n");
    js.push_str("export const VUX_WEBGL2_SPLATS = ");
    js.push_str(json);
    js.push_str(";\n");
    js.push_str(
        r#"export function mountVectorUXSplatWebGL2(gl) {
  const compile = (type, src) => {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error(gl.getShaderInfoLog(sh) || "GLSL compile error");
    }
    return sh;
  };
  const prog = gl.createProgram();
  gl.attachShader(prog, compile(gl.VERTEX_SHADER, VUX_WEBGL2_SPLATS.vertex_shader));
  gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, VUX_WEBGL2_SPLATS.fragment_shader));
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error(gl.getProgramInfoLog(prog) || "GLSL link error");
  }
  gl.useProgram(prog);
  gl.disable(gl.DEPTH_TEST);
  gl.depthMask(false);
  gl.enable(gl.BLEND);
  if (VUX_WEBGL2_SPLATS.mode === "data_field_additive" || VUX_WEBGL2_SPLATS.mode === "image_2d") {
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE, gl.ONE, gl.ONE);
  } else {
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }
  const vp = VUX_WEBGL2_SPLATS.viewport;
  gl.viewport(0, 0, vp[0], vp[1]);
  const bg = VUX_WEBGL2_SPLATS.background_rgba;
  gl.clearColor(bg[0], bg[1], bg[2], bg[3]);
  gl.clear(gl.COLOR_BUFFER_BIT);

  const splats = VUX_WEBGL2_SPLATS.splats_btf;
  const TEX_W = 512;
  const texels = Math.max(1, splats.length * 4);
  const height = Math.max(1, Math.ceil(texels / TEX_W));
  const data = new Float32Array(TEX_W * height * 4);
  for (let i = 0; i < splats.length; i++) {
    const s = splats[i];
    const o = i * 16;
    data[o + 0] = s.center_rel[0];
    data[o + 1] = s.center_rel[1];
    data[o + 2] = s.center_rel[2];
    data[o + 3] = s.opacity;
    data[o + 4] = s.is_2d ? s.center_px[0] : s.scale[0];
    data[o + 5] = s.is_2d ? s.center_px[1] : s.scale[1];
    data[o + 6] = s.scale[2];
    data[o + 7] = s.is_2d ? 1.0 : 0.0;
    data[o + 8] = s.is_2d ? s.inv_cov_px[0] : s.rot_quat[0];
    data[o + 9] = s.is_2d ? s.inv_cov_px[1] : s.rot_quat[1];
    data[o + 10] = s.is_2d ? s.inv_cov_px[2] : s.rot_quat[2];
    data[o + 11] = s.is_2d ? s.radius_3sigma_px : s.rot_quat[3];
    data[o + 12] = s.color_rgba[0];
    data[o + 13] = s.color_rgba[1];
    data[o + 14] = s.color_rgba[2];
    data[o + 15] = s.color_rgba[3];
  }
  const tex = gl.createTexture();
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, TEX_W, height, 0, gl.RGBA, gl.FLOAT, data);

  const cam = VUX_WEBGL2_SPLATS.camera_rebased;
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_right"), new Float32Array(cam.right));
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_up"), new Float32Array(cam.up));
  gl.uniform3fv(gl.getUniformLocation(prog, "u_cam_forward"), new Float32Array(cam.forward));
  gl.uniform4fv(gl.getUniformLocation(prog, "u_cam_proj"), new Float32Array(cam.proj));
  gl.uniform4f(gl.getUniformLocation(prog, "u_cam_meta"), cam.z_near, cam.z_far, cam.orthographic ? 1.0 : 0.0, vp[0]);
  gl.uniform2f(gl.getUniformLocation(prog, "u_viewport"), vp[0], vp[1]);
  gl.uniform1i(gl.getUniformLocation(prog, "u_splat_count"), splats.length);
  gl.uniform1i(gl.getUniformLocation(prog, "u_splat_tex"), 0);
  gl.uniform2f(gl.getUniformLocation(prog, "u_wireframe"), VUX_WEBGL2_SPLATS.wireframe ? 1.0 : 0.0, VUX_WEBGL2_SPLATS.wireframe_k_sigma);
  gl.drawArrays(gl.TRIANGLES, 0, splats.length * 6);
  return prog;
}
"#,
    );
    js
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::hint::black_box;
    use std::time::Instant;
    use vux_bsp::RenderBsp3D;
    use vux_math::{
        Aabb3D, Camera3D, MaterialStyle, OklchColor, PI, PaintStyle, PrimitiveGeom,
        RenderPrimitive, Transform3D, Vec3, Viewport, cos_f64, sha256, sin_f64,
    };

    fn hash_payload_exact(p: &RebasedScenePayload) -> [u8; 32] {
        let mut buf = Vec::with_capacity(p.primitives_btf.len() * 128 + p.glyphs.len() * 128 + 256);
        buf.extend_from_slice(&p.viewport_w.to_le_bytes());
        buf.extend_from_slice(&p.viewport_h.to_le_bytes());
        for v in p.background_rgba {
            buf.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        buf.extend_from_slice(&(p.primitives_btf.len() as u32).to_le_bytes());
        for pr in &p.primitives_btf {
            buf.extend_from_slice(&pr.id.to_le_bytes());
            buf.extend_from_slice(&pr.kind.to_le_bytes());
            buf.push(u8::from(pr.opaque));
            buf.extend_from_slice(&pr.stroke_width.to_bits().to_le_bytes());
            for v in pr.center_rel {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&pr.param0.to_bits().to_le_bytes());
            for v in pr.extents {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&pr.bevel_or_radius.to_bits().to_le_bytes());
            for v in pr.fill_rgba {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for v in pr.stroke_rgba {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for row in pr.inv_linear {
                for v in row {
                    buf.extend_from_slice(&v.to_bits().to_le_bytes());
                }
            }
            buf.extend_from_slice(&pr.sdf_scale.to_bits().to_le_bytes());
        }
        buf.extend_from_slice(&(p.glyphs.len() as u32).to_le_bytes());
        for g in &p.glyphs {
            buf.extend_from_slice(&g.codepoint.to_le_bytes());
            buf.extend_from_slice(&g.glyph_idx.to_le_bytes());
            for v in g.origin_rel {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&g.scale.to_bits().to_le_bytes());
            buf.extend_from_slice(&g.slant_tan.to_bits().to_le_bytes());
            buf.extend_from_slice(&g.curve_texel_base.to_le_bytes());
            buf.extend_from_slice(&g.curve_count.to_le_bytes());
            buf.extend_from_slice(&g.band_header_base.to_le_bytes());
            buf.extend_from_slice(&g.band_index_base.to_le_bytes());
            for v in g.bbox_em {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for v in g.color_rgba {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for row in g.inv_linear {
                for v in row {
                    buf.extend_from_slice(&v.to_bits().to_le_bytes());
                }
            }
        }
        buf.extend_from_slice(&p.max_bsp_depth_visited.to_le_bytes());
        sha256(&buf)
    }

    fn hex32(h: [u8; 32]) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(64);
        for b in h {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0F) as usize] as char);
        }
        s
    }

    fn build_adr01_2k_scene() -> (Vec<RenderPrimitive>, RenderBsp3D, Camera3D, Viewport) {
        let mut prims_2k = Vec::with_capacity(2000);
        for i in 0..2000u32 {
            let fx = (i % 50) as f64 * 12.0 + 1024.0;
            let fy = (i / 50) as f64 * 8.0;
            let fz = ((i % 7) as f64) * 0.5;
            prims_2k.push(RenderPrimitive {
                id: i,
                dom_node_id: i,
                geom: PrimitiveGeom::ExtrudedRoundedRect {
                    center: Vec3::new(fx, fy, fz),
                    half_extents_xy: [4.5, 3.0],
                    corner_radius: 0.4,
                    half_depth_z: 0.2,
                    bevel_radius: 0.05,
                },
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: Vec3::new(fx - 4.5, fy - 3.0, fz - 0.2),
                    max: Vec3::new(fx + 4.5, fy + 3.0, fz + 0.2),
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(OklchColor::new(0.62, 0.12, 3.2, 1.0)),
                    stroke: PaintStyle::Solid(OklchColor::new(0.88, 0.04, 1.0, 0.0)),
                    stroke_width: 0.0,
                    bevel_radius: 0.05,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
        }
        let bsp_2k = RenderBsp3D::build_static(&prims_2k, 2.5).expect("bsp_2k");
        let cam_rebase = Camera3D {
            eye: Vec3::new(1024.0, 160.0, 50.0),
            target: Vec3::new(1024.0, 160.0, 0.0),
            up: Vec3::Y,
            fov_y_rad: PI / 3.0,
            z_near: 0.5,
            z_far: 2000.0,
            zoom: 1000.0,
            orthographic: false,
        };
        let vp_1080 = Viewport {
            width: 1920,
            height: 1080,
            dpi_scale: 1.0,
            bit_depth: 8,
        };
        (prims_2k, bsp_2k, cam_rebase, vp_1080)
    }

    fn build_diverse_2k_scene() -> (Vec<RenderPrimitive>, RenderBsp3D, Camera3D, Viewport) {
        let palette = [
            OklchColor::new(0.62, 0.12, 3.2, 1.0),  // out-of-gamut cyan
            OklchColor::new(0.75, 0.0, 0.0, 1.0),   // achromatic gray
            OklchColor::new(0.0, 0.0, 1.23, 1.0),   // achromatic black
            OklchColor::new(1.0, 0.0, 2.5, 1.0),    // achromatic white
            OklchColor::new(0.55, 0.18, 0.4, 0.85), // red-orange
            OklchColor::new(0.70, 0.14, 2.4, 1.0),  // green
            OklchColor::new(0.45, 0.22, 4.6, 0.9),  // out-of-gamut blue-violet
            OklchColor::new(0.88, 0.06, 1.5, 1.0),  // warm cream
        ];
        let ang = 0.65f64;
        let c = cos_f64(ang);
        let s = sin_f64(ang);
        let transforms = [
            Transform3D::IDENTITY,
            Transform3D::from_rows([
                [1.0, 0.0, 0.0, 3.5],
                [0.0, 1.0, 0.0, -2.25],
                [0.0, 0.0, 1.0, 0.75],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [2.0, 0.0, 0.0, 1.0],
                [0.0, 2.0, 0.0, -1.0],
                [0.0, 0.0, 2.0, 0.5],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.5, 0.0, 0.0, 0.0],
                [0.0, 0.75, 0.0, 0.0],
                [0.0, 0.0, 3.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [c, -s, 0.0, 2.0],
                [s, c, 0.0, -1.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [2.5 * c, -2.5 * s, 0.0, 0.0],
                [2.5 * s, 2.5 * c, 0.0, 0.0],
                [0.0, 0.0, 2.5, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.2, 0.35, -0.1, 0.5],
                [-0.2, 0.9, 0.25, -0.5],
                [0.15, -0.1, 1.4, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
        ];

        let mut prims = Vec::with_capacity(2000);
        for i in 0..2000u32 {
            let fx = (i % 50) as f64 * 12.0 + 1024.0;
            let fy = (i / 50) as f64 * 8.0;
            let fz = ((i % 7) as f64) * 0.5;
            let center = Vec3::new(fx, fy, fz);
            let geom = match i % 6 {
                0 => PrimitiveGeom::ExtrudedRoundedRect {
                    center,
                    half_extents_xy: [4.5, 3.0],
                    corner_radius: 0.4,
                    half_depth_z: 0.2,
                    bevel_radius: 0.05,
                },
                1 => PrimitiveGeom::Sphere { center, radius: 2.0 },
                2 => PrimitiveGeom::RoundedBox {
                    center,
                    half_extents: Vec3::new(2.0, 1.5, 0.8),
                    radius: 0.2,
                },
                3 => PrimitiveGeom::Capsule {
                    a: center - Vec3::new(1.0, 0.0, 0.0),
                    b: center + Vec3::new(1.0, 0.5, 0.0),
                    radius: 0.4,
                },
                4 => PrimitiveGeom::Torus {
                    center,
                    normal: Vec3::new(0.2, 0.8, 0.5),
                    major_r: 1.8,
                    minor_r: 0.3,
                },
                _ => PrimitiveGeom::QuadPanel {
                    corners: [
                        center + Vec3::new(-2.0, -1.5, 0.0),
                        center + Vec3::new(2.0, -1.5, 0.1),
                        center + Vec3::new(2.0, 1.5, 0.2),
                        center + Vec3::new(-2.0, 1.5, 0.1),
                    ],
                    corner_radius: 0.2,
                    thickness: 0.0,
                },
            };
            prims.push(RenderPrimitive {
                id: i,
                dom_node_id: i,
                geom,
                transform: transforms[(i as usize) % transforms.len()],
                aabb: Aabb3D {
                    min: Vec3::new(fx - 4.5, fy - 3.0, fz - 2.0),
                    max: Vec3::new(fx + 4.5, fy + 3.0, fz + 2.0),
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(palette[(i as usize) % palette.len()]),
                    stroke: PaintStyle::Solid(palette[((i as usize) + 3) % palette.len()]),
                    stroke_width: 0.1,
                    bevel_radius: 0.05,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: i % 3 != 0,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
        }
        let bsp = RenderBsp3D::build_static(&prims, 2.5).expect("bsp");
        let cam = Camera3D {
            eye: Vec3::new(1024.0, 160.0, 50.0),
            target: Vec3::new(1024.0, 160.0, 0.0),
            up: Vec3::Y,
            fov_y_rad: PI / 3.0,
            z_near: 0.5,
            z_far: 2000.0,
            zoom: 1000.0,
            orthographic: false,
        };
        let vp = Viewport {
            width: 1920,
            height: 1080,
            dpi_scale: 1.0,
            bit_depth: 8,
        };
        (prims, bsp, cam, vp)
    }

    #[test]
    fn bench_and_profile_2k_webgl2_payload_packing() {
        let (prims_2k, bsp_2k, cam, vp) = build_adr01_2k_scene();
        let mut inp = RenderInput::new(&prims_2k, &[], &[], cam, vp);
        inp.bsp = Some(&bsp_2k);
        let webgl = Webgl2SdfBackend::json();

        // Warmup + golden hash
        let p0 = webgl.build_rebased_payload(&inp).expect("payload");
        let h_adr01 = hex32(hash_payload_exact(&p0));

        // Sub-step breakdown (10 runs)
        let runs = 15usize;
        let mut full_ms = Vec::with_capacity(runs);
        let mut val_ms = Vec::with_capacity(runs);
        let mut bsp_ms = Vec::with_capacity(runs);
        for _ in 0..runs {
            let t0 = Instant::now();
            validate_render_input_finite(black_box(&inp)).unwrap();
            val_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

            let t1 = Instant::now();
            let (ord, _) = black_box(collect_bsp_order(
                black_box(&inp),
                BspTraverseOrder::BackToFront,
            ));
            bsp_ms.push(t1.elapsed().as_secs_f64() * 1000.0);
            black_box(ord.len());

            let t2 = Instant::now();
            let pl = black_box(webgl.build_rebased_payload(black_box(&inp)).unwrap());
            full_ms.push(t2.elapsed().as_secs_f64() * 1000.0);
            black_box(pl.primitives_btf.len());
        }
        full_ms.sort_by(|a, b| a.total_cmp(b));
        val_ms.sort_by(|a, b| a.total_cmp(b));
        bsp_ms.sort_by(|a, b| a.total_cmp(b));
        std::println!(
            "ADR01_2K: hash={} median_full_ms={:.4} p99_full_ms={:.4} median_val_ms={:.4} median_bsp_ms={:.4}",
            h_adr01,
            full_ms[runs / 2],
            full_ms[runs - 1],
            val_ms[runs / 2],
            bsp_ms[runs / 2],
        );
        // Bit-exact SHA-256 parity against pre-optimization baseline payload (all f32::to_bits()).
        assert_eq!(
            h_adr01,
            "9625ac6e0f6d524deb0d8cc0a5e6db1c1d1e5d24eaff5da940fc417ca1dde48b",
            "ADR-01 2K RebasedScenePayload drifted from bit-exact golden baseline!"
        );
        #[cfg(not(debug_assertions))]
        assert!(
            full_ms[runs / 2] <= 2.0,
            "ADR-01 gate FAILED: 2,000-prim build_rebased_payload median {:.4} ms > 2.0 ms",
            full_ms[runs / 2]
        );

        let (prims_d, bsp_d, cam_d, vp_d) = build_diverse_2k_scene();
        let mut inp_d = RenderInput::new(&prims_d, &[], &[], cam_d, vp_d);
        inp_d.bsp = Some(&bsp_d);
        let pd0 = webgl.build_rebased_payload(&inp_d).expect("diverse payload");
        let h_div = hex32(hash_payload_exact(&pd0));
        let mut div_ms = Vec::with_capacity(runs);
        for _ in 0..runs {
            let t0 = Instant::now();
            let pl = black_box(webgl.build_rebased_payload(black_box(&inp_d)).unwrap());
            div_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            black_box(pl.primitives_btf.len());
        }
        div_ms.sort_by(|a, b| a.total_cmp(b));
        std::println!(
            "DIVERSE_2K: hash={} median_full_ms={:.4} p99_full_ms={:.4}",
            h_div,
            div_ms[runs / 2],
            div_ms[runs - 1],
        );
        assert_eq!(
            h_div,
            "1c85d4d6e330b0fdc7a8aa36cb6afadf7a96f94c8ae1d2da2424432bc728825a",
            "DIVERSE_2K RebasedScenePayload drifted from bit-exact golden baseline!"
        );
        #[cfg(not(debug_assertions))]
        assert!(
            div_ms[runs / 2] <= 2.0,
            "DIVERSE_2K 2,000-prim build_rebased_payload median {:.4} ms > 2.0 ms",
            div_ms[runs / 2]
        );
    }

    #[test]
    fn adversarial_invert_linear_3x3_and_sdf_scale_parity() {
        let ang1 = PI * 0.25;
        let c1 = cos_f64(ang1);
        let s1 = sin_f64(ang1);
        let ang2 = 1.2345f64;
        let c2 = cos_f64(ang2);
        let s2 = sin_f64(ang2);
        // General 3D rotation Rz(ang1) * Rx(ang2)
        let rot3d = Transform3D::from_rows([
            [c1, -s1 * c2, s1 * s2, 4.0],
            [s1, c1 * c2, -c1 * s2, -2.0],
            [0.0, s2, c2, 9.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let scaled_rot_ok = Transform3D::from_rows([
            [3.25 * c1, -3.25 * s1, 0.0, 1.0],
            [3.25 * s1, 3.25 * c1, 0.0, 2.0],
            [0.0, 0.0, 3.25, 3.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let scaled_rot_huge = Transform3D::from_rows([
            [1.0e10 * c1, -1.0e10 * s1, 0.0, 0.0],
            [1.0e10 * s1, 1.0e10 * c1, 0.0, 0.0],
            [0.0, 0.0, 1.0e10, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let valid_cases = [
            Transform3D::IDENTITY,
            Transform3D::from_rows([
                [1.0, 0.0, 0.0, -512.25],
                [0.0, 1.0, 0.0, 1024.5],
                [0.0, 0.0, 1.0, 0.125],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [2.5, 0.0, 0.0, 0.0],
                [0.0, 2.5, 0.0, 0.0],
                [0.0, 0.0, 2.5, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [-2.0, 0.0, 0.0, 1.0],
                [0.0, 3.0, 0.0, -1.0],
                [0.0, 0.0, -0.5, 2.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.0e-14, 0.0, 0.0, 0.0],
                [0.0, 1.0e-14, 0.0, 0.0],
                [0.0, 0.0, 1.0e-14, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.0e10, 0.0, 0.0, 0.0],
                [0.0, 1.0e10, 0.0, 0.0],
                [0.0, 0.0, 1.0e10, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            rot3d,
            scaled_rot_ok,
            scaled_rot_huge,
            Transform3D::from_rows([
                [1.2, 0.35, -0.1, 0.5],
                [-0.2, 0.9, 0.25, -0.5],
                [0.15, -0.1, 1.4, 1.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            // Projective (non-affine) matrix with row 3 != [0, 0, 0, 1]
            Transform3D::from_rows([
                [1.0, 0.2, 0.0, 0.5],
                [0.0, 1.5, -0.1, -0.3],
                [0.1, 0.0, 1.2, 0.4],
                [0.05, -0.02, 0.01, 2.0],
            ]),
        ];

        for (idx, xf) in valid_cases.iter().enumerate() {
            let ref_inv = linear_3x3_f64(&xf.try_inverse().expect("ref inverse"));
            let ref_scale = sdf_scale_from_inv_linear(ref_inv);
            let fast = invert_linear_3x3(xf).expect("fast inverse");
            let fast_scale = fast
                .known_sdf_scale
                .unwrap_or_else(|| sdf_scale_from_inv_linear(fast.inv));
            let fast_f32 = mat3_f64_to_f32(fast.inv);
            let ref_f32 = mat3_f64_to_f32(ref_inv);
            for r in 0..3 {
                for c in 0..3 {
                    let diff = abs_f64(fast.inv[r][c] - ref_inv[r][c]);
                    let scale = abs_f64(ref_inv[r][c]).max(1.0);
                    assert!(
                        diff <= 1.0e-12 * scale,
                        "case {idx} [{r}][{c}]: f64 inv diff {diff} exceeds 1e-12 (fast={} ref={})",
                        fast.inv[r][c],
                        ref_inv[r][c]
                    );
                    if abs_f64(ref_inv[r][c]) > 1.0e-12 {
                        assert_eq!(
                            fast_f32[r][c], ref_f32[r][c],
                            "case {idx} [{r}][{c}]: f32 inv_linear mismatch"
                        );
                    }
                }
            }
            let mut s_fast = String::new();
            let mut s_ref = String::new();
            push_mat3_f32(&mut s_fast, &fast_f32, 5);
            push_mat3_f32(&mut s_ref, &ref_f32, 5);
            assert_eq!(
                s_fast, s_ref,
                "case {idx}: serialized JSON inv_linear mismatch"
            );
            assert_eq!(
                fast_scale, ref_scale,
                "case {idx}: sdf_scale mismatch (fast={fast_scale} ref={ref_scale})"
            );
        }

        // Singular transforms MUST return Err(VuxError::SingularTransform)
        let singular_cases = [
            Transform3D::from_rows([[0.0; 4]; 4]),
            Transform3D::from_rows([
                [1.0e-16, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.0, 2.0, 0.0, 0.0],
                [2.0, 4.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
            Transform3D::from_rows([
                [1.0e10, 1.0e10, 0.0, 0.0],
                [1.0e10, 1.0e10, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
        ];
        for (idx, xf) in singular_cases.iter().enumerate() {
            assert_eq!(
                invert_linear_3x3(xf).unwrap_err(),
                VuxError::SingularTransform,
                "singular case {idx} must return SingularTransform"
            );
        }
    }

    #[test]
    fn adversarial_oklch_color_cache_parity() {
        let mut cache = OklchColorCache::new();
        let mut colors = Vec::new();
        // Achromatic edge cases (c == 0.0, c < 0.0, out-of-range l, astronomical hue)
        for &l in &[-0.25, 0.0, 0.08, 0.5, 0.75, 1.0, 1.5] {
            for &c in &[-0.1, 0.0] {
                for &h in &[0.0, 2.5, 1.0e18] {
                    colors.push(OklchColor::new(l, c, h, 0.75));
                }
            }
        }
        // 64 chromatic colors (in-gamut & out-of-gamut) repeated twice with different alphas to stress collisions
        for i in 0..64u32 {
            let l = 0.1 + (i as f64 / 64.0) * 0.85;
            let c = 0.02 + ((i % 7) as f64) * 0.045;
            let h = (i as f64) * 0.37;
            colors.push(OklchColor::new(l, c, h, 1.0));
            colors.push(OklchColor::new(l, c, h, 0.35));
            colors.push(OklchColor::new(l, c, h, -0.1));
            colors.push(OklchColor::new(l, c, h, 1.4));
        }
        // Replay sequence to exercise both 1-entry hot register and 32-entry table hits
        for _pass in 0..2 {
            for &col in &colors {
                let ref_lin = oklch_to_linear_srgb_clamped(col).expect("ref");
                let cached = cache.resolve(col).expect("cached");
                assert_eq!(
                    [cached.r as f32, cached.g as f32, cached.b as f32, cached.a as f32],
                    [ref_lin.r as f32, ref_lin.g as f32, ref_lin.b as f32, ref_lin.a as f32],
                    "color mismatch for {col:?}"
                );
                assert_eq!(cached.r.to_bits(), ref_lin.r.to_bits(), "f64 r bits mismatch for {col:?}");
                assert_eq!(cached.g.to_bits(), ref_lin.g.to_bits(), "f64 g bits mismatch for {col:?}");
                assert_eq!(cached.b.to_bits(), ref_lin.b.to_bits(), "f64 b bits mismatch for {col:?}");
                assert_eq!(cached.a.to_bits(), ref_lin.a.to_bits(), "f64 a bits mismatch for {col:?}");
            }
        }
        // Non-finite rejection on both achromatic, miss, and cached-key-with-NaN-alpha paths
        let seed_col = OklchColor::new(0.62, 0.12, 3.2, 1.0);
        let _ = cache.resolve(seed_col).unwrap();
        assert_eq!(
            cache.resolve(OklchColor::new(0.62, 0.12, 3.2, f64::NAN)).unwrap_err(),
            VuxError::NonFiniteInput
        );
        assert_eq!(
            cache.resolve(OklchColor::new(0.5, 0.0, f64::INFINITY, 1.0)).unwrap_err(),
            VuxError::NonFiniteInput
        );
        assert_eq!(
            cache.resolve(OklchColor::new(f64::NAN, 0.1, 1.0, 1.0)).unwrap_err(),
            VuxError::NonFiniteInput
        );
    }

    #[test]
    fn adversarial_collect_bsp_order_straddling_and_heap_bitset_5000() {
        // 5,000 primitives > 4,096 inline threshold exercises Heap SeenBitset AND straddling duplicates.
        let mut prims = Vec::with_capacity(5000);
        for i in 0..5000u32 {
            let x = (i % 100) as f64 * 2.0;
            let y = (i / 100) as f64 * 2.0;
            // Make every 20th primitive huge so it straddles BSP split planes (forces has_dup == true!)
            let half = if i % 20 == 0 { 25.0 } else { 0.8 };
            prims.push(RenderPrimitive {
                id: i,
                dom_node_id: i,
                geom: PrimitiveGeom::Sphere {
                    center: Vec3::new(x, y, 0.0),
                    radius: half,
                },
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: Vec3::new(x - half, y - half, -half),
                    max: Vec3::new(x + half, y + half, half),
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(OklchColor::new(0.5, 0.0, 0.0, 1.0)),
                    stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
                    stroke_width: 0.0,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
        }
        let bsp = RenderBsp3D::build_static(&prims, 2.5).expect("bsp 5k");
        let cam = Camera3D {
            eye: Vec3::new(100.0, 50.0, 80.0),
            target: Vec3::new(100.0, 50.0, 0.0),
            up: Vec3::Y,
            fov_y_rad: PI / 3.0,
            z_near: 0.5,
            z_far: 2000.0,
            zoom: 1.0,
            orthographic: false,
        };
        let vp = Viewport::new(640, 480, 1.0, 8);
        let mut inp = RenderInput::new(&prims, &[], &[], cam, vp);
        inp.bsp = Some(&bsp);

        let (btf, d1) = collect_bsp_order(&inp, BspTraverseOrder::BackToFront);
        let (ftb, d2) = collect_bsp_order(&inp, BspTraverseOrder::FrontToBack);
        assert_eq!(d1, d2);
        assert_eq!(btf.len(), 5000);
        assert_eq!(ftb.len(), 5000);

        // Compare against naive reference deduplication on raw BSP stream
        let mut raw_btf = Vec::new();
        bsp.as_slice()
            .traverse_f64_with_stats(cam.eye, BspTraverseOrder::BackToFront, |idx| {
                raw_btf.push(idx as usize);
            });
        assert!(raw_btf.len() > 5000, "test scene must produce straddling duplicates");
        let mut ref_seen = alloc::vec![false; 5000];
        let mut ref_btf = Vec::with_capacity(5000);
        for &idx in raw_btf.iter().rev() {
            if !ref_seen[idx] {
                ref_seen[idx] = true;
                ref_btf.push(idx);
            }
        }
        ref_btf.reverse();
        assert_eq!(btf, ref_btf, "BTF deduplicated order diverged from reference!");

        let mut raw_ftb = Vec::new();
        bsp.as_slice()
            .traverse_f64_with_stats(cam.eye, BspTraverseOrder::FrontToBack, |idx| {
                raw_ftb.push(idx as usize);
            });
        let mut ref_seen_f = alloc::vec![false; 5000];
        let mut ref_ftb = Vec::with_capacity(5000);
        for &idx in &raw_ftb {
            if !ref_seen_f[idx] {
                ref_seen_f[idx] = true;
                ref_ftb.push(idx);
            }
        }
        assert_eq!(ftb, ref_ftb, "FTB deduplicated order diverged from reference!");
    }
}
