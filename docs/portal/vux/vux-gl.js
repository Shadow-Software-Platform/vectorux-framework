// VectorUX Unified 0-Byte Z-Buffer WebGL2 Rendering Engine (DIR-01 / DIR-05 / ADR-06 / ADR-13)
// Single <canvas>, DEPTH_BITS === 0, STENCIL_BITS === 0, zero bitmap fonts, zero <img>, zero HTML UI.

const TEX_W = 512;

function compileShader(gl, type, src) {
  const sh = gl.createShader(type);
  gl.shaderSource(sh, src);
  gl.compileShader(sh);
  if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
    throw new Error('VectorUX GLSL compile error: ' + gl.getShaderInfoLog(sh));
  }
  return sh;
}

function linkProgram(gl, vs, fs) {
  const p = gl.createProgram();
  gl.attachShader(p, compileShader(gl, gl.VERTEX_SHADER, vs));
  gl.attachShader(p, compileShader(gl, gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    throw new Error('VectorUX GLSL link error: ' + gl.getProgramInfoLog(p));
  }
  return p;
}

const FSQ_VS = `#version 300 es
precision highp float;
out vec2 v_uv;
void main() {
  vec2 p = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
  v_uv = p * 0.5 + 0.5;
  gl_Position = vec4(p, 0.0, 1.0);
}
`;

// PASS 0: Analytical SDF Iso-Field + Drafting Grid Ambient Backdrop (inner pages & fallback)
const AMBIENT_BG_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform float u_time;
uniform vec2  u_res;
uniform float u_light;
uniform float u_scroll;
uniform float u_reveal_x;
uniform float u_mode;
out vec4 fragColor;

float hashBg(vec2 p) {
  p = fract(p * vec2(234.34, 435.345));
  p += dot(p, p + 34.23);
  return fract(p.x * p.y);
}

void main() {
  vec2 uv = gl_FragCoord.xy / max(u_res, vec2(1.0));
  vec2 p = (gl_FragCoord.xy - 0.5 * u_res) / max(min(u_res.x, u_res.y), 1.0);
  p.y -= u_scroll * 0.25;

  vec3 bgDark = vec3(0.0157, 0.0275, 0.0588);   // #04070f
  vec3 bgLight = vec3(0.9333, 0.9490, 0.9686);  // #eef2f7
  vec3 bg = mix(bgDark, bgLight, u_light);

  vec3 cCyan = mix(vec3(0.220, 0.741, 0.973), vec3(0.008, 0.518, 0.780), u_light);
  vec3 cEm   = mix(vec3(0.204, 0.827, 0.600), vec3(0.020, 0.588, 0.412), u_light);

  // Exact docs/portal/ambient-shader.js formula (blended at 0.48 alpha over bg on inner pages!)
  float d1 = length(p - vec2(0.45 * sin(u_time * 0.18), 0.25 * cos(u_time * 0.14))) - 0.36;
  float d2 = length(p + vec2(0.52 * cos(u_time * 0.13), 0.30 * sin(u_time * 0.16))) - 0.28;
  float s = min(d1, d2);
  float isoExact = smoothstep(0.012, 0.0, abs(fract(s * 8.0 - u_time * 0.08) - 0.5) - 0.465);
  float isoThin  = smoothstep(0.468, 0.496, abs(fract(s * 6.0 - u_time * 0.05) - 0.5));

  float gx = smoothstep(0.485, 0.5, abs(fract(uv.x * 24.0) - 0.5));
  float gy = smoothstep(0.485, 0.5, abs(fract(uv.y * 14.0 - u_scroll * 0.5) - 0.5));
  float grid = max(gx, gy) * 0.16;

  vec3 col = bg;
  if (u_mode > 0.5) {
    // Inner documentation pages: exact ambient-shader.js oceanic teal field + crisp dark drafting rings (opacity: 0.48)
    vec3 ambCol = bg + cCyan * (isoExact * 0.18 + grid * 0.35) + cEm * (smoothstep(0.45, 0.0, abs(s)) * 0.06);
    col = mix(bg, ambCol, 0.48);
  } else {
    // Home 3D stage: deep obsidian space + subtle twinkling analytical starfield matching prod_home.png
    vec2 sg = floor(gl_FragCoord.xy / 44.0);
    vec2 sf = fract(gl_FragCoord.xy / 44.0) - 0.5;
    float r = hashBg(sg);
    if (r > 0.905) {
      vec2 j = (vec2(hashBg(sg + 7.1), hashBg(sg + 19.3)) - 0.5) * 0.65;
      float st = smoothstep(0.10, 0.01, length(sf - j)) * (0.28 + 0.45 * fract(r * 37.0));
      col += mix(vec3(0.55, 0.80, 1.0), vec3(0.06, 0.25, 0.45), u_light) * st;
    }
  }

  // X-Ray side: crisp architectural drafting grid + SDF field contours
  if (u_reveal_x > 0.5 && gl_FragCoord.x <= u_reveal_x) {
    float fgx = smoothstep(0.472, 0.5, abs(fract(gl_FragCoord.x / 48.0) - 0.5));
    float fgy = smoothstep(0.472, 0.5, abs(fract((u_res.y - gl_FragCoord.y + u_scroll * 600.0) / 48.0) - 0.5));
    float fgrid = max(fgx, fgy);
    vec3 xBg = mix(vec3(0.010, 0.022, 0.048), vec3(0.90, 0.94, 0.98), u_light);
    col = xBg + cCyan * (fgrid * 0.16 + isoThin * 0.24) + cEm * (smoothstep(0.32, 0.0, abs(s)) * 0.055);
  }
  fragColor = vec4(col, 1.0);
}
`;

// PASS 1: Analytical 2D SDF Boxes / Rounded Rects / Circles / Borders / Gradients + Barycentric X-Ray
// Per-instance attributes (24 floats = 96 B per box):
//   loc 1: a_rect     (x, y, w, h) in CSS px
//   loc 2: a_style    (radius, borderW, gradMode, flags)
//   loc 3: a_fill_a   (r, g, b, a)
//   loc 4: a_fill_b   (r, g, b, a)
//   loc 5: a_border   (r, g, b, a)
//   loc 6: a_meta     (layerId, glowPx, dashPeriod, cornerMask)
const SDF_BOX_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_corner;   // [0..1]^2 quad corners
layout(location = 1) in vec4 a_rect;
layout(location = 2) in vec4 a_style;
layout(location = 3) in vec4 a_fill_a;
layout(location = 4) in vec4 a_fill_b;
layout(location = 5) in vec4 a_border;
layout(location = 6) in vec4 a_meta;

uniform vec2 u_css_res;

out vec2 v_local;
out vec2 v_size;
out vec4 v_style;
out vec4 v_fill_a;
out vec4 v_fill_b;
out vec4 v_border;
out vec4 v_meta;
out vec3 v_bary;

void main() {
  float pad = max(2.0, a_meta.y + 1.5);
  vec2 ext = a_rect.zw + vec2(pad * 2.0);
  vec2 pos = a_rect.xy - vec2(pad) + a_corner * ext;
  v_local = (a_corner * ext) - vec2(pad) - a_rect.zw * 0.5;
  v_size = a_rect.zw;
  v_style = a_style;
  v_fill_a = a_fill_a;
  v_fill_b = a_fill_b;
  v_border = a_border;
  v_meta = a_meta;
  // Exact triangle barycentric coordinates for the 2-triangle quad (0..1, 1..0, diag)
  vec2 u = a_corner;
  v_bary = vec3(u.x, u.y, abs(u.x - u.y));
  vec2 ndc = vec2(
    (pos.x / max(u_css_res.x, 1.0)) * 2.0 - 1.0,
    1.0 - (pos.y / max(u_css_res.y, 1.0)) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
}
`;

const SDF_BOX_FS = `#version 300 es
precision highp float;
in vec2 v_local;
in vec2 v_size;
in vec4 v_style;
in vec4 v_fill_a;
in vec4 v_fill_b;
in vec4 v_border;
in vec4 v_meta;
in vec3 v_bary;

uniform float u_dpr;
uniform float u_reveal_x;
uniform float u_light;
uniform float u_no_xray;

out vec4 fragColor;

float sdRoundedRect(vec2 p, vec2 halfSz, float r) {
  float rr = clamp(r, 0.0, min(halfSz.x, halfSz.y));
  vec2 q = abs(p) - (halfSz - vec2(rr));
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - rr;
}

void main() {
  // Hoist screen-space derivatives outside branches!
  vec2 fwL = max(fwidth(v_local), vec2(1e-4));
  float aa = max(0.5 / max(u_dpr, 1.0), 0.5 * (fwL.x + fwL.y));
  vec2 uv = (v_local + v_size * 0.5) / max(v_size, vec2(1.0));
  vec2 fwU = max(fwidth(uv), vec2(1e-5));

  vec2 hs = v_size * 0.5;
  float rad = v_style.x;
  float bw = v_style.y;
  float gradMode = v_style.z;
  float flags = v_style.w; // 0=box, 1=border-bottom only, 2=border-left only, 3=border-top only, 4=circle/ring

  float d = sdRoundedRect(v_local, hs, rad);
  float fillAlpha = 1.0 - smoothstep(-aa, aa, d);

  // Gradient mix
  float gT = (gradMode < 0.5) ? 0.0 : ((gradMode < 1.5) ? clamp(uv.x, 0.0, 1.0) : clamp(uv.y, 0.0, 1.0));
  vec4 fillCol = mix(v_fill_a, v_fill_b, gT);

  // Border evaluation
  float borderAlpha = 0.0;
  if (bw > 0.01) {
    if (flags < 0.5) {
      float innerD = d + bw;
      float outerM = 1.0 - smoothstep(-aa, aa, d);
      float innerM = smoothstep(-aa, aa, innerD);
      borderAlpha = outerM * innerM;
    } else if (flags < 1.5) {
      // Bottom border hairline
      float dy = (hs.y - v_local.y);
      borderAlpha = fillAlpha * (1.0 - smoothstep(bw - aa, bw + aa, dy)) * step(0.0, dy);
    } else if (flags < 2.5) {
      // Left border accent bar
      float dx = (v_local.x + hs.x);
      borderAlpha = fillAlpha * (1.0 - smoothstep(bw - aa, bw + aa, dx)) * step(0.0, dx);
    } else if (flags < 3.5) {
      // Top border hairline
      float dy = (v_local.y + hs.y);
      borderAlpha = fillAlpha * (1.0 - smoothstep(bw - aa, bw + aa, dy)) * step(0.0, dy);
    } else {
      // Soft SDF ring
      float innerD = d + bw;
      borderAlpha = (1.0 - smoothstep(-aa, aa, d)) * smoothstep(-aa, aa, innerD);
    }
  }

  // Optional outer analytical SDF glow
  float glowPx = v_meta.y;
  float glowA = 0.0;
  if (glowPx > 0.1 && d > 0.0) {
    glowA = exp(-d / (glowPx * 0.48)) * 0.34 * max(v_border.a, v_fill_a.a);
  }

  bool inXray = (u_no_xray < 0.5) && (u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x);

  if (!inXray) {
    vec3 col = fillCol.rgb;
    float a = fillCol.a * fillAlpha;
    if (borderAlpha > 0.001 && v_border.a > 0.001) {
      float ba = borderAlpha * v_border.a;
      col = mix(col, v_border.rgb, ba / max(a + ba * (1.0 - a), 1e-4));
      a = ba + a * (1.0 - ba);
    }
    if (glowA > 0.002) {
      vec3 gc = (v_border.a > 0.01) ? v_border.rgb : fillCol.rgb;
      float ga = glowA * (1.0 - fillAlpha);
      col = mix(col, gc, ga / max(a + ga, 1e-4));
      a = max(a, ga);
    }
    if (a < 0.002) discard;
    fragColor = vec4(col, a);
  } else {
    // X-RAY VECTOR ANATOMY: expose exact 2-triangle barycentric mesh + analytical SDF contour + corner arcs
    if (d > 1.5) discard;
    float pxEdge = max(1.0, u_dpr * 0.95);
    float contour = 1.0 - smoothstep(0.0, aa * 1.65, abs(d));
    // Exact diagonal split of the 2-triangle barycentric quad (v_bary.z == 0 along diagonal u.x == u.y)
    float diagDistPx = abs(uv.x - uv.y) / max(length(fwU), 1e-5);
    float diagWire = (1.0 - smoothstep(0.0, pxEdge * 1.15, diagDistPx)) * fillAlpha * step(18.0, min(v_size.x, v_size.y));
    // Analytical interior SDF iso-contour ring at -6px
    float isoRing = (1.0 - smoothstep(0.0, aa * 1.35, abs(d + 5.5))) * fillAlpha * step(24.0, min(v_size.x, v_size.y));

    vec3 wireBase = mix(vec3(0.22, 0.78, 0.98), vec3(0.02, 0.44, 0.76), u_light);
    vec3 accentW  = mix(vec3(0.96, 0.65, 0.14), vec3(0.82, 0.42, 0.02), u_light);
    vec3 edgeC = (v_border.a > 0.25) ? mix(wireBase, v_border.rgb, 0.45) : wireBase;
    if (v_meta.x > 1.5) edgeC = mix(edgeC, accentW, 0.45);

    float wireInk = clamp(contour * 0.92 + diagWire * 0.34 + isoRing * 0.22, 0.0, 1.0);
    float subtleFill = fillAlpha * fillCol.a * 0.12;
    float outA = clamp(max(wireInk * 0.90, subtleFill), 0.0, 0.96);
    if (outA < 0.008) discard;
    vec3 outCol = mix(fillCol.rgb * 0.55 + wireBase * 0.18, edgeC, clamp(wireInk / max(outA, 0.05), 0.0, 1.0));
    fragColor = vec4(outCol, outA);
  }
}
`;

// PASS 2: Analytical Vector Triangles (SVG figures, Archify blueprints, Course Labs, 3D Worlds, Math strokes)
// Per-vertex (14 floats = 56 B):
//   loc 0: a_pos    (x, y, z)
//   loc 1: a_normal (nx, ny, nz)
//   loc 2: a_color  (r, g, b, a)
//   loc 3: a_bary   (bx, by, bz)
//   loc 4: a_meta   (kind, layer)  kind: 0=flat2D, 1=fresnel3D, 2=holoIso3D, 3=thermal3D, 4=matte3D
const VEC_TRI_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;
layout(location = 3) in vec3 a_bary;
layout(location = 4) in vec2 a_meta;

uniform mat4 u_mvp;

out vec3 v_world;
out vec3 v_normal;
out vec4 v_color;
out vec3 v_bary;
out vec2 v_meta;

void main() {
  v_world = a_pos;
  v_normal = a_normal;
  v_color = a_color;
  v_bary = a_bary;
  v_meta = a_meta;
  gl_Position = u_mvp * vec4(a_pos, 1.0);
}
`;

const VEC_TRI_FS = `#version 300 es
precision highp float;
in vec3 v_world;
in vec3 v_normal;
in vec4 v_color;
in vec3 v_bary;
in vec2 v_meta;

uniform vec3  u_eye;
uniform float u_time;
uniform float u_reveal_x;
uniform float u_light;
uniform float u_wire_force;
uniform float u_no_xray;

out vec4 fragColor;

void main() {
  vec3 fw = max(fwidth(v_bary), vec3(1e-5));
  vec3 edgeS = smoothstep(vec3(0.0), fw * 1.25, v_bary);
  float wire = 1.0 - min(min(edgeS.x, edgeS.y), edgeS.z);

  bool inXray = (u_no_xray < 0.5) && ((u_wire_force > 0.5) || ((u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x)));
  int kind = int(v_meta.x + 0.5);

  vec3 col = v_color.rgb;
  float alpha = v_color.a;

  if (kind >= 1 && kind <= 4) {
    vec3 N = normalize(v_normal);
    vec3 V = normalize(u_eye - v_world);
    float ndv = clamp(abs(dot(N, V)), 0.0, 1.0);
    float fresnel = pow(1.0 - ndv, 2.3);
    float iso = smoothstep(0.45, 0.495, abs(fract(v_world.y * 1.8 - u_time * 0.45) - 0.5));
    vec3 cCyan = vec3(0.22, 0.74, 0.97);
    vec3 cEm   = vec3(0.20, 0.83, 0.60);
    vec3 cAmb  = vec3(0.96, 0.62, 0.04);

    if (kind == 1) {
      // Exact home-3d.js Fresnel SDF manifold shader
      vec3 cDeep = mix(vec3(0.03, 0.14, 0.28), vec3(0.06, 0.28, 0.48), u_light);
      col = mix(cDeep, cCyan, 0.38 + 0.42 * ndv) + cCyan * fresnel * 1.42 + cEm * iso * 0.75;
    } else if (kind == 2) {
      // Holo Iso-Field
      col = vec3(0.02, 0.09, 0.18) + cEm * (fresnel * 1.4 + iso * 0.95) + cCyan * wire * 0.65;
    } else if (kind == 3) {
      // Thermal Spec
      col = mix(vec3(0.06, 0.08, 0.24), cAmb, fresnel * 1.15) + cCyan * (1.0 - fresnel) * 0.35 + vec3(1.0, 0.85, 0.45) * iso * 0.8;
    } else {
      // Matte 3D (crates / voxels / chassis)
      float lit = 0.42 + 0.58 * max(dot(N, normalize(vec3(0.5, 0.75, 0.6))), 0.0);
      col = v_color.rgb * lit + v_color.rgb * fresnel * 0.75;
    }
  }

  if (inXray) {
    vec3 wireInk = mix(v_color.rgb * 1.2 + vec3(0.10, 0.28, 0.40), vec3(0.04, 0.38, 0.72), u_light * 0.45);
    if (kind >= 1) {
      wireInk = mix(vec3(0.22, 0.78, 0.98), vec3(0.96, 0.64, 0.08), clamp(v_meta.y * 0.35, 0.0, 1.0));
    }
    float outA = clamp(wire * 0.92 + alpha * 0.12, 0.0, 0.98);
    if (outA < 0.015) discard;
    fragColor = vec4(mix(col * 0.45, wireInk, clamp(wire * 1.2, 0.0, 1.0)), outA);
    return;
  }

  if (alpha < 0.002) discard;
  fragColor = vec4(col, alpha);
}
`;

// PASS 3: Public-Domain Lengyel/Slug Banded Quadratic Bezier GPU Glyph Renderer (ADR-06, DIR-01)
// Zero bitmap font textures! Evaluates exact quadratic roots per pixel + live Bezier outline X-Ray!
// Per-instance attributes (18 floats = 72 B per glyph):
//   loc 1: a_rect     (x, y, w, h) screen quad in CSS px
//   loc 2: a_bbox     (minx, miny, maxx, maxy) in em space
//   loc 3: a_slug     (curveStart, bandBase, indexBase, curveCount)
//   loc 4: a_col_a    (r, g, b, a) left/primary color
//   loc 5: a_col_b    (r, g, b, a) right/gradient color
const SLUG_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_corner;   // [0..1]^2
layout(location = 1) in vec4 a_rect;     // x, y (top-left of padded bbox), w, h
layout(location = 2) in vec4 a_bbox;     // em minx, miny, maxx, maxy (padded)
layout(location = 3) in vec4 a_slug;     // curveStart, bandBase, indexBase, curveCount
layout(location = 4) in vec4 a_col_a;
layout(location = 5) in vec4 a_col_b;

uniform vec2 u_css_res;

out vec2 v_em;
out vec4 v_bbox;
out vec4 v_slug;
out vec4 v_color;
out vec2 v_uv;

void main() {
  vec2 pos = a_rect.xy + a_corner * a_rect.zw;
  // Screen Y is down, em Y is up!
  v_em = vec2(
    mix(a_bbox.x, a_bbox.z, a_corner.x),
    mix(a_bbox.w, a_bbox.y, a_corner.y)
  );
  v_bbox = a_bbox;
  v_slug = a_slug;
  v_color = mix(a_col_a, a_col_b, a_corner.x);
  v_uv = a_corner;
  vec2 ndc = vec2(
    (pos.x / max(u_css_res.x, 1.0)) * 2.0 - 1.0,
    1.0 - (pos.y / max(u_css_res.y, 1.0)) * 2.0
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
}
`;

const SLUG_FS = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

in vec2 v_em;
in vec4 v_bbox;
in vec4 v_slug;
in vec4 v_color;
in vec2 v_uv;

uniform sampler2D u_slug_curves;
uniform sampler2D u_slug_bands;
uniform int   u_band_header_count;
uniform float u_reveal_x;
uniform float u_light;
uniform float u_no_xray;

out vec4 fragColor;

vec4 fetchTexel(sampler2D tex, int idx) {
  return texelFetch(tex, ivec2(idx & 511, idx >> 9), 0);
}

int fetchSlugIndex(int idxSlot) {
  vec4 pack = fetchTexel(u_slug_bands, u_band_header_count + (idxSlot >> 2));
  int lane = idxSlot & 3;
  float v = (lane == 0) ? pack.x : ((lane == 1) ? pack.y : ((lane == 2) ? pack.z : pack.w));
  return int(v + 0.5);
}

// Fast exact distance from origin (0,0) to quadratic Bezier (p0, p1, p2) via 2-step Newton/segment approximation
float distQuadOrigin(vec2 p0, vec2 p1, vec2 p2) {
  // Sample midpoint & segment distances for crisp GPU Bezier curve X-Ray stroke
  vec2 m = 0.25 * p0 + 0.5 * p1 + 0.25 * p2;
  vec2 d1 = m - p0;
  float t1 = clamp(-dot(p0, d1) / max(dot(d1, d1), 1e-8), 0.0, 1.0);
  float dist1 = length(p0 + d1 * t1);
  vec2 d2 = p2 - m;
  float t2 = clamp(-dot(m, d2) / max(dot(d2, d2), 1e-8), 0.0, 1.0);
  float dist2 = length(m + d2 * t2);
  return min(dist1, dist2);
}

void main() {
  // Hoist screen-space derivatives strictly outside all branches!
  vec2 emDeriv = max(abs(vec2(dFdx(v_em.x), dFdy(v_em.y))), vec2(1e-5));
  vec2 pxScale = 1.0 / emDeriv;
  vec2 fwUv = max(fwidth(v_uv), vec2(1e-4));

  int curveStart = int(v_slug.x + 0.5);
  int bandBase   = int(v_slug.y + 0.5);
  int indexBase  = int(v_slug.z + 0.5);
  int curveCount = int(v_slug.w + 0.5);
  if (curveCount <= 0) discard;

  // Recover unpadded glyph bbox from v_bbox (padded by 0.06 em)
  vec2 gMin = v_bbox.xy + vec2(0.06);
  vec2 gMax = v_bbox.zw - vec2(0.06);
  vec2 span = max(gMax - gMin, vec2(1e-4));

  bool inXray = (u_no_xray < 0.5) && (u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x);

  // Horizontal band (+X ray)
  int hBand = clamp(int(floor(((v_em.y - gMin.y) / span.y) * 8.0)), 0, 7);
  vec4 bh = fetchTexel(u_slug_bands, bandBase + hBand);
  int hOff = int(bh.x + 0.5);
  int hCnt = int(bh.y + 0.5);

  float xcov = 0.0;
  float xwgt = 0.0;
  float minOutlinePx = 1e6;
  float minKnotPx = 1e6;

  for (int i = 0; i < hCnt; ++i) {
    int cIdx = fetchSlugIndex(indexBase + hOff + i);
    int tIdx = (curveStart + cIdx) * 2;
    vec4 t0 = fetchTexel(u_slug_curves, tIdx);
    vec4 t1 = fetchTexel(u_slug_curves, tIdx + 1);
    vec2 p0 = t0.xy - v_em;
    vec2 p1 = t0.zw - v_em;
    vec2 p2 = t1.xy - v_em;

    if (inXray) {
      float dEm = distQuadOrigin(p0, p1, p2);
      minOutlinePx = min(minOutlinePx, dEm * min(pxScale.x, pxScale.y));
      float dk = min(length(p0 * pxScale), min(length(p2 * pxScale), length(p1 * pxScale) * 1.15));
      minKnotPx = min(minKnotPx, dk);
    } else if (max(p0.x, max(p1.x, p2.x)) * pxScale.x < -0.75) {
      break;
    }

    uint code = ((p0.y > 0.0) ? 2u : 0u) + ((p1.y > 0.0) ? 4u : 0u) + ((p2.y > 0.0) ? 8u : 0u);
    if (code == 0u || code == 14u) continue;

    vec2 a = p0 - 2.0 * p1 + p2;
    vec2 b = p0 - p1;
    float tRoot1 = -1.0;
    float tRoot2 = -1.0;
    if (abs(a.y) > 1e-6) {
      float ra = 1.0 / a.y;
      float disc = sqrt(max(b.y * b.y - a.y * p0.y, 0.0));
      tRoot1 = (b.y - disc) * ra;
      tRoot2 = (b.y + disc) * ra;
    } else if (abs(b.y) > 1e-6) {
      tRoot1 = p0.y / (2.0 * b.y);
      tRoot2 = tRoot1;
    }

    if (code == 2u || code == 6u || code == 4u || code == 10u) {
      float tr = clamp(tRoot1, 0.0, 1.0);
      float x1 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      xcov += clamp(x1 * pxScale.x + 0.5, 0.0, 1.0);
      xwgt = max(xwgt, clamp(1.0 - abs(x1) * pxScale.x * 2.0, 0.0, 1.0));
    }
    if (code == 8u || code == 12u || code == 4u || code == 10u) {
      float tr = clamp(tRoot2, 0.0, 1.0);
      float x2 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      xcov -= clamp(x2 * pxScale.x + 0.5, 0.0, 1.0);
      xwgt = max(xwgt, clamp(1.0 - abs(x2) * pxScale.x * 2.0, 0.0, 1.0));
    }
  }

  // Vertical band (+Y ray, swapped axes & flipped winding sign)
  int vBand = clamp(int(floor(((v_em.x - gMin.x) / span.x) * 8.0)), 0, 7);
  vec4 bv = fetchTexel(u_slug_bands, bandBase + 8 + vBand);
  int vOff = int(bv.x + 0.5);
  int vCnt = int(bv.y + 0.5);

  float ycov = 0.0;
  float ywgt = 0.0;

  for (int i = 0; i < vCnt; ++i) {
    int cIdx = fetchSlugIndex(indexBase + vOff + i);
    int tIdx = (curveStart + cIdx) * 2;
    vec4 t0 = fetchTexel(u_slug_curves, tIdx);
    vec4 t1 = fetchTexel(u_slug_curves, tIdx + 1);
    vec2 q0 = t0.xy - v_em;
    vec2 q1 = t0.zw - v_em;
    vec2 q2 = t1.xy - v_em;

    if (inXray) {
      float dEm = distQuadOrigin(q0, q1, q2);
      minOutlinePx = min(minOutlinePx, dEm * min(pxScale.x, pxScale.y));
    }

    vec2 p0 = q0.yx;
    vec2 p1 = q1.yx;
    vec2 p2 = q2.yx;
    if (!inXray && max(p0.x, max(p1.x, p2.x)) * pxScale.y < -0.75) {
      break;
    }

    uint code = ((p0.y > 0.0) ? 2u : 0u) + ((p1.y > 0.0) ? 4u : 0u) + ((p2.y > 0.0) ? 8u : 0u);
    if (code == 0u || code == 14u) continue;

    vec2 a = p0 - 2.0 * p1 + p2;
    vec2 b = p0 - p1;
    float tRoot1 = -1.0;
    float tRoot2 = -1.0;
    if (abs(a.y) > 1e-6) {
      float ra = 1.0 / a.y;
      float disc = sqrt(max(b.y * b.y - a.y * p0.y, 0.0));
      tRoot1 = (b.y - disc) * ra;
      tRoot2 = (b.y + disc) * ra;
    } else if (abs(b.y) > 1e-6) {
      tRoot1 = p0.y / (2.0 * b.y);
      tRoot2 = tRoot1;
    }

    if (code == 2u || code == 6u || code == 4u || code == 10u) {
      float tr = clamp(tRoot1, 0.0, 1.0);
      float x1 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      ycov -= clamp(x1 * pxScale.y + 0.5, 0.0, 1.0);
      ywgt = max(ywgt, clamp(1.0 - abs(x1) * pxScale.y * 2.0, 0.0, 1.0));
    }
    if (code == 8u || code == 12u || code == 4u || code == 10u) {
      float tr = clamp(tRoot2, 0.0, 1.0);
      float x2 = (a.x * tr - 2.0 * b.x) * tr + p0.x;
      ycov += clamp(x2 * pxScale.y + 0.5, 0.0, 1.0);
      ywgt = max(ywgt, clamp(1.0 - abs(x2) * pxScale.y * 2.0, 0.0, 1.0));
    }
  }

  float wSum = xwgt + ywgt;
  float cov = (wSum > 1e-4)
    ? clamp(abs(xcov * xwgt + ycov * ywgt) / wSum, 0.0, 1.0)
    : clamp(0.5 * (abs(xcov) + abs(ycov)), 0.0, 1.0);

  if (!inXray) {
    // Crisp optical stem weight boost for ultra-legible small body copy (11-16px)
    float emPx = min(pxScale.x, pxScale.y);
    float gamma = mix(0.86, 1.0, smoothstep(11.0, 26.0, emPx));
    float a = pow(cov, gamma) * v_color.a;
    if (a < 0.008) discard;
    fragColor = vec4(v_color.rgb, a);
  } else {
    // X-RAY QUADRATIC BEZIER GLYPH ANATOMY: glowing curve outline + control knots + em box
    float emPx = min(pxScale.x, pxScale.y);
    float outline = 1.0 - smoothstep(0.45, 1.45, minOutlinePx);
    float knot = (1.0 - smoothstep(1.1, 2.3, minKnotPx)) * smoothstep(16.0, 28.0, emPx);
    // Subtle glyph bounding-box hairline on headlines
    vec2 boxD = min(v_uv, 1.0 - v_uv) / fwUv;
    float boxWire = (1.0 - smoothstep(0.0, 1.15, min(boxD.x, boxD.y))) * smoothstep(20.0, 34.0, emPx) * 0.28;

    vec3 curveCol = mix(vec3(0.22, 0.84, 1.0), vec3(0.02, 0.48, 0.80), u_light);
    vec3 knotCol  = mix(vec3(0.98, 0.72, 0.14), vec3(0.85, 0.42, 0.02), u_light);
    vec3 tintC = mix(curveCol, v_color.rgb, 0.35);

    float fillGhost = cov * 0.14;
    float ink = clamp(outline * 0.96 + knot * 0.95 + boxWire + fillGhost, 0.0, 1.0) * v_color.a;
    if (ink < 0.015) discard;
    vec3 outC = mix(tintC, knotCol, clamp(knot * 1.1, 0.0, 1.0));
    fragColor = vec4(outC, ink);
  }
}
`;

// PASS 4: Instanced 0-Byte Z-Buffer Anisotropic EWA 2D Gaussian Splat Plate Shader (ADR-13/14)
// Supports both flat 2D rects and 3D perspective planes (World 02 monoliths)!
const SPLAT2D_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_corner;   // [-1,+1]^2
layout(location = 1) in vec2 a_pos;      // splat center in plate pixels [0..W, 0..H]
layout(location = 2) in vec3 a_cov;      // sx, sy, theta (plate px, rad)
layout(location = 3) in vec4 a_rgba;     // r, g, b, alpha

uniform vec2 u_plate_size;  // plate pixel dims (W, H)
uniform vec4 u_dst_rect;    // destination CSS rect (x, y, w, h)
uniform vec2 u_css_res;     // canvas CSS dims
uniform mat4 u_mvp;         // optional 3D MVP (identity/unused when u_use_3d < 0.5)
uniform float u_use_3d;     // 0 = 2D screen rect, 1 = 3D plane [-W/2..W/2, -H/2..H/2]

out vec2 v_local;
out vec3 v_prec;
out vec4 v_rgba;
out float v_aniso;

void main() {
  float sx = max(0.28, a_cov.x);
  float sy = max(0.28, a_cov.y);
  float th = a_cov.z;
  float ct = cos(th);
  float st = sin(th);

  float isx2 = 1.0 / (sx * sx);
  float isy2 = 1.0 / (sy * sy);
  v_prec = vec3(
    ct * ct * isx2 + st * st * isy2,
    ct * st * (isx2 - isy2),
    st * st * isx2 + ct * ct * isy2
  );

  float rx = min(480.0, 3.05 * sqrt(sx * sx * ct * ct + sy * sy * st * st));
  float ry = min(480.0, 3.05 * sqrt(sx * sx * st * st + sy * sy * ct * ct));
  vec2 off = vec2(a_corner.x * rx, a_corner.y * ry);
  v_local = off;
  v_rgba = a_rgba;
  v_aniso = clamp((max(sx, sy) / max(0.28, min(sx, sy)) - 1.0) / 3.5, 0.0, 1.0);

  vec2 uv = (a_pos + off) / max(u_plate_size, vec2(1.0));
  if (u_use_3d > 0.5) {
    vec3 p3 = vec3((uv.x - 0.5) * u_dst_rect.z, (0.5 - uv.y) * u_dst_rect.w, 0.0);
    gl_Position = u_mvp * vec4(p3, 1.0);
  } else {
    vec2 cssPos = u_dst_rect.xy + uv * u_dst_rect.zw;
    vec2 ndc = vec2(
      (cssPos.x / max(u_css_res.x, 1.0)) * 2.0 - 1.0,
      1.0 - (cssPos.y / max(u_css_res.y, 1.0)) * 2.0
    );
    gl_Position = vec4(ndc, 0.0, 1.0);
  }
}
`;

const SPLAT2D_FS = `#version 300 es
precision highp float;
in vec2  v_local;
in vec3  v_prec;
in vec4  v_rgba;
in float v_aniso;

uniform float u_reveal_x;
uniform float u_wire_force;
uniform float u_no_xray;

out vec4 fragColor;

void main() {
  float q = v_prec.x * v_local.x * v_local.x
          + 2.0 * v_prec.y * v_local.x * v_local.y
          + v_prec.z * v_local.y * v_local.y;
  if (q > 9.0) discard;

  float g = exp(-0.5 * q);
  float a = min(0.99, v_rgba.a * g);
  if (a < 0.003) discard;

  bool inXray = (u_no_xray < 0.5) && ((u_wire_force > 0.5) || ((u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x)));
  if (!inXray) {
    fragColor = vec4(v_rgba.rgb * a, a);
  } else {
    // Calibrated 1.45-sigma anisotropic Gaussian covariance ellipse X-Ray!
    float sigma = sqrt(q);
    float ring = smoothstep(1.08, 1.38, sigma) * (1.0 - smoothstep(1.44, 1.76, sigma));
    float core = exp(-q * 3.6);
    vec3 vivid = clamp(v_rgba.rgb * 1.28 + vec3(0.06, 0.12, 0.16), 0.0, 1.0);
    float xrayLift = max(v_rgba.a, smoothstep(0.015, 0.14, v_rgba.a) * 0.56);
    float outA = clamp(v_rgba.a * 0.14 * g + xrayLift * (0.82 * ring + 0.56 * core), 0.0, 0.96);
    vec3 outC = mix(vivid * 0.55, vivid * 1.18 + vec3(0.10, 0.22, 0.28), clamp(ring + core, 0.0, 1.0));
    fragColor = vec4(outC * outA, outA);
  }
}
`;

// PASS 5A: Flipper Zero 128x64 ST7567 Analytical Dot-Matrix LCD Shader (reads raw 1,024 B R8UI VRAM!)
const FLIPPER_LCD_VS = `#version 300 es
precision highp float;
layout(location = 0) in vec2 a_corner;
uniform vec4 u_dst_rect;
uniform vec2 u_css_res;
out vec2 v_uv;
void main() {
  v_uv = a_corner;
  vec2 pos = u_dst_rect.xy + a_corner * u_dst_rect.zw;
  vec2 ndc = vec2((pos.x / max(u_css_res.x, 1.0)) * 2.0 - 1.0, 1.0 - (pos.y / max(u_css_res.y, 1.0)) * 2.0);
  gl_Position = vec4(ndc, 0.0, 1.0);
}
`;

const FLIPPER_LCD_FS = `#version 300 es
precision highp float;
precision highp usampler2D;
in vec2 v_uv;
uniform usampler2D u_vram;   // 16 x 64 R8UI packed 1-bit VRAM (1,024 B exact!)
uniform float u_reveal_x;
out vec4 fragColor;

void main() {
  vec2 cellCoord = v_uv * vec2(128.0, 64.0);
  ivec2 px = clamp(ivec2(floor(cellCoord)), ivec2(0), ivec2(127, 63));
  vec2 f = fract(cellCoord) - 0.5;
  uint byteVal = texelFetch(u_vram, ivec2(px.x >> 3, px.y), 0).r;
  uint bit = (byteVal >> uint(7 - (px.x & 7))) & 1u;
  bool lit = (bit != 0u);

  // Analytical rounded-square LCD pixel SDF
  vec2 q = abs(f) - vec2(0.37);
  float dCell = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.06;
  float inside = 1.0 - smoothstep(-0.04, 0.04, dCell);

  bool inXray = (u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x);
  if (!inXray) {
    vec3 bgOrange = vec3(1.0, 0.565, 0.0);
    vec3 gridOrange = vec3(0.91, 0.502, 0.0);
    vec3 inkDark = vec3(0.071, 0.047, 0.024);
    vec3 col = lit ? mix(gridOrange, inkDark, inside) : mix(gridOrange, bgOrange, inside);
    fragColor = vec4(col, 1.0);
  } else {
    float ring = 1.0 - smoothstep(0.0, 0.09, abs(dCell));
    vec3 col = lit
      ? vec3(0.98, 0.62, 0.06) * (0.28 * inside + 0.92 * ring)
      : vec3(0.14, 0.36, 0.52) * (0.35 * ring);
    fragColor = vec4(vec3(0.02, 0.04, 0.07) + col, 1.0);
  }
}
`;

// PASS 5B: Atari 520STfm Live Web Hatari CRT Analytical Phosphor Beam Shader
const ATARI_CRT_FS = `#version 300 es
precision highp float;
in vec2 v_uv;
uniform sampler2D u_crt;
uniform float u_reveal_x;
uniform float u_time;
out vec4 fragColor;

void main() {
  // SDL2 Web Hatari uploads little-endian XRGB/BGRA bytes -> swizzle .bgr for exact Atari ST RGB palette!
  vec3 src = texture(u_crt, v_uv).bgr;
  float scan = 0.94 + 0.06 * sin(v_uv.y * 628.3185 + u_time * 1.5);
  bool inXray = (u_reveal_x > 0.5) && (gl_FragCoord.x <= u_reveal_x);
  if (!inXray) {
    fragColor = vec4(src * scan, 1.0);
  } else {
    // Analytical CRT phosphor Gaussian beam spots + 640x200 scanline vector grid
    vec2 cell = fract(v_uv * vec2(160.0, 100.0)) - 0.5;
    float r2 = dot(cell, cell) * 14.0;
    float gauss = exp(-0.5 * r2);
    float ring = smoothstep(0.32, 0.42, length(cell)) * (1.0 - smoothstep(0.42, 0.50, length(cell)));
    vec3 col = src * (gauss * 1.35 + ring * 0.45) + vec3(0.06, 0.22, 0.34) * ring * 0.35;
    fragColor = vec4(vec3(0.012, 0.024, 0.045) + col, 1.0);
  }
}
`;

async function inflateGzipBytes(buf) {
  const ds = new DecompressionStream('gzip');
  const stream = new Blob([buf]).stream().pipeThrough(ds);
  const ab = await new Response(stream).arrayBuffer();
  return new Uint8Array(ab);
}

export class VuxWebGlEngine {
  constructor(canvas, fontBank) {
    this.canvas = canvas;
    this.fontBank = fontBank;

    // STRICT DIR-01 / DIR-05: 0-Byte Hardware Z-Buffer (depth: false, stencil: false)
    const gl = canvas.getContext('webgl2', {
      alpha: false,
      depth: false,
      stencil: false,
      antialias: true,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    });
    if (!gl) throw new Error('WebGL2 context unavailable');
    this.gl = gl;
    this.depthBits = gl.getParameter(gl.DEPTH_BITS);
    this.stencilBits = gl.getParameter(gl.STENCIL_BITS);
    this.lastGlError = 0;

    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

    this.cssW = Math.max(320, window.innerWidth || 1280);
    this.cssH = Math.max(240, window.innerHeight || 800);
    this.dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.revealRatio = 0.0; // 0 = 100% seamless, 0..1 = X-Ray curtain fraction
    this.lightMix = 0.0;    // 0 = Obsidian dark, 1 = Porcelain light
    this.noXrayOverlay = false;

    // Live frame counters exposed to X-Ray telemetry HUD and E2E proof harness
    this.stats = {
      boxCount: 0,
      vecTris: 0,
      glyphCount: 0,
      splatCount: 0,
      drawCalls: 0,
    };

    // Compile all 6 pure-vector/splat shader programs
    this.progBg = linkProgram(gl, FSQ_VS, AMBIENT_BG_FS);
    this.progSdf = linkProgram(gl, SDF_BOX_VS, SDF_BOX_FS);
    this.progVec = linkProgram(gl, VEC_TRI_VS, VEC_TRI_FS);
    this.progSlug = linkProgram(gl, SLUG_VS, SLUG_FS);
    this.progSplat = linkProgram(gl, SPLAT2D_VS, SPLAT2D_FS);
    this.progFlipper = linkProgram(gl, FLIPPER_LCD_VS, FLIPPER_LCD_FS);
    this.progAtari = linkProgram(gl, FLIPPER_LCD_VS, ATARI_CRT_FS);

    this._initUniforms();
    this._initBuffers();
    this._uploadSlugTextures();

    // Dynamic staging pools (resized cleanly on demand)
    this.boxData = new Float32Array(4096 * 24);
    this.boxLen = 0;

    this.vecData = new Float32Array(12000 * 15);
    this.vecVerts = 0;

    this.glyphData = new Float32Array(16384 * 20);
    this.glyphLen = 0;

    // 2DGS Splat Plate GPU cache: url -> { state, w, h, count, bg, vao, vbo }
    this.splatCache = new Map();
    this.clipStack = [];

    // Flipper 1,024-byte R8UI VRAM texture
    this.flipperTex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.flipperTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8UI, 16, 64, 0, gl.RED_INTEGER, gl.UNSIGNED_BYTE, new Uint8Array(1024));

    // Atari CRT streaming texture
    this.atariTex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.atariTex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 2, 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(16));

    this.resize();
  }

  _initUniforms() {
    const gl = this.gl;
    this.uBg = {
      time: gl.getUniformLocation(this.progBg, 'u_time'),
      res: gl.getUniformLocation(this.progBg, 'u_res'),
      light: gl.getUniformLocation(this.progBg, 'u_light'),
      scroll: gl.getUniformLocation(this.progBg, 'u_scroll'),
      revealX: gl.getUniformLocation(this.progBg, 'u_reveal_x'),
      mode: gl.getUniformLocation(this.progBg, 'u_mode'),
    };
    this.uSdf = {
      cssRes: gl.getUniformLocation(this.progSdf, 'u_css_res'),
      dpr: gl.getUniformLocation(this.progSdf, 'u_dpr'),
      revealX: gl.getUniformLocation(this.progSdf, 'u_reveal_x'),
      light: gl.getUniformLocation(this.progSdf, 'u_light'),
      noXray: gl.getUniformLocation(this.progSdf, 'u_no_xray'),
    };
    this.uVec = {
      mvp: gl.getUniformLocation(this.progVec, 'u_mvp'),
      eye: gl.getUniformLocation(this.progVec, 'u_eye'),
      time: gl.getUniformLocation(this.progVec, 'u_time'),
      revealX: gl.getUniformLocation(this.progVec, 'u_reveal_x'),
      light: gl.getUniformLocation(this.progVec, 'u_light'),
      wireForce: gl.getUniformLocation(this.progVec, 'u_wire_force'),
      noXray: gl.getUniformLocation(this.progVec, 'u_no_xray'),
    };
    this.uSlug = {
      cssRes: gl.getUniformLocation(this.progSlug, 'u_css_res'),
      curves: gl.getUniformLocation(this.progSlug, 'u_slug_curves'),
      bands: gl.getUniformLocation(this.progSlug, 'u_slug_bands'),
      bandHdrCnt: gl.getUniformLocation(this.progSlug, 'u_band_header_count'),
      revealX: gl.getUniformLocation(this.progSlug, 'u_reveal_x'),
      light: gl.getUniformLocation(this.progSlug, 'u_light'),
      noXray: gl.getUniformLocation(this.progSlug, 'u_no_xray'),
    };
    this.uSplat = {
      plateSize: gl.getUniformLocation(this.progSplat, 'u_plate_size'),
      dstRect: gl.getUniformLocation(this.progSplat, 'u_dst_rect'),
      cssRes: gl.getUniformLocation(this.progSplat, 'u_css_res'),
      mvp: gl.getUniformLocation(this.progSplat, 'u_mvp'),
      use3d: gl.getUniformLocation(this.progSplat, 'u_use_3d'),
      revealX: gl.getUniformLocation(this.progSplat, 'u_reveal_x'),
      wireForce: gl.getUniformLocation(this.progSplat, 'u_wire_force'),
      noXray: gl.getUniformLocation(this.progSplat, 'u_no_xray'),
    };
    this.uFlipper = {
      dstRect: gl.getUniformLocation(this.progFlipper, 'u_dst_rect'),
      cssRes: gl.getUniformLocation(this.progFlipper, 'u_css_res'),
      vram: gl.getUniformLocation(this.progFlipper, 'u_vram'),
      revealX: gl.getUniformLocation(this.progFlipper, 'u_reveal_x'),
    };
    this.uAtari = {
      dstRect: gl.getUniformLocation(this.progAtari, 'u_dst_rect'),
      cssRes: gl.getUniformLocation(this.progAtari, 'u_css_res'),
      crt: gl.getUniformLocation(this.progAtari, 'u_crt'),
      revealX: gl.getUniformLocation(this.progAtari, 'u_reveal_x'),
      time: gl.getUniformLocation(this.progAtari, 'u_time'),
    };
  }

  _initBuffers() {
    const gl = this.gl;
    this.vaoEmpty = gl.createVertexArray();

    // Shared [0..1]^2 unit quad
    this.vboQuad01 = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuad01);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);

    // Shared [-1,+1]^2 quad for splats
    this.vboQuadM11 = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuadM11);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);

    // SDF Box VAO (24 floats = 96 bytes/instance)
    this.vaoSdf = gl.createVertexArray();
    this.vboSdf = gl.createBuffer();
    gl.bindVertexArray(this.vaoSdf);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuad01);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.vertexAttribDivisor(0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboSdf);
    const bs = 24 * 4;
    for (let i = 0; i < 6; i++) {
      gl.enableVertexAttribArray(1 + i);
      gl.vertexAttribPointer(1 + i, 4, gl.FLOAT, false, bs, i * 16);
      gl.vertexAttribDivisor(1 + i, 1);
    }

    // Vector Triangle VAO (15 floats = 60 bytes/vertex: pos3 + norm3 + col4 + bary3 + meta2)
    this.vaoVec = gl.createVertexArray();
    this.vboVec = gl.createBuffer();
    gl.bindVertexArray(this.vaoVec);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboVec);
    const vs = 15 * 4;
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, vs, 0);
    gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, vs, 12);
    gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 4, gl.FLOAT, false, vs, 24);
    gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 3, gl.FLOAT, false, vs, 40);
    gl.enableVertexAttribArray(4); gl.vertexAttribPointer(4, 2, gl.FLOAT, false, vs, 52);

    // Slug Glyph VAO (20 floats = 80 bytes/instance)
    this.vaoSlug = gl.createVertexArray();
    this.vboSlug = gl.createBuffer();
    gl.bindVertexArray(this.vaoSlug);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuad01);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.vertexAttribDivisor(0, 0);

    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboSlug);
    const ss = 20 * 4;
    for (let i = 0; i < 5; i++) {
      gl.enableVertexAttribArray(1 + i);
      gl.vertexAttribPointer(1 + i, 4, gl.FLOAT, false, ss, i * 16);
      gl.vertexAttribDivisor(1 + i, 1);
    }

    // Quad VAO for Flipper/Atari display surfaces
    this.vaoQuad01 = gl.createVertexArray();
    gl.bindVertexArray(this.vaoQuad01);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuad01);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);

    gl.bindVertexArray(null);
  }

  _uploadSlugTextures() {
    const gl = this.gl;
    const fb = this.fontBank;

    this.texSlugCurves = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.texSlugCurves);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, TEX_W, fb.curveTexH, 0, gl.RGBA, gl.FLOAT, fb.curveTexData);

    this.texSlugBands = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.texSlugBands);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, TEX_W, fb.bandTexH, 0, gl.RGBA, gl.FLOAT, fb.bandTexData);
    gl.bindTexture(gl.TEXTURE_2D, null);
  }

  resize() {
    const w = Math.max(320, window.innerWidth || 1280);
    const h = Math.max(240, window.innerHeight || 800);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const bw = Math.round(w * dpr);
    const bh = Math.round(h * dpr);
    this.cssW = w;
    this.cssH = h;
    this.dpr = dpr;
    if (this.canvas.width !== bw || this.canvas.height !== bh) {
      this.canvas.width = bw;
      this.canvas.height = bh;
      return true;
    }
    return false;
  }

  revealPx() {
    return this.revealRatio <= 0.001 ? 0.0 : this.revealRatio * this.canvas.width;
  }

  beginFrame(timeSec, scrollFrac, drawAmbientBg = true, ambientMode = 1.0) {
    const gl = this.gl;
    this.resize();
    this.stats.boxCount = 0;
    this.stats.vecTris = 0;
    this.stats.glyphCount = 0;
    this.stats.splatCount = 0;
    this.stats.drawCalls = 0;
    this.boxLen = 0;
    this.vecVerts = 0;
    this.glyphLen = 0;
    this.clipStack.length = 0;

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.disable(gl.SCISSOR_TEST);
    gl.disable(gl.DEPTH_TEST);
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);

    if (drawAmbientBg) {
      gl.disable(gl.BLEND);
      gl.useProgram(this.progBg);
      gl.bindVertexArray(this.vaoEmpty);
      gl.uniform1f(this.uBg.time, timeSec);
      gl.uniform2f(this.uBg.res, this.canvas.width, this.canvas.height);
      gl.uniform1f(this.uBg.light, this.lightMix);
      gl.uniform1f(this.uBg.scroll, scrollFrac);
      gl.uniform1f(this.uBg.revealX, this.revealPx());
      gl.uniform1f(this.uBg.mode, ambientMode);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      this.stats.drawCalls++;
    } else {
      gl.clearColor(0.0157, 0.0275, 0.0588, 1.0);
      gl.clear(gl.COLOR_BUFFER_BIT);
    }

    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  endFrame() {
    this.flush();
    const err = this.gl.getError();
    if (err !== 0) this.lastGlError = err;
  }

  pushClip(x, y, w, h) {
    this.flush();
    let nx0 = Math.max(0, x);
    let ny0 = Math.max(0, y);
    let nx1 = Math.min(this.cssW, x + w);
    let ny1 = Math.min(this.cssH, y + h);
    if (this.clipStack.length > 0) {
      const top = this.clipStack[this.clipStack.length - 1];
      nx0 = Math.max(nx0, top.x0);
      ny0 = Math.max(ny0, top.y0);
      nx1 = Math.min(nx1, top.x1);
      ny1 = Math.min(ny1, top.y1);
    }
    const r = { x0: nx0, y0: ny0, x1: Math.max(nx0, nx1), y1: Math.max(ny0, ny1) };
    this.clipStack.push(r);
    this._applyClip();
  }

  popClip() {
    this.flush();
    if (this.clipStack.length > 0) this.clipStack.pop();
    this._applyClip();
  }

  _applyClip() {
    const gl = this.gl;
    if (this.clipStack.length === 0) {
      gl.disable(gl.SCISSOR_TEST);
      return;
    }
    const r = this.clipStack[this.clipStack.length - 1];
    const sx = Math.floor(r.x0 * this.dpr);
    const sy = Math.floor((this.cssH - r.y1) * this.dpr);
    const sw = Math.max(0, Math.ceil((r.x1 - r.x0) * this.dpr));
    const sh = Math.max(0, Math.ceil((r.y1 - r.y0) * this.dpr));
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(sx, sy, sw, sh);
  }

  pushBox(x, y, w, h, fillA, opts = null) {
    if (w <= 0 || h <= 0) return;
    if (y + h < -40 || y > this.cssH + 40) return;
    const need = this.boxLen + 24;
    if (need > this.boxData.length) {
      const next = new Float32Array(Math.max(need, this.boxData.length * 2));
      next.set(this.boxData);
      this.boxData = next;
    }
    const o = this.boxLen;
    const d = this.boxData;
    const radius = opts?.radius || 0;
    const borderW = opts?.borderW || 0;
    const gradMode = opts?.gradMode || 0;
    const flags = opts?.flags || 0;
    const fillB = opts?.fillB || fillA;
    const border = opts?.border || [0, 0, 0, 0];
    const layer = opts?.layer || 0;
    const glow = opts?.glow || 0;

    d[o] = x; d[o + 1] = y; d[o + 2] = w; d[o + 3] = h;
    d[o + 4] = radius; d[o + 5] = borderW; d[o + 6] = gradMode; d[o + 7] = flags;
    d[o + 8] = fillA[0]; d[o + 9] = fillA[1]; d[o + 10] = fillA[2]; d[o + 11] = fillA[3];
    d[o + 12] = fillB[0]; d[o + 13] = fillB[1]; d[o + 14] = fillB[2]; d[o + 15] = fillB[3];
    d[o + 16] = border[0]; d[o + 17] = border[1]; d[o + 18] = border[2]; d[o + 19] = border[3];
    d[o + 20] = layer; d[o + 21] = glow; d[o + 22] = 0; d[o + 23] = 0;
    this.boxLen += 24;
  }

  pushCircle(cx, cy, r, fillA, opts = null) {
    this.pushBox(cx - r, cy - r, r * 2, r * 2, fillA, {
      ...(opts || {}),
      radius: r,
    });
  }

  _ensureVec(addVerts) {
    const need = (this.vecVerts + addVerts) * 15;
    if (need > this.vecData.length) {
      const next = new Float32Array(Math.max(need, this.vecData.length * 2));
      next.set(this.vecData);
      this.vecData = next;
    }
  }

  pushTri2D(x0, y0, x1, y1, x2, y2, col, layer = 0) {
    this._ensureVec(3);
    const d = this.vecData;
    const pts = [[x0, y0, 1, 0, 0], [x1, y1, 0, 1, 0], [x2, y2, 0, 0, 1]];
    for (let i = 0; i < 3; i++) {
      const o = (this.vecVerts + i) * 15;
      d[o] = pts[i][0]; d[o + 1] = pts[i][1]; d[o + 2] = 0;
      d[o + 3] = 0; d[o + 4] = 0; d[o + 5] = 1;
      d[o + 6] = col[0]; d[o + 7] = col[1]; d[o + 8] = col[2]; d[o + 9] = col[3];
      d[o + 10] = pts[i][2]; d[o + 11] = pts[i][3]; d[o + 12] = pts[i][4];
      d[o + 13] = 0; d[o + 14] = layer;
    }
    this.vecVerts += 3;
  }

  pushLine2D(x0, y0, x1, y1, width, col) {
    const dx = x1 - x0;
    const dy = y1 - y0;
    const len = Math.hypot(dx, dy);
    if (len < 1e-4) return;
    const nx = (-dy / len) * (width * 0.5);
    const ny = (dx / len) * (width * 0.5);
    this.pushTri2D(x0 + nx, y0 + ny, x1 + nx, y1 + ny, x1 - nx, y1 - ny, col);
    this.pushTri2D(x0 + nx, y0 + ny, x1 - nx, y1 - ny, x0 - nx, y0 - ny, col);
  }

  pushPolyline2D(pts, width, col, closed = false, dashed = false) {
    const n = pts.length;
    if (n < 2) return;
    const segs = closed ? n : n - 1;
    let dashPat = null;
    if (Array.isArray(dashed) && dashed.length >= 2) {
      dashPat = dashed;
    } else if (dashed) {
      dashPat = [7, 5];
    }
    let patLen = 0;
    if (dashPat) {
      for (let k = 0; k < dashPat.length; k++) patLen += Math.max(0.5, dashPat[k]);
    }
    let acc = 0;
    for (let i = 0; i < segs; i++) {
      const a = pts[i];
      const b = pts[(i + 1) % n];
      if (!dashPat || patLen <= 0.5) {
        this.pushLine2D(a[0], a[1], b[0], b[1], width, col);
      } else {
        const dx = b[0] - a[0], dy = b[1] - a[1];
        const L = Math.hypot(dx, dy);
        if (L < 1e-4) continue;
        let t = 0;
        while (t < L) {
          let ph = (acc + t) % patLen;
          let pi = 0;
          while (pi < dashPat.length && ph >= dashPat[pi]) {
            ph -= dashPat[pi];
            pi++;
          }
          if (pi >= dashPat.length) pi = 0;
          const rem = Math.max(0.5, dashPat[pi] - ph);
          const step = Math.min(rem, L - t);
          if ((pi & 1) === 0) {
            const t0 = t / L, t1 = (t + step) / L;
            this.pushLine2D(a[0] + dx * t0, a[1] + dy * t0, a[0] + dx * t1, a[1] + dy * t1, width, col);
          }
          t += step;
        }
        acc += L;
      }
    }
  }

  pushDashedRoundedRect(x, y, w, h, radius, lineW, col, dashPat = [7, 4]) {
    if (w <= 1 || h <= 1) return;
    const r = Math.max(0, Math.min(radius || 0, Math.min(w, h) * 0.5));
    const pts = [];
    const arc = (cx, cy, a0, a1, steps = 5) => {
      for (let i = 0; i <= steps; i++) {
        const th = a0 + (a1 - a0) * (i / steps);
        pts.push([cx + Math.cos(th) * r, cy + Math.sin(th) * r]);
      }
    };
    if (r < 0.8) {
      pts.push([x, y], [x + w, y], [x + w, y + h], [x, y + h]);
    } else {
      arc(x + w - r, y + r, -Math.PI * 0.5, 0);
      arc(x + w - r, y + h - r, 0, Math.PI * 0.5);
      arc(x + r, y + h - r, Math.PI * 0.5, Math.PI);
      arc(x + r, y + r, Math.PI, Math.PI * 1.5);
    }
    this.pushPolyline2D(pts, lineW, col, true, dashPat);
  }

  pushPolyFill2D(pts, col) {
    // Convex / ear-clipped fan polygon fill (uses simple ear-clipping for non-convex SVG polygons!)
    const n = pts.length;
    if (n < 3) return;
    const idx = [];
    for (let i = 0; i < n; i++) idx.push(i);
    // Signed area to ensure CCW
    let area2 = 0;
    for (let i = 0; i < n; i++) {
      const a = pts[i], b = pts[(i + 1) % n];
      area2 += a[0] * b[1] - b[0] * a[1];
    }
    if (area2 < 0) idx.reverse();

    let guard = n * 4;
    while (idx.length > 3 && guard-- > 0) {
      let clipped = false;
      const m = idx.length;
      for (let i = 0; i < m; i++) {
        const a = pts[idx[(i + m - 1) % m]];
        const b = pts[idx[i]];
        const c = pts[idx[(i + 1) % m]];
        const cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if (cross <= 1e-6) continue;
        let insideAny = false;
        for (let j = 0; j < m; j++) {
          const k = idx[j];
          if (k === idx[(i + m - 1) % m] || k === idx[i] || k === idx[(i + 1) % m]) continue;
          const p = pts[k];
          const c1 = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
          const c2 = (c[0] - b[0]) * (p[1] - b[1]) - (c[1] - b[1]) * (p[0] - b[0]);
          const c3 = (a[0] - c[0]) * (p[1] - c[1]) - (a[1] - c[1]) * (p[0] - c[0]);
          if (c1 >= 0 && c2 >= 0 && c3 >= 0) { insideAny = true; break; }
        }
        if (!insideAny) {
          this.pushTri2D(a[0], a[1], b[0], b[1], c[0], c[1], col);
          idx.splice(i, 1);
          clipped = true;
          break;
        }
      }
      if (!clipped) break;
    }
    if (idx.length >= 3) {
      for (let i = 1; i + 1 < idx.length; i++) {
        const a = pts[idx[0]], b = pts[idx[i]], c = pts[idx[i + 1]];
        this.pushTri2D(a[0], a[1], b[0], b[1], c[0], c[1], col);
      }
    }
  }

  pushText(text, x, baselineY, sizePx, fontId, colA, opts = null) {
    if (!text) return 0;
    if (baselineY + sizePx * 0.4 < -40 || baselineY - sizePx * 1.2 > this.cssH + 40) {
      return this.fontBank.measureWidth(text, fontId, sizePx, opts?.letterSpacing || 0);
    }
    const letterSpacing = opts?.letterSpacing || 0;
    const colB = opts?.colB || colA;
    const totalW = opts?.gradSpanW || (colB !== colA ? Math.max(1, this.fontBank.measureWidth(text, fontId, sizePx, letterSpacing)) : 1);
    const gradOriginX = opts?.gradOriginX !== undefined ? opts.gradOriginX : x;
    const padEm = 0.06;

    let cx = x;
    let prev = '';
    for (let i = 0; i < text.length; i++) {
      const cp = text.codePointAt(i);
      if (cp > 0xFFFF) i++;
      if (cp === 10 || cp === 13) continue;
      const ch = String.fromCodePoint(cp);
      const g = this.fontBank.getGlyph(fontId, cp);
      if (!g) { cx += sizePx * 0.5; prev = ch; continue; }
      if (prev) cx += this.fontBank.kernEm(fontId, prev, ch) * sizePx;

      if (g.curveCount > 0 && cx + g.maxx * sizePx >= -24 && cx + g.minx * sizePx <= this.cssW + 24) {
        const need = this.glyphLen + 20;
        if (need > this.glyphData.length) {
          const next = new Float32Array(Math.max(need, this.glyphData.length * 2));
          next.set(this.glyphData);
          this.glyphData = next;
        }
        const bx0 = g.minx - padEm;
        const by0 = g.miny - padEm;
        const bx1 = g.maxx + padEm;
        const by1 = g.maxy + padEm;

        const rx = cx + bx0 * sizePx;
        const ry = baselineY - by1 * sizePx;
        const rw = (bx1 - bx0) * sizePx;
        const rh = (by1 - by0) * sizePx;

        let cL = colA;
        let cR = colA;
        if (colB !== colA) {
          const t0 = Math.max(0, Math.min(1, (rx - gradOriginX) / totalW));
          const t1 = Math.max(0, Math.min(1, (rx + rw - gradOriginX) / totalW));
          // Exact CSS linear-gradient(95deg, cyan 0%, emerald 65%, amber 100%)
          if (opts?.gradTri) {
            const cM = opts.gradTri;
            const evalTri = (t) => t < 0.65
              ? [colA[0] + (cM[0] - colA[0]) * (t / 0.65), colA[1] + (cM[1] - colA[1]) * (t / 0.65), colA[2] + (cM[2] - colA[2]) * (t / 0.65), colA[3]]
              : [cM[0] + (colB[0] - cM[0]) * ((t - 0.65) / 0.35), cM[1] + (colB[1] - cM[1]) * ((t - 0.65) / 0.35), cM[2] + (colB[2] - cM[2]) * ((t - 0.65) / 0.35), colB[3]];
            cL = evalTri(t0);
            cR = evalTri(t1);
          } else {
            cL = [colA[0] + (colB[0] - colA[0]) * t0, colA[1] + (colB[1] - colA[1]) * t0, colA[2] + (colB[2] - colA[2]) * t0, colA[3] + (colB[3] - colA[3]) * t0];
            cR = [colA[0] + (colB[0] - colA[0]) * t1, colA[1] + (colB[1] - colA[1]) * t1, colA[2] + (colB[2] - colA[2]) * t1, colA[3] + (colB[3] - colA[3]) * t1];
          }
        }

        const o = this.glyphLen;
        const d = this.glyphData;
        d[o] = rx; d[o + 1] = ry; d[o + 2] = rw; d[o + 3] = rh;
        d[o + 4] = bx0; d[o + 5] = by0; d[o + 6] = bx1; d[o + 7] = by1;
        d[o + 8] = g.curveStart; d[o + 9] = g.bandBase; d[o + 10] = g.indexBase; d[o + 11] = g.curveCount;
        d[o + 12] = cL[0]; d[o + 13] = cL[1]; d[o + 14] = cL[2]; d[o + 15] = cL[3];
        d[o + 16] = cR[0]; d[o + 17] = cR[1]; d[o + 18] = cR[2]; d[o + 19] = cR[3];
        this.glyphLen += 20;
      }
      cx += g.adv * sizePx + letterSpacing;
      prev = ch;
    }
    return cx - x;
  }

  flush() {
    const gl = this.gl;
    const revX = this.revealPx();
    const noXr = this.noXrayOverlay ? 1.0 : 0.0;

    // 1. Flush SDF boxes
    if (this.boxLen > 0) {
      const count = this.boxLen / 24;
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(this.progSdf);
      gl.bindVertexArray(this.vaoSdf);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboSdf);
      gl.bufferData(gl.ARRAY_BUFFER, this.boxData.subarray(0, this.boxLen), gl.STREAM_DRAW);
      gl.uniform2f(this.uSdf.cssRes, this.cssW, this.cssH);
      gl.uniform1f(this.uSdf.dpr, this.dpr);
      gl.uniform1f(this.uSdf.revealX, revX);
      gl.uniform1f(this.uSdf.light, this.lightMix);
      gl.uniform1f(this.uSdf.noXray, noXr);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
      this.stats.boxCount += count;
      this.stats.vecTris += count * 2;
      this.stats.drawCalls++;
      this.boxLen = 0;
    }

    // 2. Flush 2D analytical vector triangles
    if (this.vecVerts > 0) {
      const ortho = new Float32Array([
        2 / this.cssW, 0, 0, 0,
        0, -2 / this.cssH, 0, 0,
        0, 0, 1, 0,
        -1, 1, 0, 1,
      ]);
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(this.progVec);
      gl.bindVertexArray(this.vaoVec);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboVec);
      gl.bufferData(gl.ARRAY_BUFFER, this.vecData.subarray(0, this.vecVerts * 15), gl.STREAM_DRAW);
      gl.uniformMatrix4fv(this.uVec.mvp, false, ortho);
      gl.uniform3f(this.uVec.eye, this.cssW * 0.5, this.cssH * 0.5, 400);
      gl.uniform1f(this.uVec.time, 0);
      gl.uniform1f(this.uVec.revealX, revX);
      gl.uniform1f(this.uVec.light, this.lightMix);
      gl.uniform1f(this.uVec.wireForce, 0.0);
      gl.uniform1f(this.uVec.noXray, noXr);
      gl.drawArrays(gl.TRIANGLES, 0, this.vecVerts);
      this.stats.vecTris += Math.floor(this.vecVerts / 3);
      this.stats.drawCalls++;
      this.vecVerts = 0;
    }

    // 3. Flush Lengyel/Slug quadratic Bezier glyphs
    if (this.glyphLen > 0) {
      const count = this.glyphLen / 20;
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(this.progSlug);
      gl.bindVertexArray(this.vaoSlug);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboSlug);
      gl.bufferData(gl.ARRAY_BUFFER, this.glyphData.subarray(0, this.glyphLen), gl.STREAM_DRAW);
      gl.uniform2f(this.uSlug.cssRes, this.cssW, this.cssH);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texSlugCurves);
      gl.uniform1i(this.uSlug.curves, 0);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.texSlugBands);
      gl.uniform1i(this.uSlug.bands, 1);
      gl.uniform1i(this.uSlug.bandHdrCnt, this.fontBank.bandHeaderCount);
      gl.uniform1f(this.uSlug.revealX, revX);
      gl.uniform1f(this.uSlug.light, this.lightMix);
      gl.uniform1f(this.uSlug.noXray, noXr);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
      this.stats.glyphCount += count;
      this.stats.drawCalls++;
      this.glyphLen = 0;
    }
  }

  // Draw custom 3D triangle buffer (0-byte Z-buffer back-to-front sorted by caller)
  draw3DTris(floatBuf, vertCount, mvp, eye, timeSec, wireForce = 0.0) {
    if (vertCount <= 0) return;
    this.flush();
    const gl = this.gl;
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(this.progVec);
    gl.bindVertexArray(this.vaoVec);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.vboVec);
    gl.bufferData(gl.ARRAY_BUFFER, floatBuf.subarray(0, vertCount * 15), gl.STREAM_DRAW);
    gl.uniformMatrix4fv(this.uVec.mvp, false, mvp);
    gl.uniform3f(this.uVec.eye, eye[0], eye[1], eye[2]);
    gl.uniform1f(this.uVec.time, timeSec);
    gl.uniform1f(this.uVec.revealX, this.revealPx());
    gl.uniform1f(this.uVec.light, this.lightMix);
    gl.uniform1f(this.uVec.wireForce, wireForce);
    gl.uniform1f(this.uVec.noXray, 0.0);
    gl.drawArrays(gl.TRIANGLES, 0, vertCount);
    this.stats.vecTris += Math.floor(vertCount / 3);
    this.stats.drawCalls++;
  }

  // Load & cache a VUXP v2 2D Gaussian Splat plate on demand
  ensureSplatPlate(url, onReady = null) {
    let rec = this.splatCache.get(url);
    if (rec) return rec;
    rec = { state: 'loading', w: 512, h: 320, count: 0, bg: [0.02, 0.04, 0.08], vao: null, vbo: null };
    this.splatCache.set(url, rec);

    fetch(url)
      .then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.arrayBuffer(); })
      .then((ab) => inflateGzipBytes(new Uint8Array(ab)))
      .then((raw) => {
        const dv = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
        const magic = String.fromCharCode(raw[0], raw[1], raw[2], raw[3]);
        if (magic !== 'VUXP') throw new Error(`Bad VUXP magic ${magic}`);
        const w = dv.getUint16(8, true);
        const h = dv.getUint16(10, true);
        const count = dv.getUint32(12, true);
        const bg = [raw[16] / 255, raw[17] / 255, raw[18] / 255];
        const sMin = dv.getUint16(20, true) / 100.0;
        const sMax = dv.getUint16(22, true) / 100.0;
        const logMin = Math.log(sMin);
        const logSpan = Math.log(sMax) - logMin;

        let off = 24;
        const xLo = raw.subarray(off, off + count); off += count;
        const xHi = raw.subarray(off, off + count); off += count;
        const yLo = raw.subarray(off, off + count); off += count;
        const yHi = raw.subarray(off, off + count); off += count;
        const sxQ = raw.subarray(off, off + count); off += count;
        const syQ = raw.subarray(off, off + count); off += count;
        const thQ = raw.subarray(off, off + count); off += count;
        const rQ  = raw.subarray(off, off + count); off += count;
        const gQ  = raw.subarray(off, off + count); off += count;
        const bQ  = raw.subarray(off, off + count); off += count;
        const aQ  = raw.subarray(off, off + count); off += count;

        // Interleave 9 floats/splat: (x, y, sx, sy, th, r, g, b, a)
        const inst = new Float32Array(count * 9);
        for (let i = 0; i < count; i++) {
          const o = i * 9;
          inst[o]     = ((xLo[i] | (xHi[i] << 8)) / 65535.0) * w;
          inst[o + 1] = ((yLo[i] | (yHi[i] << 8)) / 65535.0) * h;
          inst[o + 2] = Math.exp(logMin + (sxQ[i] / 255.0) * logSpan);
          inst[o + 3] = Math.exp(logMin + (syQ[i] / 255.0) * logSpan);
          inst[o + 4] = (thQ[i] / 255.0) * Math.PI;
          inst[o + 5] = rQ[i] / 255.0;
          inst[o + 6] = gQ[i] / 255.0;
          inst[o + 7] = bQ[i] / 255.0;
          inst[o + 8] = aQ[i] / 255.0;
        }

        const gl = this.gl;
        const vao = gl.createVertexArray();
        const vbo = gl.createBuffer();
        gl.bindVertexArray(vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuadM11);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
        gl.vertexAttribDivisor(0, 0);

        gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
        gl.bufferData(gl.ARRAY_BUFFER, inst, gl.STATIC_DRAW);
        const stride = 9 * 4;
        gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 2, gl.FLOAT, false, stride, 0);  gl.vertexAttribDivisor(1, 1);
        gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 3, gl.FLOAT, false, stride, 8);  gl.vertexAttribDivisor(2, 1);
        gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 4, gl.FLOAT, false, stride, 20); gl.vertexAttribDivisor(3, 1);
        gl.bindVertexArray(null);

        rec.w = w; rec.h = h; rec.count = count; rec.bg = bg;
        rec.vao = vao; rec.vbo = vbo; rec.state = 'ready';
        if (onReady) onReady(rec);
      })
      .catch(() => { rec.state = 'error'; });

    return rec;
  }

  drawSplatPlate2D(url, x, y, w, h, onReady = null) {
    const rec = this.ensureSplatPlate(url, onReady);
    // Aspect-fit plate inside (x, y, w, h)
    const scale = Math.min(w / Math.max(1, rec.w), h / Math.max(1, rec.h));
    const dw = rec.w * scale;
    const dh = rec.h * scale;
    const dx = x + (w - dw) * 0.5;
    const dy = y + (h - dh) * 0.5;

    this.pushBox(dx, dy, dw, dh, [rec.bg[0], rec.bg[1], rec.bg[2], 1.0], {
      borderW: 1,
      border: [0.58, 0.64, 0.72, 0.25],
      radius: 2,
    });
    if (rec.state !== 'ready' || rec.count <= 0) return rec;

    this.pushClip(dx, dy, dw, dh);
    const gl = this.gl;
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(this.progSplat);
    gl.bindVertexArray(rec.vao);
    gl.uniform2f(this.uSplat.plateSize, rec.w, rec.h);
    gl.uniform4f(this.uSplat.dstRect, dx, dy, dw, dh);
    gl.uniform2f(this.uSplat.cssRes, this.cssW, this.cssH);
    gl.uniform1f(this.uSplat.use3d, 0.0);
    gl.uniform1f(this.uSplat.revealX, this.revealPx());
    gl.uniform1f(this.uSplat.wireForce, 0.0);
    gl.uniform1f(this.uSplat.noXray, 0.0);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, rec.count);
    this.stats.splatCount += rec.count;
    this.stats.drawCalls++;
    this.popClip();
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    return rec;
  }

  drawSplatPlate3D(url, planeW, planeH, mvp, wireForce = 0.0, onReady = null) {
    const rec = this.ensureSplatPlate(url, onReady);
    if (rec.state !== 'ready' || rec.count <= 0) return rec;
    this.flush();
    const gl = this.gl;
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(this.progSplat);
    gl.bindVertexArray(rec.vao);
    gl.uniform2f(this.uSplat.plateSize, rec.w, rec.h);
    gl.uniform4f(this.uSplat.dstRect, 0, 0, planeW, planeH);
    gl.uniform2f(this.uSplat.cssRes, this.cssW, this.cssH);
    gl.uniformMatrix4fv(this.uSplat.mvp, false, mvp);
    gl.uniform1f(this.uSplat.use3d, 1.0);
    gl.uniform1f(this.uSplat.revealX, this.revealPx());
    gl.uniform1f(this.uSplat.wireForce, wireForce);
    gl.uniform1f(this.uSplat.noXray, 0.0);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, rec.count);
    this.stats.splatCount += rec.count;
    this.stats.drawCalls++;
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    return rec;
  }

  drawCustomSplats2D(floatBuf, count, dstX, dstY, dstW, dstH, plateW, plateH, wireForce = 0.0) {
    if (count <= 0) return;
    this.flush();
    const gl = this.gl;
    if (!this._dynSplatVao) {
      this._dynSplatVao = gl.createVertexArray();
      this._dynSplatVbo = gl.createBuffer();
      gl.bindVertexArray(this._dynSplatVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vboQuadM11);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
      gl.vertexAttribDivisor(0, 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, this._dynSplatVbo);
      const stride = 9 * 4;
      gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 2, gl.FLOAT, false, stride, 0);  gl.vertexAttribDivisor(1, 1);
      gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 3, gl.FLOAT, false, stride, 8);  gl.vertexAttribDivisor(2, 1);
      gl.enableVertexAttribArray(3); gl.vertexAttribPointer(3, 4, gl.FLOAT, false, stride, 20); gl.vertexAttribDivisor(3, 1);
      gl.bindVertexArray(null);
    }
    this.pushClip(dstX, dstY, dstW, dstH);
    gl.blendFuncSeparate(gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(this.progSplat);
    gl.bindVertexArray(this._dynSplatVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this._dynSplatVbo);
    gl.bufferData(gl.ARRAY_BUFFER, floatBuf.subarray(0, count * 9), gl.STREAM_DRAW);
    gl.uniform2f(this.uSplat.plateSize, plateW, plateH);
    gl.uniform4f(this.uSplat.dstRect, dstX, dstY, dstW, dstH);
    gl.uniform2f(this.uSplat.cssRes, this.cssW, this.cssH);
    gl.uniform1f(this.uSplat.use3d, 0.0);
    gl.uniform1f(this.uSplat.revealX, this.revealPx());
    gl.uniform1f(this.uSplat.wireForce, wireForce);
    gl.uniform1f(this.uSplat.noXray, 0.0);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, count);
    this.stats.splatCount += count;
    this.stats.drawCalls++;
    this.popClip();
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  drawFlipperLcd(vramBytes, x, y, w, h) {
    this.flush();
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.flipperTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 16, 64, gl.RED_INTEGER, gl.UNSIGNED_BYTE, vramBytes);

    gl.useProgram(this.progFlipper);
    gl.bindVertexArray(this.vaoQuad01);
    gl.uniform4f(this.uFlipper.dstRect, x, y, w, h);
    gl.uniform2f(this.uFlipper.cssRes, this.cssW, this.cssH);
    gl.uniform1i(this.uFlipper.vram, 2);
    gl.uniform1f(this.uFlipper.revealX, this.revealPx());
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    this.stats.drawCalls++;
  }

  drawAtariCrt(source, x, y, w, h, timeSec) {
    this.flush();
    const gl = this.gl;
    if (source && source.data && source.w > 0 && source.h > 0) {
      if (source.dirty) {
        gl.activeTexture(gl.TEXTURE2);
        gl.bindTexture(gl.TEXTURE_2D, this.atariTex);
        gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, source.w, source.h, 0, gl.RGBA, gl.UNSIGNED_BYTE, source.data);
        source.dirty = false;
      }
    } else if (source && source.width > 0 && source.height > 0) {
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, this.atariTex);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
      try {
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
      } catch (_) {}
    }
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.atariTex);
    gl.useProgram(this.progAtari);
    gl.bindVertexArray(this.vaoQuad01);
    gl.uniform4f(this.uAtari.dstRect, x, y, w, h);
    gl.uniform2f(this.uAtari.cssRes, this.cssW, this.cssH);
    gl.uniform1i(this.uAtari.crt, 2);
    gl.uniform1f(this.uAtari.revealX, this.revealPx());
    gl.uniform1f(this.uAtari.time, timeSec);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    this.stats.drawCalls++;
  }
}
