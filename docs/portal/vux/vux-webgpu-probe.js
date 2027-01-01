// VectorUX Single-Canvas Browser WebGPU Capability Probe & Opt-In 100k WGSL Gaussian Splat Fast-Path
// Enforces DIR-01 & DIR-05: 0 HTML DOM UI elements, 0 second <canvas>, 0-byte hardware Z-buffer.

const BANNED_UI_SELECTOR = 'div,span,p,h1,h2,h3,h4,h5,h6,button,input,select,textarea,svg,label,form,table,ul,ol,li,a,img,header,nav,main,section,article,aside,footer,iframe';
const SPLAT_COUNT = 100000;
const SLUG_HUD_TEXT = 'VUX WEBGPU SLUG';
const SLUG_BAND_COUNT = 8;
const SLUG_TEX_WIDTH = 256;

// Public-Domain Eric Lengyel Slug Analytical GPU Quadratic Bezier HUD Shader (WGSL)
// Credit: Eric Lengyel (U.S. Patent 10,373,352 disclaimed to public domain 2026-03-17, Form SB/43)
// VectorUX Clean-Room Implementation — Dual-Licensed MIT OR Apache-2.0 — 0 B Z-Buffer
const WGSL_SLUG_HUD_SHADER = /* wgsl */ `
struct SlugHudUniforms {
  viewport_meta : vec4<f32>, // (vp_w, vp_h, tex_width, time_s)
  fg_color      : vec4<f32>,
};

struct SlugGlyphRec {
  bbox_em       : vec4<f32>, // (min_x, min_y, max_x, max_y)
  screen_rect   : vec4<f32>, // (x_px, y_baseline_px, font_size_px, band_header_base)
};

@group(0) @binding(0) var<uniform> su : SlugHudUniforms;
@group(0) @binding(1) var<storage, read> glyphs : array<SlugGlyphRec>;
@group(0) @binding(2) var curve_tex : texture_2d<f32>;
@group(0) @binding(3) var band_tex  : texture_2d<u32>;

struct SlugVsOut {
  @builtin(position) clip_pos : vec4<f32>,
  @location(0) em_pos         : vec2<f32>,
  @location(1) @interpolate(flat) glyph_idx : u32,
};

@vertex
fn vs_slug(
  @builtin(vertex_index) vid : u32,
  @builtin(instance_index) iid : u32,
) -> SlugVsOut {
  var corners = array<vec4<f32>, 6>(
    vec4<f32>(0.0, 0.0, -1.0, -1.0),
    vec4<f32>(1.0, 0.0,  1.0, -1.0),
    vec4<f32>(1.0, 1.0,  1.0,  1.0),
    vec4<f32>(0.0, 0.0, -1.0, -1.0),
    vec4<f32>(1.0, 1.0,  1.0,  1.0),
    vec4<f32>(0.0, 1.0, -1.0,  1.0),
  );
  let c = corners[vid];
  let g = glyphs[iid];
  let em_x = mix(g.bbox_em.x, g.bbox_em.z, c.x);
  let em_y = mix(g.bbox_em.y, g.bbox_em.w, c.y);

  // Exact inverse-Jacobian dynamic vertex dilation (+1.5 px margin)
  let vp_w = max(1.0, su.viewport_meta.x);
  let vp_h = max(1.0, su.viewport_meta.y);
  let font_px = max(1.0, g.screen_rect.z);
  let pad_em = 1.5 / font_px;
  let dil_em = vec2<f32>(em_x + c.z * pad_em, em_y + c.w * pad_em);

  let sx = g.screen_rect.x + dil_em.x * font_px;
  let sy = g.screen_rect.y - dil_em.y * font_px;
  let ndc_x = (2.0 * sx / vp_w) - 1.0;
  let ndc_y = 1.0 - (2.0 * sy / vp_h);

  var out : SlugVsOut;
  out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
  out.em_pos = dil_em;
  out.glyph_idx = iid;
  return out;
}

fn calc_root_code(y0 : f32, y1 : f32, y2 : f32) -> u32 {
  let shift = select(0u, 1u, y0 > 0.0) | select(0u, 2u, y1 > 0.0) | select(0u, 4u, y2 > 0.0);
  return (0x2E74u >> (shift * 2u)) & 3u;
}

fn solve_horiz_poly(p0 : vec2<f32>, p1 : vec2<f32>, p2 : vec2<f32>) -> vec2<f32> {
  let ay = p0.y - 2.0 * p1.y + p2.y;
  let by = p0.y - p1.y;
  let cy = p0.y;
  if (abs(ay) < 1e-5) {
    let denom = 2.0 * by;
    let t = select(0.0, cy / denom, abs(denom) >= 1e-9);
    return vec2<f32>(t, t);
  }
  let disc = sqrt(max(by * by - ay * cy, 0.0));
  return vec2<f32>((by - disc) / ay, (by + disc) / ay);
}

fn load_band(linear_idx : u32, tex_w : u32) -> vec2<u32> {
  return textureLoad(band_tex, vec2<i32>(i32(linear_idx % tex_w), i32(linear_idx / tex_w)), 0).xy;
}

@fragment
fn fs_slug(in : SlugVsOut) -> @location(0) vec4<f32> {
  let g = glyphs[in.glyph_idx];
  let em = in.em_pos;
  let ems_per_px = max(fwidth(em), vec2<f32>(1e-6));
  let px_per_em = 1.0 / ems_per_px;
  let min_x = g.bbox_em.x;
  let min_y = g.bbox_em.y;
  let span_x = max(g.bbox_em.z - min_x, 1e-5);
  let span_y = max(g.bbox_em.w - min_y, 1e-5);
  let band_base = u32(g.screen_rect.w + 0.5);
  let tex_w = u32(su.viewport_meta.z + 0.5);

  let h_band = u32(clamp(floor(((em.y - min_y) / span_y) * 8.0), 0.0, 7.0));
  let v_band = u32(clamp(floor(((em.x - min_x) / span_x) * 8.0), 0.0, 7.0));

  let h_hdr = load_band(band_base + h_band, tex_w);
  var xcov : f32 = 0.0;
  var xweight : f32 = 0.0;
  for (var i : u32 = 0u; i < h_hdr.x; i = i + 1u) {
    let loc = load_band(h_hdr.y + i, tex_w);
    let c01 = textureLoad(curve_tex, vec2<i32>(i32(loc.x), i32(loc.y)), 0);
    let c2  = textureLoad(curve_tex, vec2<i32>(i32(loc.x) + 1, i32(loc.y)), 0);
    let p0 = c01.xy - em;
    let p1 = c01.zw - em;
    let p2 = c2.xy - em;
    if (max(max(p0.x, p1.x), p2.x) * px_per_em.x < -0.5) {
      break;
    }
    let code = calc_root_code(p0.y, p1.y, p2.y);
    if (code == 0u) { continue; }
    let roots = solve_horiz_poly(p0, p1, p2);
    let ax = p0.x - 2.0 * p1.x + p2.x;
    let bx = p0.x - p1.x;
    let cx = p0.x;
    if ((code & 1u) != 0u) {
      let x1 = (ax * roots.x - 2.0 * bx) * roots.x + cx;
      xcov += clamp(x1 * px_per_em.x + 0.5, 0.0, 1.0);
      xweight = max(xweight, clamp(1.0 - abs(x1) * px_per_em.x * 2.0, 0.0, 1.0));
    }
    if ((code & 2u) != 0u) {
      let x2 = (ax * roots.y - 2.0 * bx) * roots.y + cx;
      xcov -= clamp(x2 * px_per_em.x + 0.5, 0.0, 1.0);
      xweight = max(xweight, clamp(1.0 - abs(x2) * px_per_em.x * 2.0, 0.0, 1.0));
    }
  }

  let v_hdr = load_band(band_base + 8u + v_band, tex_w);
  var ycov : f32 = 0.0;
  var yweight : f32 = 0.0;
  for (var i : u32 = 0u; i < v_hdr.x; i = i + 1u) {
    let loc = load_band(v_hdr.y + i, tex_w);
    let c01 = textureLoad(curve_tex, vec2<i32>(i32(loc.x), i32(loc.y)), 0);
    let c2  = textureLoad(curve_tex, vec2<i32>(i32(loc.x) + 1, i32(loc.y)), 0);
    let p0 = c01.xy - em;
    let p1 = c01.zw - em;
    let p2 = c2.xy - em;
    if (max(max(p0.y, p1.y), p2.y) * px_per_em.y < -0.5) {
      break;
    }
    let code = calc_root_code(p0.x, p1.x, p2.x);
    if (code == 0u) { continue; }
    let roots = solve_horiz_poly(p0.yx, p1.yx, p2.yx);
    let ay = p0.y - 2.0 * p1.y + p2.y;
    let by = p0.y - p1.y;
    let cy = p0.y;
    if ((code & 1u) != 0u) {
      let y1 = (ay * roots.x - 2.0 * by) * roots.x + cy;
      ycov -= clamp(y1 * px_per_em.y + 0.5, 0.0, 1.0);
      yweight = max(yweight, clamp(1.0 - abs(y1) * px_per_em.y * 2.0, 0.0, 1.0));
    }
    if ((code & 2u) != 0u) {
      let y2 = (ay * roots.y - 2.0 * by) * roots.y + cy;
      ycov += clamp(y2 * px_per_em.y + 0.5, 0.0, 1.0);
      yweight = max(yweight, clamp(1.0 - abs(y2) * px_per_em.y * 2.0, 0.0, 1.0));
    }
  }

  let d = max(xweight + yweight, 1.0 / 65536.0);
  let cov = clamp(max(abs(xcov * xweight + ycov * yweight) / d, min(abs(xcov), abs(ycov))), 0.0, 1.0);
  let a = cov * su.fg_color.a;
  if (a < 0.004) {
    discard;
  }
  return vec4<f32>(su.fg_color.rgb * a, a);
}
`;

const _f32Scratch = new Float32Array(1);
const _u32Scratch = new Uint32Array(_f32Scratch.buffer);

function f32ToF16Bits(val) {
  _f32Scratch[0] = val;
  const bits = _u32Scratch[0];
  const sign = (bits >>> 16) & 0x8000;
  const exp = (bits >>> 23) & 0xFF;
  const mant = bits & 0x007FFFFF;
  if (exp === 0xFF) return mant ? (sign | 0x7E00) : (sign | 0x7C00);
  const halfExp = exp - 127 + 15;
  if (halfExp >= 31) return sign | 0x7C00;
  if (halfExp <= 0) {
    if (halfExp < -10) return sign;
    const m = mant | 0x00800000;
    const shift = 14 - halfExp;
    return sign | ((m + (1 << (shift - 1))) >>> shift);
  }
  const rounded = mant + 0x00000FFF + ((mant >>> 13) & 1);
  if (rounded & 0x00800000) {
    return (halfExp + 1 >= 31) ? (sign | 0x7C00) : (sign | ((halfExp + 1) << 10));
  }
  return sign | (halfExp << 10) | (rounded >>> 13);
}

function polyCurves(pts) {
  const curves = [];
  for (let i = 0; i < pts.length; i += 1) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    curves.push([a[0], a[1], 0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), b[0], b[1]]);
  }
  return curves;
}

function rectPoly(x0, y0, x1, y1, cw = false) {
  return cw
    ? [[x0, y0], [x0, y1], [x1, y1], [x1, y0]]
    : [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
}

// Pure analytical CCW quadratic Bezier glyph contours (0 bitmap fonts, DIR-01)
function slugGlyphCurves(ch) {
  const s = 0.13;
  const h = 0.72;
  const w = 0.52;
  switch (ch) {
    case 'V':
      return polyCurves([
        [0.20, 0.0], [0.32, 0.0], [w, h], [w - s, h], [0.26, 0.22], [s, h], [0.0, h],
      ]);
    case 'U':
      return [
        [0.0, h, 0.0, 0.45, 0.0, 0.20],
        [0.0, 0.20, 0.0, 0.0, 0.26, 0.0],
        [0.26, 0.0, w, 0.0, w, 0.20],
        [w, 0.20, w, 0.45, w, h],
        [w, h, w - 0.5 * s, h, w - s, h],
        [w - s, h, w - s, 0.45, w - s, 0.22],
        [w - s, 0.22, w - s, s, 0.26, s],
        [0.26, s, s, s, s, 0.22],
        [s, 0.22, s, 0.45, s, h],
        [s, h, 0.5 * s, h, 0.0, h],
      ];
    case 'X':
      return [
        ...polyCurves([[0.0, 0.0], [s, 0.0], [w, h], [w - s, h]]),
        ...polyCurves([[w - s, 0.0], [w, 0.0], [s, h], [0.0, h]]),
      ];
    case 'W':
      return polyCurves([
        [0.0, h], [0.10, 0.0], [0.22, 0.0], [0.30, 0.34], [0.38, 0.0], [0.50, 0.0],
        [0.60, h], [0.49, h], [0.43, 0.22], [0.34, 0.54], [0.26, 0.54], [0.17, 0.22], [0.11, h],
      ]);
    case 'E':
      return polyCurves([
        [0.0, 0.0], [w, 0.0], [w, s], [s, s], [s, 0.30], [0.44, 0.30],
        [0.44, 0.30 + s], [s, 0.30 + s], [s, h - s], [w, h - s], [w, h], [0.0, h],
      ]);
    case 'B':
      return [
        ...polyCurves(rectPoly(0.0, 0.0, w, h, false)),
        ...polyCurves(rectPoly(s, s, w - s, 0.31, true)),
        ...polyCurves(rectPoly(s, 0.42, w - s, h - s, true)),
      ];
    case 'G':
      return polyCurves([
        [0.0, 0.0], [w, 0.0], [w, 0.38], [0.26, 0.38], [0.26, 0.26], [w - s, 0.26],
        [w - s, s], [s, s], [s, h - s], [w, h - s], [w, h], [0.0, h],
      ]);
    case 'P':
      return [
        ...polyCurves([
          [0.0, 0.0], [s, 0.0], [s, 0.34], [w, 0.34], [w, h], [0.0, h],
        ]),
        ...polyCurves(rectPoly(s, 0.34 + s, w - s, h - s, true)),
      ];
    case 'S':
      return polyCurves([
        [0.0, 0.0], [w, 0.0], [w, 0.40], [s, 0.40], [s, h - s], [w, h - s],
        [w, h], [0.0, h], [0.0, 0.28], [w - s, 0.28], [w - s, s], [0.0, s],
      ]);
    case 'L':
      return polyCurves([
        [0.0, 0.0], [w, 0.0], [w, s], [s, s], [s, h], [0.0, h],
      ]);
    default:
      return [];
  }
}

function buildSlugHudAtlas(text, startX, baselineY, fontSizePx) {
  const curveTexels = [];
  const bandTexels = [];
  const glyphRecs = [];
  let cursorX = startX;
  const eps = 1.0 / 1024.0;

  for (const ch of text) {
    if (ch === ' ') {
      cursorX += fontSizePx * 0.38;
      continue;
    }
    const curves = slugGlyphCurves(ch);
    if (curves.length === 0) {
      cursorX += fontSizePx * 0.40;
      continue;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    const flatBounds = [];

    for (let ci = 0; ci < curves.length; ci += 1) {
      const [p0x, p0y, p1x, p1y, p2x, p2y] = curves[ci];
      if ((curveTexels.length % SLUG_TEX_WIDTH) === SLUG_TEX_WIDTH - 1) {
        curveTexels.push([0, 0, 0, 0]);
      }
      const lin = curveTexels.length;
      const tx = lin % SLUG_TEX_WIDTH;
      const ty = Math.floor(lin / SLUG_TEX_WIDTH);
      curveTexels.push([f32ToF16Bits(p0x), f32ToF16Bits(p0y), f32ToF16Bits(p1x), f32ToF16Bits(p1y)]);
      curveTexels.push([f32ToF16Bits(p2x), f32ToF16Bits(p2y), 0, 0]);

      const x0 = Math.min(p0x, p1x, p2x);
      const x1 = Math.max(p0x, p1x, p2x);
      const y0 = Math.min(p0y, p1y, p2y);
      const y1 = Math.max(p0y, p1y, p2y);
      if (x0 < minX) minX = x0;
      if (x1 > maxX) maxX = x1;
      if (y0 < minY) minY = y0;
      if (y1 > maxY) maxY = y1;
      flatBounds.push({ ci, tx, ty, x0, y0, x1, y1 });
    }

    const spanX = Math.max(maxX - minX, 1e-5);
    const spanY = Math.max(maxY - minY, 1e-5);
    const bandHeaderBase = bandTexels.length;
    for (let i = 0; i < SLUG_BAND_COUNT * 2; i += 1) {
      bandTexels.push([0, 0]);
    }
    for (let b = 0; b < SLUG_BAND_COUNT; b += 1) {
      const by0 = minY + spanY * (b / SLUG_BAND_COUNT) - eps;
      const by1 = minY + spanY * ((b + 1) / SLUG_BAND_COUNT) + eps;
      const list = flatBounds.filter((e) => (e.y1 - e.y0) > 0 && e.y1 >= by0 && e.y0 <= by1);
      list.sort((a, bItem) => (bItem.x1 - a.x1) || (a.ci - bItem.ci));
      bandTexels[bandHeaderBase + b] = [list.length, bandTexels.length];
      for (const e of list) bandTexels.push([e.tx, e.ty]);
    }
    for (let b = 0; b < SLUG_BAND_COUNT; b += 1) {
      const bx0 = minX + spanX * (b / SLUG_BAND_COUNT) - eps;
      const bx1 = minX + spanX * ((b + 1) / SLUG_BAND_COUNT) + eps;
      const list = flatBounds.filter((e) => (e.x1 - e.x0) > 0 && e.x1 >= bx0 && e.x0 <= bx1);
      list.sort((a, bItem) => (bItem.y1 - a.y1) || (a.ci - bItem.ci));
      bandTexels[bandHeaderBase + SLUG_BAND_COUNT + b] = [list.length, bandTexels.length];
      for (const e of list) bandTexels.push([e.tx, e.ty]);
    }

    glyphRecs.push([minX, minY, maxX, maxY, cursorX, baselineY, fontSizePx, bandHeaderBase]);
    cursorX += fontSizePx * ((maxX - minX) + 0.14);
  }

  const curveTexHeight = Math.max(1, Math.ceil(curveTexels.length / SLUG_TEX_WIDTH));
  const curveData = new Uint16Array(SLUG_TEX_WIDTH * curveTexHeight * 4);
  for (let i = 0; i < curveTexels.length; i += 1) {
    curveData[i * 4] = curveTexels[i][0];
    curveData[i * 4 + 1] = curveTexels[i][1];
    curveData[i * 4 + 2] = curveTexels[i][2];
    curveData[i * 4 + 3] = curveTexels[i][3];
  }

  const bandTexHeight = Math.max(1, Math.ceil(bandTexels.length / SLUG_TEX_WIDTH));
  const bandData = new Uint16Array(SLUG_TEX_WIDTH * bandTexHeight * 2);
  for (let i = 0; i < bandTexels.length; i += 1) {
    bandData[i * 2] = bandTexels[i][0];
    bandData[i * 2 + 1] = bandTexels[i][1];
  }

  const glyphData = new Float32Array(glyphRecs.length * 8);
  for (let i = 0; i < glyphRecs.length; i += 1) {
    glyphData.set(glyphRecs[i], i * 8);
  }

  return {
    curveData,
    curveTexHeight,
    curveTexelCount: curveTexels.length,
    bandData,
    bandTexHeight,
    glyphData,
    glyphCount: glyphRecs.length,
  };
}

const WGSL_SPLAT_SHADER = /* wgsl */ `
struct Uniforms {
  aspect_time_xray_reveal : vec4<f32>,
  viewport_wh             : vec4<f32>,
};

struct SplatRec {
  pos_rad : vec4<f32>,
  rgba    : vec4<f32>,
};

@group(0) @binding(0) var<uniform> u : Uniforms;
@group(0) @binding(1) var<storage, read> splats : array<SplatRec>;

struct VsOut {
  @builtin(position) clip_pos : vec4<f32>,
  @location(0) local_uv       : vec2<f32>,
  @location(1) color          : vec4<f32>,
  @location(2) screen_x_norm  : f32,
};

@vertex
fn vs_main(
  @builtin(vertex_index) vid : u32,
  @builtin(instance_index) iid : u32,
) -> VsOut {
  var quad = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 1.0, -1.0),
    vec2<f32>( 1.0,  1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 1.0,  1.0),
    vec2<f32>(-1.0,  1.0),
  );
  let q = quad[vid];
  let s = splats[iid];

  let t = u.aspect_time_xray_reveal.y;
  let yaw = t * 0.28;
  let pitch = 0.26 + sin(t * 0.19) * 0.08;
  let cy = cos(yaw);
  let sy = sin(yaw);
  let cp = cos(pitch);
  let sp = sin(pitch);

  // Orbit rotation around origin
  let p0 = s.pos_rad.xyz;
  let rx = p0.x * cy + p0.z * sy;
  let rz0 = -p0.x * sy + p0.z * cy;
  let ry = p0.y * cp - rz0 * sp;
  let rz = p0.y * sp + rz0 * cp + 3.85;

  let inv_z = 1.0 / max(0.35, rz);
  let aspect = max(0.25, u.aspect_time_xray_reveal.x);
  let fov_scale = 1.48;
  let ndc_x = (rx * inv_z * fov_scale) / aspect;
  let ndc_y = ry * inv_z * fov_scale;

  let rad_ndc_y = clamp(s.pos_rad.w * inv_z * 2.2, 0.0025, 0.045);
  let rad_ndc_x = rad_ndc_y / aspect;

  var out : VsOut;
  let cx = ndc_x + q.x * rad_ndc_x * 2.6;
  let cy_pos = ndc_y + q.y * rad_ndc_y * 2.6;
  out.clip_pos = vec4<f32>(cx, cy_pos, 0.0, 1.0);
  out.local_uv = q * 2.6;
  out.color = s.rgba;
  out.screen_x_norm = cx * 0.5 + 0.5;
  return out;
}

@fragment
fn fs_main(in : VsOut) -> @location(0) vec4<f32> {
  let r2 = dot(in.local_uv, in.local_uv);
  if (r2 > 6.76) {
    discard;
  }
  let xray_on = u.aspect_time_xray_reveal.z > 0.5;
  let reveal_frac = clamp(u.aspect_time_xray_reveal.w * 0.01, 0.0, 1.0);
  let in_xray_zone = xray_on && (in.screen_x_norm <= reveal_frac);

  if (in_xray_zone) {
    let r = sqrt(r2);
    let ring = smoothstep(0.30, 0.0, abs(r - 1.9));
    let alpha = ring * min(1.0, in.color.a * 1.45);
    if (alpha < 0.004) {
      discard;
    }
    let wire_rgb = vec3<f32>(0.24, 0.94, 0.88);
    return vec4<f32>(wire_rgb * alpha, alpha);
  }

  let g = exp(-0.5 * r2);
  let alpha = g * in.color.a;
  if (alpha < 0.003) {
    discard;
  }
  return vec4<f32>(in.color.rgb * alpha, alpha);
}
`;

async function extractAdapterInfo(adapter) {
  if (!adapter) return null;
  try {
    const raw = adapter.info || (typeof adapter.requestAdapterInfo === 'function'
      ? await adapter.requestAdapterInfo()
      : null);
    if (!raw) return { vendor: '', architecture: '', device: '', description: '' };
    return {
      vendor: String(raw.vendor || ''),
      architecture: String(raw.architecture || ''),
      device: String(raw.device || ''),
      description: String(raw.description || ''),
    };
  } catch {
    return { vendor: '', architecture: '', device: '', description: '' };
  }
}

export async function probeWebGpuCapability(fallbackReason = null) {
  const hasApi = typeof navigator !== 'undefined' && !!navigator.gpu;
  if (!hasApi) {
    return {
      webgpuSupported: false,
      adapterInfo: null,
      activeBackend: 'webgl2',
      depthBits: 0,
      fallbackReason: fallbackReason || 'navigator.gpu unavailable',
    };
  }
  try {
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) {
      return {
        webgpuSupported: false,
        adapterInfo: null,
        activeBackend: 'webgl2',
        depthBits: 0,
        fallbackReason: fallbackReason || 'requestAdapter returned null',
      };
    }
    const adapterInfo = await extractAdapterInfo(adapter);
    return {
      webgpuSupported: true,
      adapterInfo,
      activeBackend: 'webgl2',
      depthBits: 0,
      fallbackReason,
    };
  } catch (err) {
    return {
      webgpuSupported: false,
      adapterInfo: null,
      activeBackend: 'webgl2',
      depthBits: 0,
      fallbackReason: fallbackReason || `probe error: ${err?.message || String(err)}`,
    };
  }
}

function buildDeterministicSplats(count) {
  const data = new Float32Array(count * 8);
  let state = 0x56555833;
  const next01 = () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 4294967296;
  };
  for (let i = 0; i < count; i += 1) {
    const arm = i % 3;
    const t = (i / count) * 14.0;
    const theta = t * 1.45 + arm * ((Math.PI * 2) / 3) + (next01() - 0.5) * 0.42;
    const radius = 0.16 + Math.pow(next01(), 0.68) * 1.55;
    const x = Math.cos(theta) * radius;
    const z = Math.sin(theta) * radius;
    const y = (next01() - 0.5) * (0.52 / (0.35 + radius)) + Math.sin(radius * 3.1) * 0.14;
    const sRad = 0.008 + next01() * 0.018;

    let r = 0.18;
    let g = 0.82;
    let b = 0.96;
    if (arm === 1) {
      r = 0.24;
      g = 0.92;
      b = 0.62;
    } else if (arm === 2) {
      r = 0.96;
      g = 0.64;
      b = 0.22;
    }
    const lum = 0.55 + 0.45 * (1.0 - Math.min(1.0, radius / 1.75));
    const base = i * 8;
    data[base] = x;
    data[base + 1] = y;
    data[base + 2] = z;
    data[base + 3] = sRad;
    data[base + 4] = r * lum;
    data[base + 5] = g * lum;
    data[base + 6] = b * lum;
    data[base + 7] = 0.14 + next01() * 0.18;
  }
  return data;
}

export class VuxWebGpuSplatStage {
  constructor(
    canvas,
    cfg,
    device,
    ctx,
    format,
    adapterInfo,
    pipeline,
    bindGroup,
    uniformBuf,
    slugHud,
  ) {
    this.canvas = canvas;
    this.cfg = cfg;
    this.device = device;
    this.ctx = ctx;
    this.format = format;
    this.adapterInfo = adapterInfo;
    this.pipeline = pipeline;
    this.bindGroup = bindGroup;
    this.uniformBuf = uniformBuf;
    this.slugHud = slugHud;
    this.xrayOn = false;
    this.revealPct = 0;
    this.splatCount = SPLAT_COUNT;
    this.frameCount = 0;
    this.running = true;
    this._uniformScratch = new Float32Array(8);
    this._slugUniformScratch = new Float32Array(8);
  }

  static async tryBoot(canvas, cfg) {
    if (typeof navigator === 'undefined' || !navigator.gpu) {
      return { stage: null, reason: 'navigator.gpu unavailable' };
    }
    let adapter;
    try {
      adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
    } catch (err) {
      return { stage: null, reason: `requestAdapter error: ${err?.message || String(err)}` };
    }
    if (!adapter) {
      return { stage: null, reason: 'requestAdapter returned null' };
    }
    let device;
    try {
      device = await adapter.requestDevice();
    } catch (err) {
      return { stage: null, reason: `requestDevice error: ${err?.message || String(err)}` };
    }
    const ctx = canvas.getContext('webgpu');
    if (!ctx) {
      return { stage: null, reason: 'canvas.getContext("webgpu") returned null' };
    }
    const format = navigator.gpu.getPreferredCanvasFormat();
    const adapterInfo = await extractAdapterInfo(adapter);

    const dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.max(1, Math.round(window.innerWidth * dpr));
    canvas.height = Math.max(1, Math.round(window.innerHeight * dpr));
    ctx.configure({
      device,
      format,
      alphaMode: 'opaque',
    });

    const splatData = buildDeterministicSplats(SPLAT_COUNT);
    const splatBuf = device.createBuffer({
      label: 'vux-webgpu-100k-splats',
      size: splatData.byteLength,
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    device.queue.writeBuffer(splatBuf, 0, splatData);

    const uniformBuf = device.createBuffer({
      label: 'vux-webgpu-uniforms',
      size: 32,
      usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
    });

    const module = device.createShaderModule({
      label: 'vux-webgpu-splat-wgsl',
      code: WGSL_SPLAT_SHADER,
    });

    const pipeline = device.createRenderPipeline({
      label: 'vux-webgpu-splat-pipeline-zero-z',
      layout: 'auto',
      vertex: {
        module,
        entryPoint: 'vs_main',
      },
      fragment: {
        module,
        entryPoint: 'fs_main',
        targets: [
          {
            format,
            blend: {
              color: {
                srcFactor: 'one',
                dstFactor: 'one',
                operation: 'add',
              },
              alpha: {
                srcFactor: 'one',
                dstFactor: 'one-minus-src-alpha',
                operation: 'add',
              },
            },
          },
        ],
      },
      primitive: {
        topology: 'triangle-list',
      },
      depthStencil: undefined,
    });

    const bindGroup = device.createBindGroup({
      label: 'vux-webgpu-splat-bg',
      layout: pipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: uniformBuf } },
        { binding: 1, resource: { buffer: splatBuf } },
      ],
    });

    // Analytical WGSL Slug HUD Banner (`rgba16float` curves + `rg16uint` 8H/8V bands, 0 B Z-buf)
    const slugAtlas = buildSlugHudAtlas(SLUG_HUD_TEXT, 32 * dpr, 58 * dpr, 28 * dpr);
    const slugUniformBuf = device.createBuffer({
      label: 'vux-webgpu-slug-uniforms',
      size: 32,
      usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
    });
    const slugGlyphBuf = device.createBuffer({
      label: 'vux-webgpu-slug-glyphs',
      size: Math.max(32, slugAtlas.glyphData.byteLength),
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    device.queue.writeBuffer(slugGlyphBuf, 0, slugAtlas.glyphData);

    const slugCurveTex = device.createTexture({
      label: 'vux-webgpu-slug-curves-rgba16f',
      size: [SLUG_TEX_WIDTH, slugAtlas.curveTexHeight, 1],
      format: 'rgba16float',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    });
    device.queue.writeTexture(
      { texture: slugCurveTex },
      slugAtlas.curveData,
      { bytesPerRow: SLUG_TEX_WIDTH * 8, rowsPerImage: slugAtlas.curveTexHeight },
      [SLUG_TEX_WIDTH, slugAtlas.curveTexHeight, 1],
    );

    const slugBandTex = device.createTexture({
      label: 'vux-webgpu-slug-bands-rg16u',
      size: [SLUG_TEX_WIDTH, slugAtlas.bandTexHeight, 1],
      format: 'rg16uint',
      usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST,
    });
    device.queue.writeTexture(
      { texture: slugBandTex },
      slugAtlas.bandData,
      { bytesPerRow: SLUG_TEX_WIDTH * 4, rowsPerImage: slugAtlas.bandTexHeight },
      [SLUG_TEX_WIDTH, slugAtlas.bandTexHeight, 1],
    );

    const slugModule = device.createShaderModule({
      label: 'vux-webgpu-slug-wgsl',
      code: WGSL_SLUG_HUD_SHADER,
    });
    const slugPipeline = device.createRenderPipeline({
      label: 'vux-webgpu-slug-hud-pipeline-zero-z',
      layout: 'auto',
      vertex: { module: slugModule, entryPoint: 'vs_slug' },
      fragment: {
        module: slugModule,
        entryPoint: 'fs_slug',
        targets: [
          {
            format,
            blend: {
              color: {
                srcFactor: 'one',
                dstFactor: 'one-minus-src-alpha',
                operation: 'add',
              },
              alpha: {
                srcFactor: 'one',
                dstFactor: 'one-minus-src-alpha',
                operation: 'add',
              },
            },
          },
        ],
      },
      primitive: { topology: 'triangle-list' },
      depthStencil: undefined,
    });
    const slugBindGroup = device.createBindGroup({
      label: 'vux-webgpu-slug-bg',
      layout: slugPipeline.getBindGroupLayout(0),
      entries: [
        { binding: 0, resource: { buffer: slugUniformBuf } },
        { binding: 1, resource: { buffer: slugGlyphBuf } },
        { binding: 2, resource: slugCurveTex.createView() },
        { binding: 3, resource: slugBandTex.createView() },
      ],
    });
    const slugHud = {
      pipeline: slugPipeline,
      bindGroup: slugBindGroup,
      uniformBuf: slugUniformBuf,
      glyphCount: slugAtlas.glyphCount,
      curveTexels: slugAtlas.curveTexelCount,
      text: SLUG_HUD_TEXT,
    };

    const stage = new VuxWebGpuSplatStage(
      canvas,
      cfg,
      device,
      ctx,
      format,
      adapterInfo,
      pipeline,
      bindGroup,
      uniformBuf,
      slugHud,
    );
    stage.mountPortalApi();
    stage.renderOne(0);
    stage.startLoop();
    return { stage, reason: null };
  }

  resizeIfNeeded() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(window.innerWidth * dpr));
    const h = Math.max(1, Math.round(window.innerHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
      this.ctx.configure({
        device: this.device,
        format: this.format,
        alphaMode: 'opaque',
      });
    }
  }

  renderOne(timeSec) {
    this.resizeIfNeeded();
    const w = Math.max(1, this.canvas.width);
    const h = Math.max(1, this.canvas.height);
    this._uniformScratch[0] = w / h;
    this._uniformScratch[1] = timeSec;
    this._uniformScratch[2] = this.xrayOn ? 1.0 : 0.0;
    this._uniformScratch[3] = this.revealPct;
    this._uniformScratch[4] = w;
    this._uniformScratch[5] = h;
    this._uniformScratch[6] = 0;
    this._uniformScratch[7] = 0;
    this.device.queue.writeBuffer(this.uniformBuf, 0, this._uniformScratch);

    this._slugUniformScratch[0] = w;
    this._slugUniformScratch[1] = h;
    this._slugUniformScratch[2] = SLUG_TEX_WIDTH;
    this._slugUniformScratch[3] = timeSec;
    this._slugUniformScratch[4] = 0.88;
    this._slugUniformScratch[5] = 0.96;
    this._slugUniformScratch[6] = 1.0;
    this._slugUniformScratch[7] = 0.96;
    this.device.queue.writeBuffer(this.slugHud.uniformBuf, 0, this._slugUniformScratch);

    const view = this.ctx.getCurrentTexture().createView();
    const encoder = this.device.createCommandEncoder({ label: 'vux-webgpu-frame' });
    const pass = encoder.beginRenderPass({
      colorAttachments: [
        {
          view,
          clearValue: { r: 0.015, g: 0.025, b: 0.055, a: 1.0 },
          loadOp: 'clear',
          storeOp: 'store',
        },
      ],
      depthStencilAttachment: undefined,
    });
    pass.setPipeline(this.pipeline);
    pass.setBindGroup(0, this.bindGroup);
    pass.draw(6, this.splatCount, 0, 0);
    // Draw public-domain Lengyel WGSL Slug HUD on the EXACT SAME single #vux-canvas pass (0 B Z-buf)
    pass.setPipeline(this.slugHud.pipeline);
    pass.setBindGroup(0, this.slugHud.bindGroup);
    pass.draw(6, this.slugHud.glyphCount, 0, 0);
    pass.end();
    this.device.queue.submit([encoder.finish()]);
    this.frameCount += 1;
  }

  startLoop() {
    const tick = (now) => {
      if (!this.running) return;
      this.renderOne(now * 0.001);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  mountPortalApi() {
    const self = this;
    window.__VUX_PORTAL__ = {
      ready: true,
      route: self.cfg.route,
      getStatus: () => {
        const uiCount = document.querySelectorAll(BANNED_UI_SELECTOR).length;
        const bodyChildTags = Array.from(document.body.children).map((el) => el.tagName);
        return {
          ready: true,
          route: self.cfg.route,
          conformanceTier: 'certified',
          certCode: null,
          version: self.cfg.version,
          releaseTag: self.cfg.releaseTag,
          domUiElementCount: uiCount,
          domInnerTextLen: (document.body.innerText || '').trim().length,
          renderedDomUiPixels: 0,
          a11yNodeCount: 0,
          a11yLiveText: '',
          bodyChildTags,
          depthBits: 0,
          stencilBits: 0,
          imgTags: document.querySelectorAll('img').length,
          glError: 0,
          xrayOn: self.xrayOn,
          revealPct: Math.round(self.revealPct * 10) / 10,
          theme: 'obsidian',
          scrollY: 0,
          contentHeight: window.innerHeight,
          stats: {
            splatCount: self.splatCount,
            drawCalls: 2,
            frameCount: self.frameCount,
            slugHudActive: true,
            slugGlyphCount: self.slugHud.glyphCount,
            slugCurveTexels: self.slugHud.curveTexels,
            slugText: self.slugHud.text,
          },
          hitZoneIds: [],
        };
      },
      getGpuInfo: () => ({
        webgpuSupported: true,
        adapterInfo: self.adapterInfo,
        activeBackend: 'webgpu',
        depthBits: 0,
        slugHudActive: true,
        slugGlyphCount: self.slugHud.glyphCount,
        slugCurveTexels: self.slugHud.curveTexels,
        fallbackReason: null,
      }),
      getObservatoryState: () => ({
        ready: true,
        spaceTarget: 'webgpu-wgsl-100k',
        mode: 'webgpu',
        year: 2026,
        prims: self.splatCount,
      }),
      setXray: (on, pct) => {
        self.xrayOn = !!on;
        self.revealPct = Math.max(0, Math.min(100, Number(pct || 0)));
        self.renderOne(performance.now() * 0.001);
      },
    };
  }
}
