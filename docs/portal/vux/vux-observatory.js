// VectorUX 4-Layer Planetary Splat Observatory — 100% Pure-VectorUX Zero-DOM WebGL2
// 0-Byte Hardware Z-Buffer HDR16F + Dual-Scale Optical Bloom + ACES Filmic Composite,
// Pure-WebGL2 Adaptive Zenith Telescope / Seismic Seismogram Lens, Bortle Histogram & HUD.
// Zero Canvas2D, Zero HTML DOM, Synchronized with Global VectorUX Toggle & Reveal Slider.

import { FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD } from './vux-fonts.js';
import { TOPBAR_H } from './vux-ui.js';

function linearToSrgb(c) {
  const x = Math.max(0, Math.min(1, c));
  return x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
}
function oklchToRgb(L, C, hDeg) {
  const hr = (hDeg * Math.PI) / 180, a = C * Math.cos(hr), b = C * Math.sin(hr);
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b;
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b;
  const s_ = L - 0.0894841775 * a - 1.2914855480 * b;
  const l = l_ * l_ * l_, m = m_ * m_ * m_, s = s_ * s_ * s_;
  return [
    linearToSrgb(+4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    linearToSrgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    linearToSrgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
  ];
}
function oklchDataCylinderColor(tNorm) {
  const t = Math.max(0, Math.min(1, tNorm));
  const L = 0.40 + 0.42 * t;
  const C = 0.08 * Math.sin((Math.PI * (L - 0.15)) / 0.80);
  return oklchToRgb(L, Math.max(0.01, C), 262 - 186 * t);
}
function jewelCityColor(sqm) {
  const t = Math.max(0, Math.min(1, (22.0 - sqm) / 5.6));
  const stops = [
    [0.00, [0.04, 0.86, 1.00]],
    [0.25, [0.02, 0.98, 0.68]],
    [0.52, [1.00, 0.78, 0.14]],
    [0.78, [1.00, 0.28, 0.56]],
    [1.00, [1.00, 0.92, 0.66]],
  ];
  for (let i = 0; i < stops.length - 1; i++) {
    const [t0, c0] = stops[i], [t1, c1] = stops[i + 1];
    if (t <= t1) {
      const u = (t - t0) / Math.max(1e-5, t1 - t0);
      return [c0[0] + (c1[0] - c0[0]) * u, c0[1] + (c1[1] - c0[1]) * u, c0[2] + (c1[2] - c0[2]) * u];
    }
  }
  return stops[stops.length - 1][1];
}
function deltaColor(d) {
  if (d === null) return [0.22, 0.38, 0.62];
  if (d >= 0) { const u = Math.min(1, d / 2.0); return [0.76 + 0.24 * u, 0.12 + 0.26 * (1 - u), 0.48 + 0.22 * u]; }
  const u = Math.min(1, -d / 2.0); return [0.02, 0.80 + 0.20 * u, 0.72 + 0.22 * u];
}
function seismicDepthColor(depthKm) {
  if (depthKm < 60) return [1.00, 0.36, 0.16];
  if (depthKm < 220) return [1.00, 0.14, 0.42];
  return [0.72, 0.18, 1.00];
}
function sqmToBortle(sqm) {
  if (sqm >= 21.85) return 1; if (sqm >= 21.50) return 2; if (sqm >= 21.20) return 3;
  if (sqm >= 20.40) return 4; if (sqm >= 19.50) return 5; if (sqm >= 18.90) return 6;
  if (sqm >= 18.40) return 7; if (sqm >= 17.80) return 8; return 9;
}
function sqmToArtRatio(sqm) { return Math.max(0, Math.pow(10, 0.4 * (22.0 - sqm)) - 1); }
function sqmToStars(sqm) {
  const nelm = Math.max(0.5, Math.min(7.2, (sqm - 15.6) * 1.12));
  return Math.round(Math.max(15, Math.min(5000, 2.2 * Math.pow(3.05, nelm))));
}
function llToSphere(lat, lon, r) {
  const latR = (lat * Math.PI) / 180, lonR = (lon * Math.PI) / 180;
  const cl = Math.cos(latR), sl = Math.sin(latR), co = Math.cos(lonR), so = Math.sin(lonR);
  return [cl * co * r, sl * r, -cl * so * r];
}
function llBasis(lat, lon) {
  const latR = (lat * Math.PI) / 180, lonR = (lon * Math.PI) / 180;
  const cl = Math.cos(latR), sl = Math.sin(latR), co = Math.cos(lonR), so = Math.sin(lonR);
  return { normal: [cl * co, sl, -cl * so], east: [-so, 0, -co], north: [-sl * co, cl, sl * so] };
}
function mat4Mul(a, b) {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  return o;
}
function normalize3(v) { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; }
function cross3(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
function dot3(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

const FULLSCREEN_VS = `#version 300 es
precision highp float;
out vec2 v_ndc; out vec2 v_uv;
void main() {
  vec2 pos = vec2(float((gl_VertexID & 1) << 2) - 1.0, float((gl_VertexID & 2) << 1) - 1.0);
  v_ndc = pos; v_uv = pos * 0.5 + 0.5; gl_Position = vec4(pos, 0.0, 1.0);
}`;

const BACKDROP_FS = `#version 300 es
precision highp float;
in vec2 v_ndc; in vec2 v_uv;
uniform vec3 u_camPos; uniform vec3 u_camRight; uniform vec3 u_camUp; uniform vec3 u_camFwd;
uniform vec2 u_tanHalf; uniform float u_globeAlpha; uniform float u_slabAlpha;
uniform float u_seismicOn; uniform float u_time; uniform float u_revealX;
out vec4 fragColor;

float hash21(vec2 p) { p = fract(p * vec2(234.34, 435.345)); p += dot(p, p + 34.23); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash21(i), hash21(i + vec2(1,0)), f.x), mix(hash21(i + vec2(0,1)), hash21(i + vec2(1,1)), f.x), f.y);
}
float fbm(vec2 p) { float v = 0.0, a = 0.5; for (int i = 0; i < 4; i++) { v += a * noise(p); p *= 2.04; a *= 0.5; } return v; }

void main() {
  vec3 rd = normalize(u_camFwd + v_ndc.x * u_tanHalf.x * u_camRight + v_ndc.y * u_tanHalf.y * u_camUp);
  vec2 sph = vec2(atan(rd.z, rd.x), asin(clamp(rd.y, -1.0, 1.0)));

  float gal = exp(-pow(dot(rd, normalize(vec3(0.28, 0.78, 0.56))) * 3.4, 2.0));
  float neb1 = fbm(sph * 3.2 + vec2(1.4, 0.7));
  float neb2 = fbm(sph * 6.5 - vec2(0.8, 2.1));
  vec3 col = vec3(0.008, 0.013, 0.032);
  col += vec3(0.026, 0.064, 0.140) * gal * (0.45 + 0.85 * neb1);
  col += vec3(0.010, 0.082, 0.080) * gal * smoothstep(0.45, 0.82, neb2) * 0.50;
  col += vec3(0.062, 0.022, 0.112) * pow(gal, 1.6) * smoothstep(0.50, 0.85, neb1) * 0.60;

  for (int layer = 0; layer < 2; layer++) {
    float scale = (layer == 0) ? 78.0 : 150.0;
    vec2 grid = sph * scale + vec2(float(layer) * 19.3);
    vec2 id = floor(grid), gv = fract(grid) - 0.5;
    float rnd = hash21(id);
    if (rnd > ((layer == 0) ? 0.964 : 0.956)) {
      vec2 dv = gv - (vec2(hash21(id + 5.3), hash21(id + 11.9)) - 0.5) * 0.65;
      float d = length(dv);
      float tw = 0.74 + 0.26 * sin(u_time * (1.8 + fract(rnd * 43.0) * 3.0) + rnd * 62.0);
      float core = smoothstep(0.14, 0.01, d);
      float spike = (layer == 0 && rnd > 0.992) ? (exp(-abs(dv.x)*34.0)*exp(-abs(dv.y)*5.0) + exp(-abs(dv.y)*34.0)*exp(-abs(dv.x)*5.0))*0.52 : 0.0;
      vec3 sCol = mix(vec3(0.64, 0.88, 1.0), vec3(1.0, 0.88, 0.68), fract(rnd * 117.0));
      col += sCol * (core * (0.55 + 0.9 * fract(rnd * 29.0)) + spike) * tw;
    }
  }

  if (u_slabAlpha > 0.01) {
    col += vec3(0.015, 0.18, 0.16) * exp(-pow((v_uv.y - 0.66) * 3.4, 2.0)) * 0.18 * u_slabAlpha;
    col += vec3(0.18, 0.025, 0.08) * exp(-pow((v_uv.y - 0.26) * 3.8, 2.0)) * 0.22 * u_slabAlpha * u_seismicOn;
  }

  if (u_globeAlpha > 0.005) {
    float b = dot(u_camPos, rd);
    float cAtm = dot(u_camPos, u_camPos) - 1.24 * 1.24;
    if (b * b - cAtm > 0.0) {
      float cEarth = dot(u_camPos, u_camPos) - 0.996 * 0.996;
      float hEarth = b * b - cEarth;
      if (hEarth > 0.0) {
        float t = -b - sqrt(hEarth);
        if (t > 0.0) {
          vec3 p = u_camPos + rd * t;
          vec3 n = normalize(p);
          float ndv = max(0.0, dot(n, -rd));
          float fresnel = pow(1.0 - ndv, 3.0);
          float innerRim = pow(1.0 - ndv, 6.5);
          float diff = max(0.0, dot(n, normalize(vec3(-0.55, 0.45, 0.70))));
          vec3 surf = vec3(0.012, 0.024, 0.054) * (0.52 + 0.55 * diff);
          surf += vec3(0.42, 0.05, 0.16) * pow(ndv, 3.4) * 0.12 * u_seismicOn;
          surf += vec3(0.06, 0.44, 0.92) * fresnel * 0.85 + vec3(0.08, 0.92, 0.78) * innerRim * 0.72;
          if (u_revealX > 0.5 && gl_FragCoord.x <= u_revealX) {
            float latL = abs(fract((asin(clamp(n.y,-1.0,1.0))*57.2958)/15.0) - 0.5);
            float lonL = abs(fract((atan(n.z,n.x)*57.2958)/15.0) - 0.5);
            float wireG = max(1.0 - smoothstep(0.0, 0.04, latL), 1.0 - smoothstep(0.0, 0.04, lonL));
            surf = mix(vec3(0.008, 0.018, 0.042), vec3(0.14, 0.76, 0.98), wireG * 0.65) + vec3(0.08, 0.85, 0.72) * innerRim;
          }
          col = mix(col, surf, u_globeAlpha);
        }
      } else {
        float dEdge = max(0.0, length(u_camPos - rd * b) - 0.996);
        vec3 atmCol = vec3(0.10, 0.68, 1.0) * exp(-dEdge * 34.0) * 0.92 + vec3(0.04, 0.36, 0.76) * exp(-dEdge * 12.0) * 0.40;
        col += atmCol * u_globeAlpha;
      }
    }
  }
  fragColor = vec4(col, 1.0);
}`;

const LINE_VS = `#version 300 es
precision highp float;
layout(location=0) in vec3 a_pos; layout(location=1) in vec4 a_col;
uniform mat4 u_mvp; out vec4 v_col;
void main() { gl_Position = u_mvp * vec4(a_pos, 1.0); v_col = a_col; }`;

const LINE_FS = `#version 300 es
precision highp float; in vec4 v_col; out vec4 fragColor;
void main() { fragColor = vec4(v_col.rgb * v_col.a, v_col.a); }`;

const RIBBON_VS = `#version 300 es
precision highp float;
layout(location=0) in vec3 a_basePos; layout(location=1) in vec3 a_upVec;
layout(location=2) in vec3 a_swayVec; layout(location=3) in vec4 a_uvMeta;
layout(location=4) in vec4 a_color;
uniform mat4 u_mvp; uniform float u_time; uniform float u_auroraMix;
out vec4 v_uvMeta; out vec4 v_color;
void main() {
  float u = a_uvMeta.x, h = a_uvMeta.y, ph = a_uvMeta.z;
  float wave = sin(u * 3.4 - u_time * 1.45 + ph) * 0.65 + sin(u * 6.8 + u_time * 2.05 - ph * 0.7) * 0.35;
  vec3 pos = a_basePos + a_upVec * (h * (1.0 + 0.16 * sin(u * 2.6 + u_time * 1.2 + ph)))
           + a_swayVec * (wave * h * h * 0.046 * u_auroraMix);
  gl_Position = u_mvp * vec4(pos, 1.0);
  v_uvMeta = a_uvMeta; v_color = a_color;
}`;

const RIBBON_FS = `#version 300 es
precision highp float; in vec4 v_uvMeta; in vec4 v_color;
uniform float u_time; uniform float u_auroraMix; uniform int u_renderMode; uniform float u_revealX;
out vec4 fragColor;
void main() {
  if (u_auroraMix < 0.01) discard;
  if (u_revealX > 0.5 && gl_FragCoord.x <= u_revealX) {
    // Wireframe rib iso-contours in X-Ray mode
    float gridU = 1.0 - smoothstep(0.0, 0.09, abs(fract(v_uvMeta.x * 3.0) - 0.5));
    float gridH = 1.0 - smoothstep(0.0, 0.09, abs(fract(v_uvMeta.y * 4.0) - 0.5));
    float g = max(gridU, gridH);
    if (g < 0.05) discard;
    fragColor = vec4(vec3(0.04, 0.96, 0.78) * g * 0.65, g * 0.65);
    return;
  }
  float u = v_uvMeta.x, h = v_uvMeta.y, ph = v_uvMeta.z, contam = v_uvMeta.w;
  float drift = u * 7.5 - u_time * 1.65 + ph + sin(h * 3.2 - u_time * 0.9) * 0.65;
  float rays = 0.24 + 0.58 * pow(0.5 + 0.5 * sin(drift * 2.2), 2.2)
             + 0.42 * pow(0.5 + 0.5 * sin(drift * 4.7 + u_time * 1.1 + 1.7), 3.0) * (0.5 + 0.5 * cos(u * 24.0 + u_time * 2.4 - h * 2.0));
  float lowerEdge = smoothstep(0.0, 0.14, h);
  float brightRim = exp(-pow((h - 0.14) * 7.8, 2.0));
  float upperVeil = exp(-pow(max(0.0, h - 0.12) * 2.25, 1.35));
  float density = lowerEdge * (upperVeil * rays + brightRim * 0.62);
  vec3 col;
  if (u_renderMode == 0) {
    vec3 emerald = vec3(0.00, 1.00, 0.62), cyan = vec3(0.02, 0.88, 1.00);
    vec3 violet = vec3(0.58, 0.16, 1.00), magenta = vec3(1.00, 0.16, 0.58), goldRim = vec3(1.00, 0.78, 0.18);
    float sh = 0.5 + 0.5 * sin(u * 2.4 + u_time * 1.15 + ph);
    vec3 lowCol = mix(mix(emerald, cyan, sh * 0.42 + (1.0 - contam) * 0.35), goldRim, brightRim * contam * 0.55);
    vec3 highCol = mix(violet, magenta, contam * 0.65 + sh * 0.30);
    col = mix(lowCol, highCol, smoothstep(0.28, 0.82, h)) + emerald * brightRim * 0.34;
  } else if (u_renderMode == 2) {
    vec3 topTint = (v_color.r > v_color.g) ? vec3(0.72, 0.12, 1.00) : vec3(0.04, 0.96, 0.95);
    col = mix(v_color.rgb, topTint, smoothstep(0.25, 0.85, h) * 0.72);
  } else {
    col = v_color.rgb * (0.75 + 0.45 * rays);
  }
  float alpha = clamp(v_color.a * density * u_auroraMix, 0.0, 1.1);
  if (alpha < 0.004) discard;
  fragColor = vec4(col * alpha, alpha);
}`;

const OBS_SPLAT_VS = `#version 300 es
precision highp float;
layout(location=0) in vec2 a_corner;
layout(location=1) in vec2 a_centerNdc;
layout(location=2) in vec4 a_axesPx;
layout(location=3) in vec4 a_color;
layout(location=4) in vec4 a_meta;
uniform vec2 u_viewport;
out vec2 v_localSigma; out vec4 v_color; out vec4 v_meta;
void main() {
  v_localSigma = a_corner * 3.0;
  vec2 off = a_corner.x * a_axesPx.xy + a_corner.y * a_axesPx.zw;
  gl_Position = vec4(a_centerNdc + (off * 2.0) / u_viewport, 0.0, 1.0);
  v_color = a_color; v_meta = a_meta;
}`;

const OBS_SPLAT_FS = `#version 300 es
precision highp float;
in vec2 v_localSigma; in vec4 v_color; in vec4 v_meta;
uniform int u_renderMode; uniform float u_time; uniform float u_auroraMix; uniform float u_revealX;
out vec4 fragColor;

void main() {
  float r2 = dot(v_localSigma, v_localSigma);
  float layer = v_meta.x, hi = v_meta.y, phase = v_meta.z, param = v_meta.w;
  float r = sqrt(max(r2, 1e-8));
  float fw = max(fwidth(r), 0.02);
  bool forceWire = (u_renderMode == 3) || ((u_revealX > 0.5) && (gl_FragCoord.x <= u_revealX));

  if (layer >= 4.5) {
    float ca = cos(u_time * 0.85 + phase), sa = sin(u_time * 0.85 + phase);
    vec2 q = vec2(v_localSigma.x * ca - v_localSigma.y * sa, v_localSigma.x * sa + v_localSigma.y * ca);
    float dDiam = abs(q.x) + abs(q.y);
    float outerRing = 1.0 - smoothstep(0.0, fw * 1.6, abs(dDiam - 2.1));
    float innerCore = 1.0 - smoothstep(0.0, fw * 1.4, dDiam - 0.62);
    float crossStar = (exp(-abs(v_localSigma.x)*4.2)*exp(-abs(v_localSigma.y)*0.9) + exp(-abs(v_localSigma.y)*4.2)*exp(-abs(v_localSigma.x)*0.9)) * 0.85;
    float a = clamp(max(max(outerRing, innerCore), crossStar) * v_color.a, 0.0, 1.2);
    if (a < 0.01) discard;
    vec3 c = mix(v_color.rgb, vec3(1.0, 0.99, 0.92), innerCore * 0.8 + hi * 0.35);
    fragColor = vec4(c * a * 1.35, min(1.0, a));
    return;
  }
  if (layer >= 2.5 && layer < 3.5) {
    if (r2 > 9.0) discard;
    float waveT = fract(u_time * (0.45 + 0.15 * param) + phase);
    float rad1 = waveT * 2.85, rad2 = fract(waveT + 0.5) * 2.85;
    float ring1 = (1.0 - smoothstep(0.0, fw * 2.2, abs(r - rad1))) * (1.0 - waveT);
    float ring2 = (1.0 - smoothstep(0.0, fw * 2.2, abs(r - rad2))) * (1.0 - fract(waveT + 0.5));
    float a = clamp(max(ring1, ring2) * v_color.a, 0.0, 1.0);
    if (a < 0.01) discard;
    fragColor = vec4(v_color.rgb * a * 1.45, a);
    return;
  }
  if (layer >= 3.5 && layer < 4.5) {
    if (r2 > 9.0) discard;
    if (forceWire) {
      float rg = 1.0 - smoothstep(0.0, fw * 1.8, abs(r - 1.8));
      if (rg < 0.05) discard;
      fragColor = vec4(vec3(0.65, 0.42, 1.0) * rg * 0.45, rg * 0.45);
      return;
    }
    float swirl = 0.70 + 0.30 * sin(u_time * 1.45 + phase + v_localSigma.x * 1.8 - v_localSigma.y * 1.2);
    float g = exp(-0.62 * r2) * swirl;
    float a = clamp(v_color.a * g, 0.0, 0.35);
    if (a < 0.002) discard;
    vec3 col = mix(vec3(0.42, 0.10, 1.00), vec3(0.76, 0.16, 0.98), 0.20 + 0.72 * param);
    fragColor = vec4(col * a * 0.92, a);
    return;
  }
  if (layer >= 1.5 && layer < 2.5) {
    if (r2 > 9.0) discard;
    float pulse = 0.82 + 0.18 * sin(u_time * 3.0 + phase * 4.0);
    float core = exp(-1.5 * r2) * pulse;
    float rim = (1.0 - smoothstep(0.0, fw * 1.8, abs(r - 1.6))) * (0.45 + 0.55 * hi);
    float a = clamp((core + rim) * v_color.a, 0.0, 1.2);
    if (a < 0.008) discard;
    vec3 c = mix(v_color.rgb, vec3(1.0, 0.92, 0.86), exp(-3.5 * r2) * 0.75 + hi * 0.3);
    fragColor = vec4(c * a * 1.25, min(1.0, a));
    return;
  }
  if (forceWire) {
    if (r2 > 9.0) discard;
    float pulse = 1.0 + 0.06 * u_auroraMix * sin(u_time * 2.2 + phase);
    float rp = r / pulse;
    float ring2 = 1.0 - smoothstep(0.0, fw * 1.5, abs(rp - 2.0));
    float ring1 = (1.0 - smoothstep(0.0, fw * 1.4, abs(rp - 1.0))) * 0.28;
    float ax = (1.0 - smoothstep(0.0, fw * 1.2, abs(v_localSigma.y))) * step(rp, 2.0) * 0.35;
    float ay = (1.0 - smoothstep(0.0, fw * 1.2, abs(v_localSigma.x))) * step(rp, 2.0) * 0.35;
    float cd = 1.0 - smoothstep(0.20, 0.34, r);
    float a = clamp(max(max(ring2, ring1), max(max(ax, ay), cd)), 0.0, 1.0);
    if (a < 0.01) discard;
    vec3 c = mix(v_color.rgb, vec3(0.04, 0.96, 0.78), 0.28);
    if (hi > 0.5) c = vec3(1.0, 0.96, 0.72);
    float outA = a * clamp(v_color.a * 1.3 + 0.28, 0.28, 0.98);
    fragColor = vec4(c * outA * 1.25, outA);
    return;
  }
  if (layer >= 0.5 && layer < 1.5 && u_auroraMix > 0.01) {
    float h = clamp((v_localSigma.y + 3.0) / 6.0, 0.0, 1.0);
    float w1 = sin(v_localSigma.x * 1.25 + phase - u_time * 1.65 + h * 1.8);
    float w2 = sin(v_localSigma.x * 2.55 - phase * 0.8 + u_time * 2.20 - h * 2.5);
    float xFold = v_localSigma.x + (0.68 * w1 + 0.28 * w2) * (0.20 + 0.80 * h);
    float ray = clamp(0.52 + 0.34 * sin(xFold * 4.5 + u_time * 2.05 + phase) + 0.22 * cos(xFold * 8.6 - u_time * 2.8 + h * 2.4), 0.16, 1.28);
    float lowerEdge = smoothstep(0.0, 0.20, h);
    float brightArc = exp(-pow((h - 0.18) * 8.5, 2.0));
    float upperVeil = exp(-pow(max(0.0, h - 0.16) * 2.30, 1.45));
    float density = exp(-0.46 * xFold * xFold) * lowerEdge * (upperVeil * ray + brightArc * 0.52);
    float alpha = clamp(v_color.a * density * u_auroraMix, 0.0, 1.0);
    if (alpha < 0.004) discard;
    vec3 col = v_color.rgb;
    if (u_renderMode == 0) {
      vec3 emerald = vec3(0.00, 1.00, 0.64), cyan = vec3(0.04, 0.86, 1.00);
      vec3 violet = vec3(0.56, 0.18, 1.00), magenta = vec3(1.00, 0.18, 0.60);
      float sh = 0.5 + 0.5 * sin(u_time * 1.35 + phase + xFold);
      col = mix(mix(emerald, cyan, sh * 0.42 + (1.0 - param) * 0.42), mix(violet, magenta, param * 0.62 + sh * 0.28), smoothstep(0.32, 0.86, h));
      col += v_color.rgb * brightArc * param * 0.52;
    } else if (u_renderMode == 2) {
      col = mix(v_color.rgb, (v_color.r > v_color.g) ? vec3(0.75, 0.12, 1.00) : vec3(0.02, 0.96, 0.94), smoothstep(0.28, 0.85, h) * 0.70);
    } else {
      col = v_color.rgb * (0.82 + 0.35 * ray);
    }
    fragColor = vec4(col * alpha, alpha);
    return;
  }
  if (r2 > 9.0) discard;
  float g = exp(-0.5 * r2);
  float hot = exp(-2.4 * r2) * (0.65 + 0.35 * sin(u_time * 2.4 + phase * 3.1));
  float selRing = (hi > 0.5) ? (1.0 - smoothstep(0.0, fw * 2.0, abs(r - 2.15))) * 1.15 : 0.0;
  float alpha = clamp(v_color.a * g, 0.0, 1.15);
  if (alpha < 0.004 && selRing < 0.01) discard;
  if (u_renderMode == 0) {
    vec3 core = v_color.rgb * alpha * 0.92 + mix(v_color.rgb, vec3(1.0, 0.98, 0.92), 0.48) * hot * v_color.a * 0.56 + vec3(0.25, 0.96, 1.0) * selRing * 1.4;
    fragColor = vec4(core, clamp(alpha, 0.0, 1.0));
  } else {
    vec3 rgb = mix(v_color.rgb, vec3(0.95, 0.98, 1.0), selRing);
    float a = clamp(max(alpha, selRing), 0.0, 1.0);
    fragColor = vec4(rgb * a, a);
  }
}`;

const BLUR_FS = `#version 300 es
precision highp float; in vec2 v_uv;
uniform sampler2D u_tex; uniform vec2 u_dir; uniform float u_extract;
out vec4 fragColor;
vec3 s(vec2 uv) {
  vec3 c = texture(u_tex, clamp(uv, vec2(0.001), vec2(0.999))).rgb;
  return (u_extract > 0.5) ? c * smoothstep(0.22, 0.85, dot(c, vec3(0.2126, 0.7152, 0.0722))) : c;
}
void main() {
  float w[5] = float[](0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);
  vec3 sum = s(v_uv) * w[0];
  for (int i = 1; i < 5; i++) { vec2 o = u_dir * (float(i) * 1.65); sum += (s(v_uv + o) + s(v_uv - o)) * w[i]; }
  fragColor = vec4(sum, 1.0);
}`;

const COMP_FS = `#version 300 es
precision highp float; in vec2 v_uv;
uniform sampler2D u_scene; uniform sampler2D u_bloom; uniform float u_bloomStrength;
out vec4 fragColor;
vec3 aces(vec3 x) { return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
void main() {
  vec3 sc = texture(u_scene, v_uv).rgb, bl = texture(u_bloom, v_uv).rgb;
  vec3 scSat = sc / (1.0 + 0.32 * max(sc.r, max(sc.g, sc.b)));
  vec3 blSat = bl / (1.0 + 0.36 * max(bl.r, max(bl.g, bl.b)));
  vec2 d = v_uv - 0.5;
  vec3 ldr = pow(aces((scSat + blSat * u_bloomStrength) * 1.24 * (1.0 - dot(d, d) * 0.40)), vec3(0.95));
  fragColor = vec4(ldr, 1.0);
}`;

function mkProg(gl, vs, fs) {
  const c = (t, s) => {
    const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
    return sh;
  };
  const p = gl.createProgram();
  gl.attachShader(p, c(gl.VERTEX_SHADER, vs));
  gl.attachShader(p, c(gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  return p;
}

const ZENITH_STARS = (() => {
  const arr = []; let seed = 133742;
  const rand = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
  for (let i = 0; i < 240; i++) {
    const r = Math.sqrt(rand()) * 0.92, th = rand() * Math.PI * 2;
    arr.push({ x: Math.cos(th) * r, y: Math.sin(th) * r, mag: 0.2 + Math.pow(rand(), 0.42) * 6.6, tint: rand() });
  }
  return arr;
})();

export class ObservatoryVectorApp {
  constructor(vuxGl, shell) {
    this.vuxGl = vuxGl;
    this.gl = vuxGl.gl;
    this.shell = shell;
    this.data = window.VECTORUX_OBSERVATORY_DATA || null;
    this.ready = false;

    const g = this.gl;
    this.hasHalfFloatFbo = !!(g.getExtension('EXT_color_buffer_float') || g.getExtension('EXT_color_buffer_half_float'));
    this.backdropProg = mkProg(g, FULLSCREEN_VS, BACKDROP_FS);
    this.lineProg = mkProg(g, LINE_VS, LINE_FS);
    this.ribbonProg = mkProg(g, RIBBON_VS, RIBBON_FS);
    this.splatProg = mkProg(g, OBS_SPLAT_VS, OBS_SPLAT_FS);
    this.blurProg = mkProg(g, FULLSCREEN_VS, BLUR_FS);
    this.compProg = mkProg(g, FULLSCREEN_VS, COMP_FS);

    this.sceneFbo = null; this.bloomA = null; this.bloomB = null;
    this.fsVao = g.createVertexArray();

    this.quadVao = g.createVertexArray();
    g.bindVertexArray(this.quadVao);
    const qb = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, qb);
    g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), g.STATIC_DRAW);
    g.enableVertexAttribArray(0); g.vertexAttribPointer(0, 2, g.FLOAT, false, 0, 0);
    this.MAX_INST = 8192; this.INST_FLOATS = 14;
    this.instData = new Float32Array(this.MAX_INST * this.INST_FLOATS);
    this.instBuf = g.createBuffer(); g.bindBuffer(g.ARRAY_BUFFER, this.instBuf);
    g.bufferData(g.ARRAY_BUFFER, this.instData.byteLength, g.DYNAMIC_DRAW);
    const st = this.INST_FLOATS * 4;
    g.enableVertexAttribArray(1); g.vertexAttribPointer(1, 2, g.FLOAT, false, st, 0);  g.vertexAttribDivisor(1, 1);
    g.enableVertexAttribArray(2); g.vertexAttribPointer(2, 4, g.FLOAT, false, st, 8);  g.vertexAttribDivisor(2, 1);
    g.enableVertexAttribArray(3); g.vertexAttribPointer(3, 4, g.FLOAT, false, st, 24); g.vertexAttribDivisor(3, 1);
    g.enableVertexAttribArray(4); g.vertexAttribPointer(4, 4, g.FLOAT, false, st, 40); g.vertexAttribDivisor(4, 1);
    g.bindVertexArray(null);

    this.lineVao = g.createVertexArray(); this.lineBuf = g.createBuffer();
    g.bindVertexArray(this.lineVao); g.bindBuffer(g.ARRAY_BUFFER, this.lineBuf);
    g.enableVertexAttribArray(0); g.vertexAttribPointer(0, 3, g.FLOAT, false, 28, 0);
    g.enableVertexAttribArray(1); g.vertexAttribPointer(1, 4, g.FLOAT, false, 28, 12);
    g.bindVertexArray(null);

    this.ribbonVao = g.createVertexArray(); this.ribbonBuf = g.createBuffer();
    g.bindVertexArray(this.ribbonVao); g.bindBuffer(g.ARRAY_BUFFER, this.ribbonBuf);
    g.enableVertexAttribArray(0); g.vertexAttribPointer(0, 3, g.FLOAT, false, 68, 0);
    g.enableVertexAttribArray(1); g.vertexAttribPointer(1, 3, g.FLOAT, false, 68, 12);
    g.enableVertexAttribArray(2); g.vertexAttribPointer(2, 3, g.FLOAT, false, 68, 24);
    g.enableVertexAttribArray(3); g.vertexAttribPointer(3, 4, g.FLOAT, false, 68, 36);
    g.enableVertexAttribArray(4); g.vertexAttribPointer(4, 4, g.FLOAT, false, 68, 52);
    g.bindVertexArray(null);

    this.state = {
      year: '2025',
      spaceTarget: 0,
      spaceWeights: [1, 0, 0],
      mode: 0,
      layers: { light: true, seismic: true, oval: true, beacons: true },
      cloudFilter: 'all',
      slicePct: 0,
      plumeGain: 1.20,
      auroraOn: true, auroraMix: 1.0, animTime: 0.0,
      autoOrbit: true, playingYears: false, playTimer: 0,
      yaw: 1.52, pitch: 0.50, dist: 2.55,
      targetYaw: 1.52, targetPitch: 0.50, targetDist: 2.55,
      selected: { kind: 'light', idx: 0 },
      hovered: null,
      dragging: false, pointerMoved: false, lastX: 0, lastY: 0,
      pickTargets: [],
      inspectorOpenMobile: false,
      fpsSmoothed: 60, lastTime: performance.now(),
    };
    this.sortEntries = [];
    this.yearClusters = {};
    this.yearRibbons = {};
    this.quakes = [];
    this.beacons = [];
    this.ovationCells = [];
    this.ovationLookup = new Map();

    if (this.data) this._decodeData();
  }

  _decodeData() {
    const PD = this.data;
    this.ovationCells = (PD.ovation?.cells || []).map(([lat, lon, prob]) => {
      const b = llBasis(lat, lon);
      const k = `${Math.round(lat / 2) * 2},${Math.round(lon / 4) * 4}`;
      this.ovationLookup.set(k, Math.max(this.ovationLookup.get(k) || 0, prob));
      return { lat, lon, prob, pGlobe: llToSphere(lat, lon, 1.078), normal: b.normal, east: b.east, north: b.north, pSlab: [(lon / 180) * 1.92, 0.56, -(lat / 90) * 0.96] };
    });
    const qOv = (lat, lon) => {
      let best = 0; const bl = Math.round(lat / 2) * 2, bo = Math.round(lon / 4) * 4;
      for (let dl = -2; dl <= 2; dl += 2) for (let dlo = -4; dlo <= 4; dlo += 4) best = Math.max(best, this.ovationLookup.get(`${bl + dl},${bo + dlo}`) || 0);
      return best;
    };
    const decYear = (yk) => (PD.years?.[yk] || []).map((r, i) => {
      const lat = r[0] / 100, lon = r[1] / 100, elev = r[2], sqm = r[3] / 100, std = r[4] / 100, lm = r[5] / 100, cloud = r[6] / 100;
      const n = r[7], sqmN = r[8], smaj = r[9] / 100, smin = r[10] / 100, ang = r[11] / 100;
      const stx = r[12] / 100, sty = r[13] / 100, stz = r[14] / 100;
      const d1525 = r[15] === 9999 ? null : r[15] / 100;
      const country = PD.countries[r[16]] || 'International', loc = PD.locs[r[17]] || '';
      const art = sqmToArtRatio(sqm), bortle = sqmToBortle(sqm), stars = sqmToStars(sqm);
      const normContam = Math.max(0, Math.min(1, Math.log10(1 + art) / 2.45));
      const b = llBasis(lat, lon), rBase = 1.003 + 0.012 * normContam;
      return {
        kind: 'light', id: i, lat, lon, elev, sqm, std, lm, cloud, n, sqmN, smaj, smin, ang, d1525, country, loc, art, bortle, stars, normContam,
        ovationProb: qOv(lat, lon),
        pGlobe: [b.normal[0] * rBase, b.normal[1] * rBase, b.normal[2] * rBase],
        normal: b.normal, east: b.east, north: b.north,
        pSlab: [(lon / 180) * 1.92, -0.04 + 0.10 * normContam, -(lat / 90) * 0.96],
        pStiefel: [stx * 0.38, sty * 0.38, stz * 0.38],
      };
    });
    const buildRib = (clusters) => {
      const top = clusters.slice(0, Math.min(220, clusters.length)).filter((c) => c.n >= 2 || c.normContam > 0.35);
      const used = new Uint8Array(top.length), ribbons = [];
      for (let i = 0; i < top.length; i++) {
        if (used[i]) continue;
        const chain = [top[i]]; used[i] = 1;
        for (let step = 0; step < 9; step++) {
          const last = chain[chain.length - 1];
          let bestJ = -1, bestD = 7.5;
          for (let j = 0; j < top.length; j++) {
            if (used[j]) continue;
            const dlat = top[j].lat - last.lat, dlon = (top[j].lon - last.lon) * Math.max(0.25, Math.cos((last.lat * Math.PI) / 180));
            const dist = Math.hypot(dlat, dlon);
            if (dist > 0.4 && dist < bestD) { bestD = dist; bestJ = j; }
          }
          if (bestJ < 0) break;
          used[bestJ] = 1; chain.push(top[bestJ]);
        }
        if (chain.length >= 2) ribbons.push(chain);
      }
      return ribbons;
    };
    for (const yr of ['2015', '2020', '2024', '2025']) {
      this.yearClusters[yr] = decYear(yr);
      this.yearRibbons[yr] = buildRib(this.yearClusters[yr]);
    }
    this.quakes = (PD.quakes || []).map((q, i) => {
      const lat = q[0] / 100, lon = q[1] / 100, depth = q[2], mag = q[3] / 10, ts = q[4], place = q[5];
      const b = llBasis(lat, lon), depthNorm = Math.min(1, depth / 650), rHypo = 0.994 - 0.28 * depthNorm;
      const magNorm = Math.max(0, Math.min(1, (mag - 4.4) / 3.2));
      return {
        kind: 'quake', id: i, lat, lon, depth, mag, ts, place, depthNorm, magNorm,
        regime: depth < 60 ? 'Shallow Crustal' : depth < 220 ? 'Intermediate Slab' : 'Deep Wadati-Benioff',
        pSurfGlobe: llToSphere(lat, lon, 0.999), pHypoGlobe: llToSphere(lat, lon, rHypo),
        normal: b.normal, east: b.east, north: b.north,
        pSurfSlab: [(lon / 180) * 1.92, -0.055, -(lat / 90) * 0.96],
        pHypoSlab: [(lon / 180) * 1.92, -0.08 - 0.72 * depthNorm, -(lat / 90) * 0.96],
        pStiefel: [(mag - 5.2) * 0.42, (lon / 180) * 0.75, (0.5 - depthNorm) * 1.25],
      };
    });
    this.beacons = (PD.observatories || []).map((o, i) => {
      const [name, region, lat, lon, elev, sqm, facility] = o;
      const b = llBasis(lat, lon);
      return {
        kind: 'beacon', id: i, name, region, lat, lon, elev, sqm, facility,
        bortle: sqmToBortle(sqm), stars: sqmToStars(sqm), ovationProb: qOv(lat, lon),
        pSurfGlobe: llToSphere(lat, lon, 1.003), pTipGlobe: llToSphere(lat, lon, 1.28),
        normal: b.normal, east: b.east, north: b.north,
        pSurfSlab: [(lon / 180) * 1.92, -0.05, -(lat / 90) * 0.96],
        pTipSlab: [(lon / 180) * 1.92, 0.66, -(lat / 90) * 0.96],
        pStiefel: [0.95, (lon / 180) * 0.65, Math.log10(Math.max(50, elev)) * 0.35 - 0.8],
      };
    });
    this.ready = true;
  }

  _makeFbo(w, h) {
    const g = this.gl;
    const tex = g.createTexture(); g.bindTexture(g.TEXTURE_2D, tex);
    g.texImage2D(g.TEXTURE_2D, 0, this.hasHalfFloatFbo ? g.RGBA16F : g.RGBA8, w, h, 0, g.RGBA, this.hasHalfFloatFbo ? g.HALF_FLOAT : g.UNSIGNED_BYTE, null);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR);
    g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE);
    const fbo = g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, fbo);
    g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, tex, 0);
    g.bindFramebuffer(g.FRAMEBUFFER, null);
    return { fbo, tex, w, h };
  }

  _ensureFbos(w, h) {
    if (this.sceneFbo && this.sceneFbo.w === w && this.sceneFbo.h === h) return;
    const g = this.gl;
    for (const f of [this.sceneFbo, this.bloomA, this.bloomB]) if (f) { g.deleteFramebuffer(f.fbo); g.deleteTexture(f.tex); }
    this.sceneFbo = this._makeFbo(w, h);
    this.bloomA = this._makeFbo(Math.max(2, w >> 1), Math.max(2, h >> 1));
    this.bloomB = this._makeFbo(Math.max(2, w >> 1), Math.max(2, h >> 1));
  }

  _computeCam(w, h) {
    const s = this.state;
    const fovY = (44 * Math.PI) / 180, aspect = w / Math.max(1, h), f = 1 / Math.tan(fovY * 0.5);
    const pScale = aspect < 0.88 ? Math.min(1.78, 0.88 / Math.max(0.42, aspect)) : 1.0;
    const effDist = s.dist * pScale;
    const cp = Math.cos(s.pitch), sp = Math.sin(s.pitch), cy = Math.cos(s.yaw), sy = Math.sin(s.yaw);
    const eye = [effDist * cp * cy, effDist * sp, effDist * cp * sy];
    const fwd = normalize3([-eye[0], -eye[1], -eye[2]]);
    const right = normalize3(cross3(fwd, [0, 1, 0]));
    const up = cross3(right, fwd);
    const zNear = 0.08, zFar = 30.0;
    const view = new Float32Array([
      right[0], up[0], -fwd[0], 0, right[1], up[1], -fwd[1], 0, right[2], up[2], -fwd[2], 0,
      -dot3(right, eye), -dot3(up, eye), dot3(fwd, eye), 1,
    ]);
    const proj = new Float32Array([
      f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (zFar + zNear) / (zNear - zFar), -1, 0, 0, (2 * zFar * zNear) / (zNear - zFar), 0,
    ]);
    return { eye, fwd, right, up, mvp: mat4Mul(proj, view), focalX: (w * 0.5 * f) / aspect, focalY: h * 0.5 * f, tanHalfX: Math.tan(fovY * 0.5) * aspect, tanHalfY: Math.tan(fovY * 0.5) };
  }

  applyPreset(name) {
    const s = this.state;
    s.autoOrbit = false;
    const clusters = this.yearClusters[s.year] || [];
    if (name === 'global') {
      s.spaceTarget = 0; s.targetYaw = 1.52; s.targetPitch = 0.50; s.targetDist = 2.55; s.autoOrbit = true;
    } else if (name === 'ring_of_fire') {
      s.spaceTarget = 0; s.targetYaw = -2.72; s.targetPitch = 0.46; s.targetDist = 2.40;
      if (this.quakes.length > 0) s.selected = { kind: 'quake', idx: 0 };
    } else if (name === 'subduction_slab') {
      s.spaceTarget = 1; s.mode = 0; s.targetYaw = Math.PI * 0.5; s.targetPitch = 0.24; s.targetDist = 2.95;
      if (this.quakes.length > 0) s.selected = { kind: 'quake', idx: 0 };
    } else if (name === 'polar_oval') {
      s.spaceTarget = 0; s.targetYaw = -0.35; s.targetPitch = 1.18; s.targetDist = 2.35;
      const ti = this.beacons.findIndex((b) => b.name.includes('Tromso'));
      if (ti >= 0) s.selected = { kind: 'beacon', idx: ti };
    } else if (name === 'sanctuary') {
      let best = 0; for (let i = 0; i < clusters.length; i++) if (clusters[i].n >= 5 && clusters[i].sqm > clusters[best].sqm) best = i;
      const sc = clusters[best];
      if (sc) { s.spaceTarget = 0; s.targetYaw = (-sc.lon * Math.PI) / 180; s.targetPitch = (sc.lat * Math.PI) / 180; s.targetDist = 1.90; s.selected = { kind: 'light', idx: best }; }
    } else if (name === 'atacama') {
      const pi = this.beacons.findIndex((b) => b.name.includes('Paranal'));
      if (pi >= 0) { const b = this.beacons[pi]; s.spaceTarget = 0; s.targetYaw = (-b.lon * Math.PI) / 180; s.targetPitch = (b.lat * Math.PI) / 180; s.targetDist = 1.95; s.selected = { kind: 'beacon', idx: pi }; }
    } else if (name === 'stiefel') {
      s.spaceTarget = 2; s.targetYaw = 0.78; s.targetPitch = 0.42; s.targetDist = 3.35;
    }
  }

  onStagePointerDown(x, y) {
    this.state.dragging = true;
    this.state.pointerMoved = false;
    this.state.lastX = x; this.state.lastY = y;
  }

  onStagePointerMove(x, y) {
    const s = this.state;
    if (s.dragging) {
      const dx = x - s.lastX, dy = y - s.lastY;
      if (Math.hypot(dx, dy) > 3) s.pointerMoved = true;
      s.lastX = x; s.lastY = y;
      s.targetYaw += dx * 0.0065;
      s.targetPitch = Math.max(-1.38, Math.min(1.38, s.targetPitch + dy * 0.0065));
      if (s.autoOrbit && s.pointerMoved) s.autoOrbit = false;
    } else {
      let best = null, bestScore = 1e9;
      for (let i = 0; i < s.pickTargets.length; i++) {
        const t = s.pickTargets[i], d = Math.hypot(t.sx - x, t.sy - y);
        if (d < Math.min(26, t.rPx + 6)) {
          const sc = d - t.prio * 3.5;
          if (sc < bestScore) { bestScore = sc; best = t; }
        }
      }
      s.hovered = best;
    }
  }

  onStagePointerUp() {
    const s = this.state;
    s.dragging = false;
    if (!s.pointerMoved && s.hovered) s.selected = { kind: s.hovered.kind, idx: s.hovered.idx };
  }

  onWheel(deltaY) {
    this.state.targetDist = Math.max(1.42, Math.min(5.8, this.state.targetDist * (1 + Math.sign(deltaY) * 0.09)));
  }

  _buildVectors(cam) {
    const [wG, wS, wP] = this.state.spaceWeights;
    const verts = [];
    const pushSeg = (ax, ay, az, bx, by, bz, r, g, b, a) => verts.push(ax, ay, az, r, g, b, a, bx, by, bz, r, g, b, a);
    const geoW = wG + wS;
    if (geoW > 0.01 && this.data) {
      const projPt = (lon, lat, radLift = 1.0015, slabY = -0.05) => {
        const pG = llToSphere(lat, lon, radLift), inv = 1 / geoW;
        return [(pG[0] * wG + (lon / 180) * 1.92 * wS) * inv, (pG[1] * wG + slabY * wS) * inv, (pG[2] * wG + -(lat / 90) * 0.96 * wS) * inv];
      };
      const coastA = 0.54 * geoW;
      for (const pl of this.data.coast || []) {
        for (let i = 0; i < pl.length - 2; i += 2) {
          const lon0 = pl[i] / 10, lat0 = pl[i + 1] / 10, lon1 = pl[i + 2] / 10, lat1 = pl[i + 3] / 10;
          if (Math.abs(lon1 - lon0) > 150) continue;
          const p0 = projPt(lon0, lat0), p1 = projPt(lon1, lat1);
          pushSeg(p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], 0.28, 0.70, 1.00, coastA);
        }
      }
      const gratA = 0.12 * geoW;
      for (let lat = -60; lat <= 60; lat += 30) for (let lon = -180; lon < 180; lon += 12) {
        const p0 = projPt(lon, lat), p1 = projPt(lon + 12, lat);
        pushSeg(p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], 0.18, 0.46, 0.80, lat === 0 ? gratA * 1.9 : gratA);
      }
      for (let lon = -180; lon < 180; lon += 30) for (let lat = -78; lat < 78; lat += 12) {
        const p0 = projPt(lon, lat), p1 = projPt(lon, lat + 12);
        pushSeg(p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], 0.18, 0.46, 0.80, gratA);
      }
      if (this.state.layers.oval) {
        const drawR = (ridge) => {
          for (let i = 0; i < ridge.length; i++) {
            const a = ridge[i], b = ridge[(i + 1) % ridge.length];
            if (Math.abs(b[0] - a[0]) > 120) continue;
            const p0 = projPt(a[0], a[1], 1.088, 0.56), p1 = projPt(b[0], b[1], 1.088, 0.56);
            const pulse = 0.52 + 0.48 * Math.sin(i * 0.55 - this.state.animTime * 2.2);
            pushSeg(p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], 0.72, 0.42, 1.00, (0.58 + 0.36 * pulse) * geoW);
          }
        };
        drawR(this.data.ovation?.ridge_n || []);
        drawR(this.data.ovation?.ridge_s || []);
      }
    }
    if (this.state.layers.seismic && wP < 0.75) {
      const visW = 1 - wP;
      for (const q of this.quakes) {
        if (q.depth < 18 && q.mag < 5.0) continue;
        const sPos = [q.pSurfGlobe[0] * wG + q.pSurfSlab[0] * wS, q.pSurfGlobe[1] * wG + q.pSurfSlab[1] * wS, q.pSurfGlobe[2] * wG + q.pSurfSlab[2] * wS];
        const hPos = [q.pHypoGlobe[0] * wG + q.pHypoSlab[0] * wS, q.pHypoGlobe[1] * wG + q.pHypoSlab[1] * wS, q.pHypoGlobe[2] * wG + q.pHypoSlab[2] * wS];
        let fv = 1.0;
        if (wG > 0.15) fv = Math.max(0.18, Math.min(1.0, (dot3(q.normal, [cam.eye[0] - sPos[0], cam.eye[1] - sPos[1], cam.eye[2] - sPos[2]]) + 0.35) / 0.70)) * wG + (1 - wG);
        const col = seismicDepthColor(q.depth);
        pushSeg(sPos[0], sPos[1], sPos[2], hPos[0], hPos[1], hPos[2], col[0], col[1], col[2], (0.34 + 0.56 * q.magNorm) * fv * visW);
      }
    }
    if (this.state.layers.beacons && wP < 0.75) {
      const visW = 1 - wP;
      for (const b of this.beacons) {
        const p0 = [b.pSurfGlobe[0] * wG + b.pSurfSlab[0] * wS, b.pSurfGlobe[1] * wG + b.pSurfSlab[1] * wS, b.pSurfGlobe[2] * wG + b.pSurfSlab[2] * wS];
        const p1 = [b.pTipGlobe[0] * wG + b.pTipSlab[0] * wS, b.pTipGlobe[1] * wG + b.pTipSlab[1] * wS, b.pTipGlobe[2] * wG + b.pTipSlab[2] * wS];
        let fv = 1.0;
        if (wG > 0.15) {
          const nd = dot3(b.normal, [cam.eye[0] - p0[0], cam.eye[1] - p0[1], cam.eye[2] - p0[2]]);
          if (nd < -0.15 && wG > 0.85) continue;
          fv = Math.max(0, Math.min(1, (nd + 0.20) / 0.50)) * wG + (1 - wG);
        }
        pushSeg(p0[0], p0[1], p0[2], p1[0], p1[1], p1[2], 1.0, 0.90, 0.34, 0.72 * fv * visW);
      }
    }
    if (wP > 0.01) {
      const a = 0.82 * wP, L = 1.38;
      pushSeg(-L, 0, 0, L, 0, 0, 1.0, 0.76, 0.18, a);
      pushSeg(0, -L, 0, 0, L, 0, 0.16, 0.82, 1.0, a);
      pushSeg(0, 0, -L, 0, 0, L, 0.04, 0.98, 0.68, a);
    }
    return new Float32Array(verts);
  }

  _buildRibbons(cam) {
    const s = this.state;
    if (!s.layers.light || s.mode === 3 || s.auroraMix < 0.02 || s.spaceWeights[2] > 0.65) return new Float32Array(0);
    const [wG, wS, wP] = s.spaceWeights, ribbons = this.yearRibbons[s.year] || [], verts = [], gain = s.plumeGain;
    const pushV = (bp, up, sw, u, h, ph, contam, rgb, a) => verts.push(bp[0], bp[1], bp[2], up[0], up[1], up[2], sw[0], sw[1], sw[2], u, h, ph, contam, rgb[0], rgb[1], rgb[2], a);
    const evalNode = (c) => {
      const bp = [c.pGlobe[0] * wG + c.pSlab[0] * wS + c.pStiefel[0] * wP, c.pGlobe[1] * wG + c.pSlab[1] * wS + c.pStiefel[1] * wP, c.pGlobe[2] * wG + c.pSlab[2] * wS + c.pStiefel[2] * wP];
      const upDir = normalize3([c.normal[0] * wG, c.normal[1] * wG + wS + 0.8 * wP, c.normal[2] * wG + 0.6 * wP]);
      const hSc = (0.14 * wG + 0.50 * wS) * (0.45 + 0.95 * c.normContam) * (0.65 + 0.35 * gain);
      const rgb = s.mode === 1 ? oklchDataCylinderColor(c.normContam) : s.mode === 2 ? deltaColor(c.d1525) : jewelCityColor(c.sqm);
      let fv = 1.0;
      if (wG > 0.1) fv = Math.max(0, Math.min(1, (dot3(c.normal, [cam.eye[0] - bp[0], cam.eye[1] - bp[1], cam.eye[2] - bp[2]]) + 0.25) / 0.55)) * wG + (1 - wG);
      return { bp, up: [upDir[0] * hSc, upDir[1] * hSc, upDir[2] * hSc], sw: [c.north[0] * wG, c.north[1] * wG, c.north[2] * wG + wS], ph: c.lon * 0.09 + c.lat * 0.07, contam: c.normContam, rgb, alpha: (0.16 + 0.28 * c.normContam) * fv * Math.min(1.3, gain) * (1 - wP) };
    };
    for (const chain of ribbons) {
      const samples = [];
      for (let k = 0; k < chain.length - 1; k++) {
        const A = evalNode(chain[k]), B = evalNode(chain[k + 1]);
        if (A.alpha < 0.02 && B.alpha < 0.02) continue;
        for (let st = 0; st < 5; st++) {
          const t = st / 5, u = k + t, ef = Math.min(1, u * 1.4, (chain.length - 1 - u) * 1.4);
          let bp = [A.bp[0] + (B.bp[0] - A.bp[0]) * t, A.bp[1] + (B.bp[1] - A.bp[1]) * t, A.bp[2] + (B.bp[2] - A.bp[2]) * t];
          if (wG > 0.5) { const l = Math.hypot(bp[0], bp[1], bp[2]) || 1; const rr = 1.004 * wG + l * (1 - wG); bp = [bp[0] / l * rr, bp[1] / l * rr, bp[2] / l * rr]; }
          samples.push({ bp, up: [A.up[0] + (B.up[0] - A.up[0]) * t, A.up[1] + (B.up[1] - A.up[1]) * t, A.up[2] + (B.up[2] - A.up[2]) * t], sw: [A.sw[0] + (B.sw[0] - A.sw[0]) * t, A.sw[1] + (B.sw[1] - A.sw[1]) * t, A.sw[2] + (B.sw[2] - A.sw[2]) * t], u, ph: A.ph + (B.ph - A.ph) * t, contam: A.contam + (B.contam - A.contam) * t, rgb: [A.rgb[0] + (B.rgb[0] - A.rgb[0]) * t, A.rgb[1] + (B.rgb[1] - A.rgb[1]) * t, A.rgb[2] + (B.rgb[2] - A.rgb[2]) * t], alpha: (A.alpha + (B.alpha - A.alpha) * t) * Math.max(0, ef) });
        }
      }
      for (let i = 0; i < samples.length - 1; i++) {
        const P = samples[i], Q = samples[i + 1], hs = [0.0, 0.45, 1.0];
        for (let b = 0; b < 2; b++) {
          pushV(P.bp, P.up, P.sw, P.u, hs[b], P.ph, P.contam, P.rgb, P.alpha);
          pushV(Q.bp, Q.up, Q.sw, Q.u, hs[b], Q.ph, Q.contam, Q.rgb, Q.alpha);
          pushV(Q.bp, Q.up, Q.sw, Q.u, hs[b + 1], Q.ph, Q.contam, Q.rgb, Q.alpha);
          pushV(P.bp, P.up, P.sw, P.u, hs[b], P.ph, P.contam, P.rgb, P.alpha);
          pushV(Q.bp, Q.up, Q.sw, Q.u, hs[b + 1], Q.ph, Q.contam, Q.rgb, Q.alpha);
          pushV(P.bp, P.up, P.sw, P.u, hs[b + 1], P.ph, P.contam, P.rgb, P.alpha);
        }
      }
    }
    return new Float32Array(verts);
  }

  _buildSplats(cam, w, h) {
    const s = this.state;
    const [wG, wS, wP] = s.spaceWeights;
    const sliceActive = s.slicePct !== 0;
    const sliceWorldY = wP > 0.5 ? (s.slicePct / 100) * 1.15 : (-0.05 + (s.slicePct / 100) * 0.72);
    const gain = s.plumeGain;
    this.sortEntries.length = 0;
    s.pickTargets.length = 0;

    const proj = (p) => {
      const rx = p[0] - cam.eye[0], ry = p[1] - cam.eye[1], rz = p[2] - cam.eye[2];
      const vx = dot3([rx, ry, rz], cam.right), vy = dot3([rx, ry, rz], cam.up), vz = dot3([rx, ry, rz], cam.fwd);
      if (vz <= 0.12) return null;
      const invZ = 1 / vz, cx = (vx * invZ) / cam.tanHalfX, cy = (vy * invZ) / cam.tanHalfY;
      if (Math.abs(cx) > 1.38 || Math.abs(cy) > 1.38) return null;
      return { vx, vy, vz, invZ, cx, cy, sx: (cx * 0.5 + 0.5) * w, sy: (0.5 - cy * 0.5) * h };
    };

    if (s.layers.light) {
      const clusters = this.yearClusters[s.year] || [];
      for (let i = 0; i < clusters.length; i++) {
        const c = clusters[i];
        if (s.cloudFilter === 'clear' && c.cloud > 0.20) continue;
        if (s.cloudFilter === 'cloudy' && c.cloud < 0.40) continue;
        const unmatched = s.mode === 2 && c.d1525 === null;
        const p = [c.pGlobe[0] * wG + c.pSlab[0] * wS + c.pStiefel[0] * wP, c.pGlobe[1] * wG + c.pSlab[1] * wS + c.pStiefel[1] * wP, c.pGlobe[2] * wG + c.pSlab[2] * wS + c.pStiefel[2] * wP];
        let fv = 1.0;
        if (wG > 0.05) {
          const nd = dot3(c.normal, [cam.eye[0] - p[0], cam.eye[1] - p[1], cam.eye[2] - p[2]]);
          if (nd < -0.15 && wG > 0.85) continue;
          fv = Math.max(0, Math.min(1, (nd + 0.20) / 0.50)) * wG + (1 - wG);
        }
        const pr = proj(p); if (!pr) continue;
        let dimSlice = 1.0;
        if (sliceActive && wG < 0.6 && p[1] + 0.42 * c.normContam * wS < sliceWorldY) dimSlice = 0.22;
        const rgb = s.mode === 1 ? oklchDataCylinderColor(c.normContam) : s.mode === 2 ? deltaColor(c.d1525) : jewelCityColor(c.sqm);
        const ca = Math.cos(c.ang), sa = Math.sin(c.ang);
        const t1G = [c.east[0] * ca + c.north[0] * sa, c.east[1] * ca + c.north[1] * sa, c.east[2] * ca + c.north[2] * sa];
        const t2G = [-c.east[0] * sa + c.north[0] * ca, -c.east[1] * sa + c.north[1] * ca, -c.east[2] * sa + c.north[2] * ca];
        const t1 = [t1G[0] * wG + ca * wS + wP, t1G[1] * wG, t1G[2] * wG - sa * wS];
        const t2 = [t2G[0] * wG - sa * wS, t2G[1] * wG + wP, t2G[2] * wG - ca * wS];
        const t3 = [c.normal[0] * wG, c.normal[1] * wG + wS, c.normal[2] * wG + wP];
        const scF = 0.65 + 0.35 * gain, coreUnit = (s.mode === 3 ? 0.013 : 0.0062) * (wG + wS * 1.02);
        const nB = 0.72 + 0.20 * Math.min(2.2, Math.log10(1 + c.n));
        const s1 = (Math.max(0.004, c.smaj * coreUnit) * nB + (0.0065 + 0.0055 * Math.min(1.5, c.std)) * wP) * scF;
        const s2 = (Math.max(0.0036, c.smin * coreUnit) * nB + (0.0055 + 0.0045 * Math.min(1.5, c.std)) * wP) * scF;
        const s3 = (0.0042 * (wG + wS) + 0.006 * wP) * scF;
        const j00 = cam.focalX * pr.invZ, j02 = -cam.focalX * pr.vx * pr.invZ * pr.invZ;
        const j11 = cam.focalY * pr.invZ, j12 = -cam.focalY * pr.vy * pr.invZ * pr.invZ;
        const pv = (t, sc) => { const tx = dot3(t, cam.right) * sc, ty = dot3(t, cam.up) * sc, tz = dot3(t, cam.fwd) * sc; return [j00 * tx + j02 * tz, j11 * ty + j12 * tz]; };
        const p1 = pv(t1, s1), p2 = pv(t2, s2), p3 = pv(t3, s3);
        const cXX = p1[0] * p1[0] + p2[0] * p2[0] + p3[0] * p3[0] + 0.45;
        const cYY = p1[1] * p1[1] + p2[1] * p2[1] + p3[1] * p3[1] + 0.45;
        const cXY = p1[0] * p1[1] + p2[0] * p2[1] + p3[0] * p3[1];
        const tr = cXX + cYY, df = cXX - cYY, disc = Math.sqrt(Math.max(0, df * df + 4 * cXY * cXY));
        const r1 = Math.min(135, 3 * Math.sqrt(Math.max(0.8, 0.5 * (tr + disc))));
        const r2 = Math.min(135, 3 * Math.sqrt(Math.max(0.8, 0.5 * (tr - disc))));
        const ea = 0.5 * Math.atan2(2 * cXY, df), eco = Math.cos(ea), eso = Math.sin(ea);
        const isSel = (s.selected.kind === 'light' && s.selected.idx === i) || (s.hovered && s.hovered.kind === 'light' && s.hovered.idx === i);
        const phase = c.lon * 0.095 + c.lat * 0.072;
        const baseA = (s.mode === 0 ? (0.24 + 0.48 * c.normContam + 0.12 * Math.min(1, Math.log10(1 + c.n) / 2.4)) : (0.30 + 0.44 * c.normContam)) * fv * dimSlice * (1 - 0.5 * wP) * (unmatched ? 0.14 : 1.0) * Math.min(1.3, gain);
        s.pickTargets.push({ kind: 'light', idx: i, sx: pr.sx, sy: pr.sy, rPx: Math.max(9, Math.min(26, r1 * 0.6)), prio: 1 });
        this.sortEntries.push({ depth: pr.vz, cx: pr.cx, cy: pr.cy, e1x: eco * r1, e1y: eso * r1, e2x: -eso * r2, e2y: eco * r2, r: rgb[0], g: rgb[1], b: rgb[2], a: Math.min(1.1, baseA), layer: 0, hi: isSel ? 1 : 0, phase, param: c.normContam });

        // Exact layer:1 rising vertical Aurora Curtain Plumes (restores full 3,000+ prims & HDR bloom parity!)
        if (s.mode !== 3 && !unmatched && dimSlice > 0.15 && s.auroraMix > 0.02) {
          const upDir = normalize3([c.normal[0] * wG, c.normal[1] * wG + wS + 0.78 * wP, c.normal[2] * wG + 0.62 * wP]);
          const cH = (0.048 + 0.14 * c.normContam) * (0.50 * wG + 1.05 * wS + 0.34 * wP) * (0.75 + 0.25 * Math.min(2, Math.log10(1 + c.n))) * scF;
          const sw = Math.sin(s.animTime * 1.2 + phase) * 0.010 * s.auroraMix;
          const ap = [p[0] + upDir[0] * cH * 0.45 + t1[0] * sw, p[1] + upDir[1] * cH * 0.45 + t1[1] * sw, p[2] + upDir[2] * cH * 0.45 + t1[2] * sw];
          const apr = proj(ap);
          if (apr) {
            const aj00 = cam.focalX * apr.invZ, aj02 = -cam.focalX * apr.vx * apr.invZ * apr.invZ;
            const aj11 = cam.focalY * apr.invZ, aj12 = -cam.focalY * apr.vy * apr.invZ * apr.invZ;
            const tx = dot3(upDir, cam.right) * cH * 0.56, ty = dot3(upDir, cam.up) * cH * 0.56, tz = dot3(upDir, cam.fwd) * cH * 0.56;
            let ux = aj00 * tx + aj02 * tz, uy = aj11 * ty + aj12 * tz, uLen = Math.hypot(ux, uy);
            if (uLen < 9) { ux = uLen > 0.4 ? ux * (9 / uLen) : 0; uy = uLen > 0.4 ? uy * (9 / uLen) : 11; uLen = Math.hypot(ux, uy); }
            const uCap = Math.min(52 * wG + 122 * wS + 38 * wP, uLen * (1.55 * wG + 2.1 * wS + 1.3 * wP));
            const uux = ux / uLen, uuy = uy / uLen;
            const ribM = Math.max(10, Math.min(86, r1 * (2.0 * wG + 1.8 * wS + 1.4 * wP)));
            this.sortEntries.push({
              depth: apr.vz - 0.001, cx: apr.cx, cy: apr.cy,
              e1x: -uuy * ribM, e1y: uux * ribM, e2x: uux * uCap, e2y: uuy * uCap,
              r: rgb[0], g: rgb[1], b: rgb[2],
              a: Math.min(0.48, baseA * (0.34 * wG + 0.50 * wS + 0.46 * wP)),
              layer: 1, hi: 0, phase, param: c.normContam,
            });
          }
        }
      }
    }
    if (s.layers.seismic) {
      for (let i = 0; i < this.quakes.length; i++) {
        const q = this.quakes[i];
        const pH = [q.pHypoGlobe[0] * wG + q.pHypoSlab[0] * wS + q.pStiefel[0] * wP, q.pHypoGlobe[1] * wG + q.pHypoSlab[1] * wS + q.pStiefel[1] * wP, q.pHypoGlobe[2] * wG + q.pHypoSlab[2] * wS + q.pStiefel[2] * wP];
        const pS = [q.pSurfGlobe[0] * wG + q.pSurfSlab[0] * wS + q.pStiefel[0] * wP, q.pSurfGlobe[1] * wG + q.pSurfSlab[1] * wS + q.pStiefel[1] * wP, q.pSurfGlobe[2] * wG + q.pSurfSlab[2] * wS + q.pStiefel[2] * wP];
        let fv = 1.0;
        if (wG > 0.1) fv = Math.max(0.24, Math.min(1.0, (dot3(q.normal, [cam.eye[0] - pS[0], cam.eye[1] - pS[1], cam.eye[2] - pS[2]]) + 0.40) / 0.72)) * wG + (1 - wG);
        const prH = proj(pH); if (!prH) continue;
        const col = seismicDepthColor(q.depth);
        const isSel = (s.selected.kind === 'quake' && s.selected.idx === i) || (s.hovered && s.hovered.kind === 'quake' && s.hovered.idx === i);
        const rad = (7.5 + 16.0 * q.magNorm) * (2.6 / Math.max(1.2, prH.vz));
        s.pickTargets.push({ kind: 'quake', idx: i, sx: prH.sx, sy: prH.sy, rPx: Math.max(10, rad * 0.7), prio: 2 });
        this.sortEntries.push({ depth: prH.vz, cx: prH.cx, cy: prH.cy, e1x: rad, e1y: 0, e2x: 0, e2y: rad, r: col[0], g: col[1], b: col[2], a: (0.52 + 0.44 * q.magNorm) * fv, layer: 2, hi: isSel ? 1 : 0, phase: i * 0.73, param: q.depthNorm });
        if (q.mag >= 5.2 && wP < 0.6) {
          const prS = proj(pS);
          if (prS && fv > 0.35) {
            const rw = (0.045 + 0.075 * q.magNorm) * (wG + wS * 1.15);
            const j00 = cam.focalX * prS.invZ, j02 = -cam.focalX * prS.vx * prS.invZ * prS.invZ;
            const j11 = cam.focalY * prS.invZ, j12 = -cam.focalY * prS.vy * prS.invZ * prS.invZ;
            const pv = (v, sc) => { const tx = dot3(v, cam.right) * sc, ty = dot3(v, cam.up) * sc, tz = dot3(v, cam.fwd) * sc; return [j00 * tx + j02 * tz, j11 * ty + j12 * tz]; };
            const pe = pv([q.east[0] * wG + wS, q.east[1] * wG, q.east[2] * wG], rw);
            const pn = pv([q.north[0] * wG, q.north[1] * wG, q.north[2] * wG - wS], rw);
            this.sortEntries.push({ depth: prS.vz - 0.002, cx: prS.cx, cy: prS.cy, e1x: pe[0] * 2.4, e1y: pe[1] * 2.4, e2x: pn[0] * 2.4, e2y: pn[1] * 2.4, r: col[0], g: col[1], b: col[2], a: (0.62 + 0.35 * q.magNorm) * fv * (1 - wP), layer: 3, hi: 0, phase: (i * 0.317) % 1, param: q.magNorm });
          }
        }
      }
    }
    if (s.layers.oval && wP < 0.65) {
      const ovalVis = 1 - wP, peak = Math.max(12, this.data?.ovation?.max_prob || 13);
      for (const ov of this.ovationCells) {
        const p = [ov.pGlobe[0] * wG + ov.pSlab[0] * wS, ov.pGlobe[1] * wG + ov.pSlab[1] * wS, ov.pGlobe[2] * wG + ov.pSlab[2] * wS];
        let fv = 1.0;
        if (wG > 0.1) {
          const nd = dot3(ov.normal, [cam.eye[0] - p[0], cam.eye[1] - p[1], cam.eye[2] - p[2]]);
          if (nd < -0.22 && wG > 0.85) continue;
          fv = Math.max(0, Math.min(1, (nd + 0.25) / 0.55)) * wG + (1 - wG);
        }
        const pr = proj(p); if (!pr) continue;
        const pN = Math.min(1, Math.pow(ov.prob / peak, 0.90)), sz = (14 + 18 * pN) * (2.5 / Math.max(1.2, pr.vz));
        this.sortEntries.push({ depth: pr.vz - 0.015, cx: pr.cx, cy: pr.cy, e1x: sz * 1.35, e1y: 0, e2x: 0, e2y: sz * 0.80, r: 0.54, g: 0.20, b: 1.0, a: (0.018 + 0.042 * pN) * fv * ovalVis, layer: 4, hi: 0, phase: ov.lon * 0.08 + ov.lat * 0.06, param: pN });
      }
    }
    if (s.layers.beacons) {
      for (let i = 0; i < this.beacons.length; i++) {
        const b = this.beacons[i];
        const p = [b.pTipGlobe[0] * wG + b.pTipSlab[0] * wS + b.pStiefel[0] * wP, b.pTipGlobe[1] * wG + b.pTipSlab[1] * wS + b.pStiefel[1] * wP, b.pTipGlobe[2] * wG + b.pTipSlab[2] * wS + b.pStiefel[2] * wP];
        let fv = 1.0;
        if (wG > 0.15) {
          const nd = dot3(b.normal, [cam.eye[0] - p[0], cam.eye[1] - p[1], cam.eye[2] - p[2]]);
          if (nd < -0.12 && wG > 0.85) continue;
          fv = Math.max(0, Math.min(1, (nd + 0.18) / 0.45)) * wG + (1 - wG);
        }
        const pr = proj(p); if (!pr) continue;
        const isSel = (s.selected.kind === 'beacon' && s.selected.idx === i) || (s.hovered && s.hovered.kind === 'beacon' && s.hovered.idx === i);
        const sz = (isSel ? 22 : 15) * (2.6 / Math.max(1.4, pr.vz));
        s.pickTargets.push({ kind: 'beacon', idx: i, sx: pr.sx, sy: pr.sy, rPx: 18, prio: 3 });
        this.sortEntries.push({ depth: pr.vz - 0.02, cx: pr.cx, cy: pr.cy, e1x: sz, e1y: 0, e2x: 0, e2y: sz, r: 1.0, g: 0.90, b: 0.34, a: 0.96 * fv, layer: 5, hi: isSel ? 1 : 0, phase: i * 0.9, param: 1.0 });
      }
    }
    this.sortEntries.sort((a, b) => b.depth - a.depth);
  }

  render(timeSec, pal) {
    const now = performance.now();
    const s = this.state;
    const dt = Math.min(0.05, Math.max(0.001, (now - s.lastTime) / 1000));
    s.lastTime = now;
    s.fpsSmoothed = s.fpsSmoothed * 0.9 + (1 / dt) * 0.1;
    s.animTime += dt;
    s.auroraMix += ((s.auroraOn ? 1 : 0) - s.auroraMix) * (1 - Math.exp(-dt * 5.5));
    if (s.autoOrbit) s.targetYaw += dt * 0.12;
    const damp = 1 - Math.exp(-dt * 7.5);
    s.yaw += (s.targetYaw - s.yaw) * damp;
    s.pitch += (s.targetPitch - s.pitch) * damp;
    s.dist += (s.targetDist - s.dist) * damp;
    const tW = [s.spaceTarget === 0 ? 1 : 0, s.spaceTarget === 1 ? 1 : 0, s.spaceTarget === 2 ? 1 : 0];
    let sw = 0;
    for (let i = 0; i < 3; i++) { s.spaceWeights[i] += (tW[i] - s.spaceWeights[i]) * (1 - Math.exp(-dt * 6.5)); sw += s.spaceWeights[i]; }
    if (sw > 0) for (let i = 0; i < 3; i++) s.spaceWeights[i] /= sw;
    if (s.playingYears) {
      s.playTimer += dt;
      if (s.playTimer >= 1.65) {
        s.playTimer = 0;
        const yrs = ['2015', '2020', '2024', '2025'];
        s.year = yrs[(yrs.indexOf(s.year) + 1) % yrs.length];
      }
    }

    const vgl = this.vuxGl, g = this.gl;
    const W = vgl.cssW, H = vgl.cssH, dpr = vgl.dpr;
    const revPx = vgl.revealPx();
    this._ensureFbos(vgl.canvas.width, vgl.canvas.height);
    const cam = this._computeCam(W, H);

    if (this.ready) {
      // PASS 0: HDR Offscreen Scene (0 B Hardware Z-Buffer)
      g.bindFramebuffer(g.FRAMEBUFFER, this.sceneFbo.fbo);
      g.viewport(0, 0, this.sceneFbo.w, this.sceneFbo.h);
      g.disable(g.BLEND);
      g.useProgram(this.backdropProg);
      g.uniform3fv(g.getUniformLocation(this.backdropProg, 'u_camPos'), cam.eye);
      g.uniform3fv(g.getUniformLocation(this.backdropProg, 'u_camRight'), cam.right);
      g.uniform3fv(g.getUniformLocation(this.backdropProg, 'u_camUp'), cam.up);
      g.uniform3fv(g.getUniformLocation(this.backdropProg, 'u_camFwd'), cam.fwd);
      g.uniform2f(g.getUniformLocation(this.backdropProg, 'u_tanHalf'), cam.tanHalfX, cam.tanHalfY);
      g.uniform1f(g.getUniformLocation(this.backdropProg, 'u_globeAlpha'), s.spaceWeights[0]);
      g.uniform1f(g.getUniformLocation(this.backdropProg, 'u_slabAlpha'), s.spaceWeights[1]);
      g.uniform1f(g.getUniformLocation(this.backdropProg, 'u_seismicOn'), s.layers.seismic ? 1.0 : 0.0);
      g.uniform1f(g.getUniformLocation(this.backdropProg, 'u_time'), s.animTime);
      g.uniform1f(g.getUniformLocation(this.backdropProg, 'u_revealX'), revPx);
      g.bindVertexArray(this.fsVao); g.drawArrays(g.TRIANGLES, 0, 3);

      const vecV = this._buildVectors(cam);
      if (vecV.length > 0) {
        g.useProgram(this.lineProg);
        g.uniformMatrix4fv(g.getUniformLocation(this.lineProg, 'u_mvp'), false, cam.mvp);
        g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA);
        g.bindVertexArray(this.lineVao); g.bindBuffer(g.ARRAY_BUFFER, this.lineBuf);
        g.bufferData(g.ARRAY_BUFFER, vecV, g.DYNAMIC_DRAW);
        g.drawArrays(g.LINES, 0, vecV.length / 7);
        vgl.stats.vecTris += Math.floor(vecV.length / 14);
      }
      const ribV = this._buildRibbons(cam);
      if (ribV.length > 0) {
        g.useProgram(this.ribbonProg);
        g.uniformMatrix4fv(g.getUniformLocation(this.ribbonProg, 'u_mvp'), false, cam.mvp);
        g.uniform1f(g.getUniformLocation(this.ribbonProg, 'u_time'), s.animTime);
        g.uniform1f(g.getUniformLocation(this.ribbonProg, 'u_auroraMix'), s.auroraMix);
        g.uniform1i(g.getUniformLocation(this.ribbonProg, 'u_renderMode'), s.mode);
        g.uniform1f(g.getUniformLocation(this.ribbonProg, 'u_revealX'), revPx);
        g.enable(g.BLEND); g.blendFunc(g.ONE, s.mode === 0 ? g.ONE : g.ONE_MINUS_SRC_ALPHA);
        g.bindVertexArray(this.ribbonVao); g.bindBuffer(g.ARRAY_BUFFER, this.ribbonBuf);
        g.bufferData(g.ARRAY_BUFFER, ribV, g.DYNAMIC_DRAW);
        g.drawArrays(g.TRIANGLES, 0, ribV.length / 17);
        vgl.stats.vecTris += Math.floor(ribV.length / 51);
      }

      this._buildSplats(cam, W, H);
      const count = Math.min(this.MAX_INST, this.sortEntries.length);
      if (count > 0) {
        for (let i = 0; i < count; i++) {
          const e = this.sortEntries[i], o = i * this.INST_FLOATS;
          this.instData[o] = e.cx; this.instData[o + 1] = e.cy;
          this.instData[o + 2] = e.e1x * dpr; this.instData[o + 3] = e.e1y * dpr;
          this.instData[o + 4] = e.e2x * dpr; this.instData[o + 5] = e.e2y * dpr;
          this.instData[o + 6] = e.r; this.instData[o + 7] = e.g; this.instData[o + 8] = e.b; this.instData[o + 9] = e.a;
          this.instData[o + 10] = e.layer; this.instData[o + 11] = e.hi; this.instData[o + 12] = e.phase; this.instData[o + 13] = e.param;
        }
        g.useProgram(this.splatProg);
        g.uniform2f(g.getUniformLocation(this.splatProg, 'u_viewport'), vgl.canvas.width, vgl.canvas.height);
        g.uniform1i(g.getUniformLocation(this.splatProg, 'u_renderMode'), s.mode);
        g.uniform1f(g.getUniformLocation(this.splatProg, 'u_time'), s.animTime);
        g.uniform1f(g.getUniformLocation(this.splatProg, 'u_auroraMix'), s.auroraMix);
        g.uniform1f(g.getUniformLocation(this.splatProg, 'u_revealX'), revPx);
        g.enable(g.BLEND); g.blendFunc(g.ONE, s.mode === 0 ? g.ONE : g.ONE_MINUS_SRC_ALPHA);
        g.bindVertexArray(this.quadVao); g.bindBuffer(g.ARRAY_BUFFER, this.instBuf);
        g.bufferSubData(g.ARRAY_BUFFER, 0, this.instData.subarray(0, count * this.INST_FLOATS));
        g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, count);
        vgl.stats.splatCount += count;
      }

      // PASS 1 & 2: Dual-Scale Optical Bloom
      g.disable(g.BLEND); g.useProgram(this.blurProg); g.activeTexture(g.TEXTURE0);
      g.uniform1i(g.getUniformLocation(this.blurProg, 'u_tex'), 0);
      g.bindVertexArray(this.fsVao);
      g.bindFramebuffer(g.FRAMEBUFFER, this.bloomA.fbo); g.viewport(0, 0, this.bloomA.w, this.bloomA.h);
      g.bindTexture(g.TEXTURE_2D, this.sceneFbo.tex); g.uniform2f(g.getUniformLocation(this.blurProg, 'u_dir'), 1 / this.bloomA.w, 0); g.uniform1f(g.getUniformLocation(this.blurProg, 'u_extract'), 1.0);
      g.drawArrays(g.TRIANGLES, 0, 3);
      g.bindFramebuffer(g.FRAMEBUFFER, this.bloomB.fbo); g.bindTexture(g.TEXTURE_2D, this.bloomA.tex);
      g.uniform2f(g.getUniformLocation(this.blurProg, 'u_dir'), 0, 1 / this.bloomB.h); g.uniform1f(g.getUniformLocation(this.blurProg, 'u_extract'), 0.0);
      g.drawArrays(g.TRIANGLES, 0, 3);
      g.bindFramebuffer(g.FRAMEBUFFER, this.bloomA.fbo); g.bindTexture(g.TEXTURE_2D, this.bloomB.tex);
      g.uniform2f(g.getUniformLocation(this.blurProg, 'u_dir'), 2.3 / this.bloomA.w, 0); g.drawArrays(g.TRIANGLES, 0, 3);
      g.bindFramebuffer(g.FRAMEBUFFER, this.bloomB.fbo); g.bindTexture(g.TEXTURE_2D, this.bloomA.tex);
      g.uniform2f(g.getUniformLocation(this.blurProg, 'u_dir'), 0, 2.3 / this.bloomB.h); g.drawArrays(g.TRIANGLES, 0, 3);

      // PASS 3: ACES Filmic Composite to Screen
      g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, vgl.canvas.width, vgl.canvas.height);
      g.useProgram(this.compProg);
      g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, this.sceneFbo.tex); g.uniform1i(g.getUniformLocation(this.compProg, 'u_scene'), 0);
      g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, this.bloomB.tex); g.uniform1i(g.getUniformLocation(this.compProg, 'u_bloom'), 1);
      g.uniform1f(g.getUniformLocation(this.compProg, 'u_bloomStrength'), (s.mode === 3 || revPx > 0.5) ? 0.52 : 0.88);
      g.drawArrays(g.TRIANGLES, 0, 3);
      g.bindVertexArray(null);
      g.enable(g.BLEND);
      g.blendFuncSeparate(g.SRC_ALPHA, g.ONE_MINUS_SRC_ALPHA, g.ONE, g.ONE_MINUS_SRC_ALPHA);
      vgl.stats.drawCalls += 8;
    }

    // 2. Pure-VectorUX Observatory HUD (0 HTML DOM, 0 Canvas2D!)
    this._renderHud(W, H);
  }

  _renderHud(W, H) {
    const vgl = this.vuxGl, s = this.state;
    const isDesktop = W >= 1080;
    const isTablet = W >= 768;
    const glass = [0.024, 0.039, 0.078, 0.82];
    const brd = [0.58, 0.64, 0.72, 0.22];
    const aurora = [0.00, 0.96, 0.63, 1.0];
    const sky = [0.22, 0.74, 0.97, 1.0];
    const seis = [1.00, 0.30, 0.43, 1.0];
    const oval = [0.65, 0.55, 0.98, 1.0];
    const beac = [0.99, 0.88, 0.28, 1.0];
    const ink = [0.95, 0.97, 0.99, 1.0];
    const mut = [0.58, 0.64, 0.72, 1.0];

    const subY = TOPBAR_H + 8;

    // Top control ribbon (Space + Mode + Colored Layer Chips + HDR16F BLOOM / Z-BUF badges matching prod_splats.png!)
    const barW = Math.min(W - 24, 1280);
    const barX = (W - barW) * 0.5;
    vgl.pushBox(barX, subY, barW, 34, glass, { radius: 8, borderW: 1, border: brd });
    let cx = barX + 8;
    const spaces = [['0', 'Globe 3D'], ['1', 'Slab'], ['2', 'Stiefel 6D']];
    for (const [k, lbl] of spaces) {
      const idx = Number(k);
      const bw = vgl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.8) + 12;
      const act = s.spaceTarget === idx;
      vgl.pushBox(cx, subY + 5, bw, 24, act ? [0.22, 0.74, 0.97, 0.22] : [0.06, 0.09, 0.16, 0.6], { radius: 5, borderW: 1, border: act ? sky : brd });
      vgl.pushText(lbl, cx + 6, subY + 20.5, 9.8, FONT_MONO_BOLD, act ? sky : ink);
      this.shell.registerHit({
        id: `obs-space-${idx}`, x: cx, y: subY + 5, w: bw, h: 24, cursor: 'pointer',
        onClick: () => {
          s.spaceTarget = idx;
          if (idx === 1) { s.targetPitch = 0.28; s.targetYaw = Math.PI * 0.5; s.targetDist = 2.95; }
          if (idx === 2) { s.targetPitch = 0.42; s.targetYaw = 0.76; s.targetDist = 3.35; }
          if (idx === 0) s.targetDist = 2.55;
        },
      });
      cx += bw + 4;
    }
    cx += 5;
    const modes = [['0', 'Aurora'], ['1', 'OKLCH'], ['2', 'Δ15-25'], ['3', '2σ Wire']];
    for (const [k, lbl] of modes) {
      const idx = Number(k);
      const bw = vgl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.8) + 11;
      if (cx + bw > barX + barW - 8) break;
      const act = s.mode === idx;
      const ac = idx === 0 ? aurora : sky;
      vgl.pushBox(cx, subY + 5, bw, 24, act ? [ac[0], ac[1], ac[2], 0.20] : [0.06, 0.09, 0.16, 0.6], { radius: 5, borderW: 1, border: act ? ac : brd });
      vgl.pushText(lbl, cx + 5.5, subY + 20.5, 9.8, FONT_MONO_BOLD, act ? ac : ink);
      this.shell.registerHit({
        id: `obs-mode-${idx}`, x: cx, y: subY + 5, w: bw, h: 24, cursor: 'pointer',
        onClick: () => { s.mode = idx; },
      });
      cx += bw + 4;
    }
    if (isDesktop) {
      cx += 6;
      const lChips = [['light', 'Light', aurora], ['seismic', 'Seismic', seis], ['oval', 'NOAA Oval', oval], ['beacons', 'Observatories', beac]];
      for (const [lk, ll, lc] of lChips) {
        const bw = vgl.fontBank.measureWidth(ll, FONT_MONO_BOLD, 9.6) + 20;
        if (cx + bw > barX + barW - 260) break;
        const on = s.layers[lk];
        vgl.pushBox(cx, subY + 5, bw, 24, on ? [lc[0], lc[1], lc[2], 0.16] : [0.05, 0.08, 0.14, 0.5], { radius: 5, borderW: 1, border: on ? lc : brd });
        vgl.pushCircle(cx + 9, subY + 17, 3.2, on ? lc : mut, { glow: on ? 5 : 0 });
        vgl.pushText(ll, cx + 16, subY + 20.5, 9.6, FONT_MONO_BOLD, on ? ink : mut);
        this.shell.registerHit({ id: `obs-top-layer-${lk}`, x: cx, y: subY + 5, w: bw, h: 24, cursor: 'pointer', onClick: () => { s.layers[lk] = !s.layers[lk]; } });
        cx += bw + 4;
      }
    }
    if (isTablet) {
      const fuchsia = [0.85, 0.27, 0.94, 1.0];
      const pill = `${this.sortEntries.length.toLocaleString()} PRIMS · ${Math.round(s.fpsSmoothed)} FPS`;
      const pw = vgl.fontBank.measureWidth(pill, FONT_MONO, 9.2);
      const px = barX + barW - pw - 10;
      if (cx + pw + 18 < barX + barW) {
        vgl.pushText(pill, px, subY + 20.5, 9.2, FONT_MONO, sky);
        const hW = 86, zW = 64;
        if (px - hW - zW - 14 > cx) {
          vgl.pushBox(px - hW - 6, subY + 6, hW, 22, [fuchsia[0], fuchsia[1], fuchsia[2], 0.16], { radius: 11, borderW: 1, border: [fuchsia[0], fuchsia[1], fuchsia[2], 0.52] });
          vgl.pushText('HDR16F BLOOM', px - hW + 2, subY + 20, 8.6, FONT_MONO_BOLD, [0.96, 0.68, 1.0, 1]);
          vgl.pushBox(px - hW - zW - 12, subY + 6, zW, 22, [aurora[0], aurora[1], aurora[2], 0.14], { radius: 11, borderW: 1, border: [aurora[0], aurora[1], aurora[2], 0.50] });
          vgl.pushText(`${vgl.depthBits} B Z-BUF`, px - hW - zW - 4, subY + 20, 8.6, FONT_MONO_BOLD, aurora);
        }
      }
    } else {
      const ibw = 68;
      vgl.pushBox(barX + barW - ibw - 6, subY + 5, ibw, 24, [0.06, 0.09, 0.16, 0.8], { radius: 5, borderW: 1, border: sky });
      vgl.pushText('Inspector', barX + barW - ibw + 2, subY + 20.5, 9.5, FONT_MONO_BOLD, sky);
      this.shell.registerHit({ id: 'obs-toggle-inspector', x: barX + barW - ibw - 6, y: subY + 5, w: ibw, h: 24, cursor: 'pointer', onClick: () => { s.inspectorOpenMobile = !s.inspectorOpenMobile; } });
    }

    // LEFT 4-MODALITY DECK (Desktop >= 1080)
    if (isDesktop) {
      const lx = 14, ly = subY + 46, lw = 258;
      vgl.pushBox(lx, ly, lw, 224, glass, { radius: 10, borderW: 1, border: brd });
      vgl.pushText('4 VISUAL MODALITIES', lx + 12, ly + 20, 10, FONT_MONO_BOLD, sky);
      vgl.pushText('CLICK TO TOGGLE', lx + lw - 96, ly + 20, 9, FONT_MONO, mut);
      const rows = [
        ['light',   'Light Contamination', 'Aurora curtains & jewel splats', '70k obs', aurora],
        ['seismic', 'USGS Seismic Depth',  'Inward mantle spikes (0-652km)', `${this.quakes.length} M4.5+`, seis],
        ['oval',    'NOAA OVATION Oval',   'High-altitude polar plasma halo', `${this.ovationCells.length} cells`, oval],
        ['beacons', 'Dark-Sky Observatories', 'Pure-vector skyward lasers', `${this.beacons.length} Sites`, beac],
      ];
      let ry = ly + 32;
      for (const [k, t, sub, badge, col] of rows) {
        const on = s.layers[k];
        vgl.pushBox(lx + 10, ry, lw - 20, 42, on ? [col[0], col[1], col[2], 0.09] : [0.04, 0.06, 0.10, 0.45], {
          radius: 7, borderW: 1, border: on ? [col[0], col[1], col[2], 0.38] : brd,
        });
        vgl.pushCircle(lx + 22, ry + 15, 4, on ? col : mut);
        vgl.pushText(t, lx + 31, ry + 18, 11, FONT_SANS_BOLD, on ? ink : mut);
        vgl.pushText(sub, lx + 20, ry + 34, 9.5, FONT_SANS, mut);
        const bw = vgl.fontBank.measureWidth(badge, FONT_MONO, 9);
        vgl.pushText(badge, lx + lw - bw - 16, ry + 18, 9, FONT_MONO_BOLD, on ? col : mut);
        this.shell.registerHit({
          id: `obs-layer-${k}`, x: lx + 10, y: ry, w: lw - 20, h: 42, cursor: 'pointer',
          onClick: () => { s.layers[k] = !s.layers[k]; },
        });
        ry += 46;
      }

      // Legend card
      const lgY = ly + 234;
      vgl.pushBox(lx, lgY, lw, 108, glass, { radius: 10, borderW: 1, border: brd });
      const legTitle = s.mode === 0 ? 'AURORA SKYGLOW' : s.mode === 1 ? 'OKLCH CYLINDER' : s.mode === 2 ? 'DECADE SHIFT 15->25' : 'DIR-05 2σ WIREFRAME';
      vgl.pushText(legTitle, lx + 12, lgY + 20, 10, FONT_MONO_BOLD, aurora);
      // 4-segment multi-stop rainbow Aurora Skyglow gradient bar (cyan -> emerald -> gold -> magenta -> violet!)
      const barSegs = [
        [[0.04, 0.86, 1.00, 1], [0.02, 0.98, 0.68, 1]],
        [[0.02, 0.98, 0.68, 1], [1.00, 0.78, 0.14, 1]],
        [[1.00, 0.78, 0.14, 1], [1.00, 0.28, 0.56, 1]],
        [[1.00, 0.28, 0.56, 1], [0.66, 0.33, 0.97, 1]],
      ];
      const sw = (lw - 24) / 4;
      barSegs.forEach(([ca, cb], bi) => {
        vgl.pushBox(lx + 12 + bi * sw, lgY + 28, sw + 0.6, 8, ca, { radius: bi === 0 || bi === 3 ? 3 : 0, gradMode: 1, fillB: cb });
      });
      vgl.pushText('22.0 (B1)         19.5 (B5)        16.5 (B9)', lx + 12, lgY + 48, 9, FONT_MONO, mut);
      vgl.pushBox(lx + 12, lgY + 58, 112, 38, [0.85, 0.27, 0.94, 0.10], { radius: 6, borderW: 1, border: [0.85, 0.27, 0.94, 0.30] });
      vgl.pushText('URBAN CLOUDS', lx + 18, lgY + 72, 8.5, FONT_MONO, [0.94, 0.67, 0.99, 1]);
      vgl.pushText('+1.19 mag', lx + 18, lgY + 89, 11, FONT_MONO_BOLD, [0.96, 0.82, 1.0, 1]);
      vgl.pushBox(lx + 132, lgY + 58, 112, 38, [0.00, 0.96, 0.63, 0.08], { radius: 6, borderW: 1, border: [0.00, 0.96, 0.63, 0.30] });
      vgl.pushText('DARK CLOUDS', lx + 138, lgY + 72, 8.5, FONT_MONO, aurora);
      vgl.pushText('-0.43 mag', lx + 138, lgY + 89, 11, FONT_MONO_BOLD, [0.65, 0.96, 0.82, 1]);
    }

    // RIGHT ADAPTIVE MULTI-MODAL INSPECTOR (Desktop/Tablet or Mobile toggled)
    if (isTablet || s.inspectorOpenMobile) {
      const iw = 296;
      const ix = W - iw - 14;
      const iy = subY + 46;
      const active = s.hovered || s.selected;
      let eyebrow = 'VIRTUAL ZENITH TELESCOPE', title = 'Globe at Night', badge = 'BORTLE 8', bCol = aurora;
      let mLbl = 'Surviving Stars', mVal = '34', mUnit = '/ 5,000', mPct = 0.02, sub1 = '', sub2 = '';
      let stats = [['Median SQM', '17.8'], ['Art. Ratio', '46.9x'], ['Obs', 'n=995'], ['NOAA Oval', '0%']];
      let lensKind = 'sky', lensArg = { sqm: 17.8, lm: 2.0, cloud: 0.1 };

      if (active.kind === 'quake' && this.quakes[active.idx]) {
        const q = this.quakes[active.idx];
        eyebrow = 'USGS SEISMIC HYPOCENTER'; title = q.place; badge = `M ${q.mag.toFixed(1)}`; bCol = seis;
        mLbl = 'Hypocenter Depth'; mVal = `${q.depth}`; mUnit = 'km below'; mPct = Math.max(0.05, q.depthNorm);
        sub1 = q.regime; sub2 = `${Math.abs(q.lat).toFixed(1)}°${q.lat >= 0 ? 'N' : 'S'}, ${Math.abs(q.lon).toFixed(1)}°${q.lon >= 0 ? 'E' : 'W'}`;
        stats = [['Magnitude', `Mw ${q.mag.toFixed(1)}`], ['Slab Depth', `${q.depth} km`], ['Form', 'Inward Spike'], ['P-Wave', q.mag >= 5.2 ? 'Active' : 'Sub']];
        lensKind = 'quake'; lensArg = q;
      } else if (active.kind === 'beacon' && this.beacons[active.idx]) {
        const b = this.beacons[active.idx];
        eyebrow = 'DARK-SKY OBSERVATORY'; title = b.name; badge = `BORTLE ${b.bortle}`; bCol = beac;
        mLbl = 'Surviving Stars'; mVal = b.stars.toLocaleString(); mUnit = '/ 5,000'; mPct = Math.min(1, b.stars / 5000);
        sub1 = b.facility; sub2 = `${b.region} · ${b.elev}m`;
        stats = [['Typical SQM', `${b.sqm.toFixed(2)}`], ['Altitude', `${b.elev}m`], ['Form', 'Vector Laser'], ['NOAA Oval', `${b.ovationProb}%`]];
        lensKind = 'sky'; lensArg = { sqm: b.sqm, lm: 6.7, cloud: 0.05 };
      } else {
        const list = this.yearClusters[s.year] || [];
        const c = list[active.idx] || list[0];
        if (c) {
          eyebrow = 'VIRTUAL ZENITH TELESCOPE'; title = c.country; badge = `BORTLE ${c.bortle}`; bCol = aurora;
          mLbl = 'Surviving Stars'; mVal = c.stars.toLocaleString(); mUnit = '/ 5,000'; mPct = Math.min(1, c.stars / 5000);
          sub1 = (1 - mPct) < 0.05 ? 'Milky Way visible' : `${((1 - mPct) * 100).toFixed(1)}% obscured`;
          sub2 = `NELM ${c.lm.toFixed(1)} · Cloud ${Math.round(c.cloud * 100)}%`;
          stats = [['Median SQM', `${c.sqm.toFixed(2)}`], ['Art. Ratio', `${c.art.toFixed(1)}x`], ['Obs', `n=${c.n}`], ['NOAA Oval', `${c.ovationProb}%`]];
          lensKind = 'sky'; lensArg = { sqm: c.sqm, lm: c.lm, cloud: c.cloud };
        }
      }

      vgl.pushBox(ix, iy, iw, 272, glass, { radius: 10, borderW: 1, border: brd });
      vgl.pushText(eyebrow, ix + 12, iy + 20, 9.5, FONT_MONO_BOLD, bCol);
      const tTrunc = title.length > 25 ? title.slice(0, 24) + '…' : title;
      vgl.pushText(tTrunc, ix + 12, iy + 36, 13, FONT_SANS_BOLD, ink);
      const bw = vgl.fontBank.measureWidth(badge, FONT_MONO_BOLD, 9.5) + 12;
      vgl.pushBox(ix + iw - bw - 12, iy + 14, bw, 22, [bCol[0], bCol[1], bCol[2], 0.16], { radius: 6, borderW: 1, border: bCol });
      vgl.pushText(badge, ix + iw - bw - 6, iy + 28.5, 9.5, FONT_MONO_BOLD, bCol);

      // Circular Pure-WebGL2 Zenith Telescope OR Seismic Seismogram Lens (0 Canvas2D!)
      const lCx = ix + 56, lCy = iy + 96, lR = 42;
      vgl.pushCircle(lCx, lCy, lR, lensKind === 'quake' ? [0.10, 0.03, 0.08, 0.96] : [0.02, 0.05, 0.12, 0.96], { borderW: 1.5, border: bCol });
      if (lensKind === 'sky') {
        const tC = Math.max(0, Math.min(1, (22.0 - lensArg.sqm) / 5.6));
        vgl.pushCircle(lCx, lCy, lR - 3, [0.04 + 0.45 * tC, 0.08 + 0.25 * tC, 0.18 + 0.28 * tC, 0.42]);
        vgl.pushLine2D(lCx - lR + 4, lCy, lCx + lR - 4, lCy, 0.8, [0.0, 0.96, 0.63, 0.25]);
        vgl.pushLine2D(lCx, lCy - lR + 4, lCx, lCy + lR - 4, 0.8, [0.0, 0.96, 0.63, 0.25]);
        const effLm = Math.max(0.8, lensArg.lm);
        for (let i = 0; i < ZENITH_STARS.length; i++) {
          const st = ZENITH_STARS[i];
          const lLm = effLm - (st.x * st.x + st.y * st.y) * (0.8 + 1.4 * tC);
          if (st.mag > lLm) continue;
          const m = Math.max(0, lLm - st.mag);
          const a = Math.min(1, 0.35 + m * 0.35) * (1 - lensArg.cloud * 0.5);
          vgl.pushCircle(lCx + st.x * (lR - 4), lCy + st.y * (lR - 4), Math.min(2.2, 0.8 + m * 0.35), [0.88, 0.96, 1.0, a]);
        }
        vgl.pushText('N', lCx - 3, lCy - lR + 10, 8.5, FONT_MONO_BOLD, aurora);
      } else {
        const q = lensArg;
        const amp = 8 + 18 * q.magNorm;
        const pts = [];
        for (let k = 0; k <= 36; k++) {
          const u = k / 36;
          const pw = Math.exp(-Math.pow((u - 0.30) * 12, 2)) * Math.sin(u * 60) * amp * 0.45;
          const swv = Math.exp(-Math.pow((u - 0.58) * 8, 2)) * Math.sin(u * 42 + 1.2) * amp;
          pts.push([lCx - (lR - 6) + u * (lR - 6) * 2, lCy + pw + swv]);
        }
        vgl.pushPolyline2D(pts, 1.5, seis);
        const dy = lCy - lR + 12 + (lR * 2 - 24) * q.depthNorm;
        vgl.pushLine2D(lCx, lCy - lR + 10, lCx, dy, 1.0, [1.0, 0.72, 0.48, 0.55]);
        vgl.pushCircle(lCx, dy, 4 + 2.5 * q.magNorm, q.depth >= 220 ? oval : seis);
      }

      // Metric summary right of circular lens
      const mx = ix + 110;
      vgl.pushText(mLbl.toUpperCase(), mx, iy + 64, 9, FONT_MONO, mut);
      vgl.pushText(mVal, mx, iy + 86, 18, FONT_MONO_BOLD, bCol);
      const vw = vgl.fontBank.measureWidth(mVal, FONT_MONO_BOLD, 18);
      vgl.pushText(mUnit, mx + vw + 5, iy + 86, 10, FONT_MONO, mut);
      vgl.pushBox(mx, iy + 94, iw - 124, 6, [0.58, 0.64, 0.72, 0.22], { radius: 3 });
      vgl.pushBox(mx, iy + 94, Math.max(4, (iw - 124) * mPct), 6, bCol, { radius: 3 });
      vgl.pushText(sub1.slice(0, 26), mx, iy + 116, 10, FONT_MONO, bCol);
      vgl.pushText(sub2.slice(0, 28), mx, iy + 131, 9.5, FONT_MONO, mut);

      // 2x2 stat grid
      for (let i = 0; i < 4; i++) {
        const c = i % 2, r = Math.floor(i / 2);
        const gx = ix + 12 + c * 138, gy = iy + 152 + r * 54;
        vgl.pushBox(gx, gy, 132, 46, [0.04, 0.07, 0.13, 0.72], { radius: 6, borderW: 1, border: brd });
        vgl.pushText(stats[i][0], gx + 8, gy + 16, 9, FONT_MONO, mut);
        vgl.pushText(stats[i][1], gx + 8, gy + 36, 12, FONT_MONO_BOLD, ink);
      }

      // Bortle Histogram Card below Inspector (if enough vertical room)
      const hy = iy + 282;
      if (hy + 110 < H - 108 && this.data?.summary?.years?.[s.year]) {
        const ys = this.data.summary.years[s.year];
        vgl.pushBox(ix, hy, iw, 108, glass, { radius: 10, borderW: 1, border: brd });
        vgl.pushText('GLOBAL BORTLE PULSE', ix + 12, hy + 19, 9.5, FONT_MONO_BOLD, sky);
        const cntTxt = `${ys.valid_obs.toLocaleString()} (${s.year})`;
        vgl.pushText(cntTxt, ix + iw - vgl.fontBank.measureWidth(cntTxt, FONT_MONO, 9) - 12, hy + 19, 9, FONT_MONO, mut);
        const hist = ys.bortle_hist || {};
        const mxH = Math.max(1, ...Object.values(hist));
        const bCols = [[0,0.9,1,1],[0,0.96,0.63,1],[0.06,0.72,0.5,1],[0.13,0.83,0.93,1],[0.98,0.75,0.14,1],[0.96,0.62,0.04,1],[0.98,0.44,0.52,1],[0.95,0.25,0.37,1],[0.85,0.27,0.94,1]];
        const barAreaW = iw - 24, bwBar = barAreaW / 9 - 4;
        for (let b = 1; b <= 9; b++) {
          const hFrac = Math.max(0.08, (hist[String(b)] || 0) / mxH);
          const bx = ix + 12 + (b - 1) * (bwBar + 4);
          const bh = 54 * hFrac;
          vgl.pushBox(bx, hy + 82 - bh, bwBar, bh, bCols[b - 1], { radius: 2 });
          vgl.pushText(`B${b}`, bx + 4, hy + 96, 8.5, FONT_MONO, mut);
        }
      }
    }

    // BOTTOM PRESETS + TIMELINE DOCK
    const dockW = Math.min(W - 24, 960);
    const dockX = (W - dockW) * 0.5;
    const dockY = H - 90;
    // Preset row
    const presets = [
      ['global', 'Global'],
      ['ring_of_fire', 'Ring of Fire'],
      ['subduction_slab', 'Cross-Section'],
      ['polar_oval', 'Arctic Oval'],
      ['sanctuary', 'IDA Sanctuary'],
      ['atacama', 'Paranal VLT'],
      ['stiefel', 'Stiefel 6D'],
    ];
    let px = dockX;
    for (const [k, lbl] of presets) {
      const pw = vgl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.5) + 14;
      if (px + pw > dockX + dockW) break;
      vgl.pushBox(px, dockY, pw, 24, glass, { radius: 6, borderW: 1, border: brd });
      vgl.pushText(lbl, px + 7, dockY + 15.5, 9.5, FONT_MONO_BOLD, ink);
      this.shell.registerHit({ id: `obs-preset-${k}`, x: px, y: dockY, w: pw, h: 24, cursor: 'pointer', onClick: () => this.applyPreset(k) });
      px += pw + 6;
    }

    // Bottom timeline bar
    const by = dockY + 30;
    vgl.pushBox(dockX, by, dockW, 44, glass, { radius: 9, borderW: 1, border: brd });
    let tx = dockX + 10;
    const addBtn = (id, lbl, active, col, fn) => {
      const bw = vgl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10) + 12;
      if (tx + bw > dockX + dockW - 8) return;
      vgl.pushBox(tx, by + 9, bw, 26, active ? [col[0], col[1], col[2], 0.18] : [0.05, 0.08, 0.15, 0.65], { radius: 5, borderW: 1, border: active ? col : brd });
      vgl.pushText(lbl, tx + 6, by + 25.5, 10, FONT_MONO_BOLD, active ? col : ink);
      this.shell.registerHit({ id, x: tx, y: by + 9, w: bw, h: 26, cursor: 'pointer', onClick: fn });
      tx += bw + 5;
    };
    addBtn('obs-play', s.playingYears ? '❚❚ Stop' : '▶ 10-Yr', s.playingYears, aurora, () => { s.playingYears = !s.playingYears; s.playTimer = 0; });
    for (const yr of ['2015', '2020', '2024', '2025']) {
      addBtn(`obs-yr-${yr}`, yr, s.year === yr, sky, () => { s.year = yr; if (s.selected.kind === 'light') s.selected.idx = 0; });
    }
    if (isTablet) {
      tx += 6;
      for (const cf of ['all', 'clear', 'cloudy']) {
        addBtn(`obs-cloud-${cf}`, cf[0].toUpperCase() + cf.slice(1), s.cloudFilter === cf, sky, () => { s.cloudFilter = cf; });
      }
      // Gain slider
      if (tx + 150 < dockX + dockW - 150) {
        tx += 8;
        vgl.pushText('GAIN', tx, by + 25, 9.5, FONT_MONO, mut);
        const sx = tx + 34, sw = 72;
        const t = (s.plumeGain - 0.6) / 1.4;
        vgl.pushBox(sx, by + 19, sw, 6, [0.58, 0.64, 0.72, 0.24], { radius: 3 });
        vgl.pushBox(sx, by + 19, sw * t, 6, aurora, { radius: 3 });
        vgl.pushCircle(sx + sw * t, by + 22, 6, ink, { borderW: 1.2, border: aurora });
        const setG = (mx) => { s.plumeGain = 0.6 + Math.max(0, Math.min(1, (mx - sx) / sw)) * 1.4; };
        this.shell.registerHit({ id: 'obs-gain', x: sx - 4, y: by + 10, w: sw + 8, h: 24, cursor: 'ew-resize', onDrag: setG, onClick: setG });
        tx = sx + sw + 10;
      }
    }
    addBtn('obs-aurora', s.auroraOn ? 'Aurora ON' : 'Aurora OFF', s.auroraOn, aurora, () => { s.auroraOn = !s.auroraOn; });
    addBtn('obs-orbit', s.autoOrbit ? 'Orbit ON' : 'Orbit OFF', s.autoOrbit, sky, () => { s.autoOrbit = !s.autoOrbit; });

    // Active 3D Pick Target Callout Ring + Badge (Pure WebGL2!)
    const active = s.hovered || s.selected;
    const found = s.pickTargets.find((t) => t.kind === active.kind && t.idx === active.idx);
    if (found && found.sy > subY + 42 && found.sy < dockY - 12) {
      const col = active.kind === 'quake' ? seis : active.kind === 'beacon' ? beac : aurora;
      const r = 11 + Math.sin(s.animTime * 4) * 1.5;
      vgl.pushCircle(found.sx, found.sy, r, [0, 0, 0, 0], { borderW: 1.6, border: col });
      const tag = active.kind === 'quake' && this.quakes[active.idx]
        ? `M${this.quakes[active.idx].mag.toFixed(1)} · -${this.quakes[active.idx].depth}km · ${this.quakes[active.idx].place}`
        : active.kind === 'beacon' && this.beacons[active.idx]
        ? `★ ${this.beacons[active.idx].name} · ${this.beacons[active.idx].sqm.toFixed(2)}`
        : this.yearClusters[s.year]?.[active.idx]
        ? `${this.yearClusters[s.year][active.idx].country} · ${this.yearClusters[s.year][active.idx].sqm.toFixed(1)} (B${this.yearClusters[s.year][active.idx].bortle})`
        : '';
      if (tag) {
        const tw = vgl.fontBank.measureWidth(tag, FONT_MONO_BOLD, 10) + 14;
        const tx2 = Math.max(16, Math.min(W - tw - 16, found.sx + 16));
        const ty2 = Math.max(subY + 46, Math.min(dockY - 28, found.sy - 11));
        vgl.pushBox(tx2, ty2, tw, 22, [0.02, 0.04, 0.09, 0.92], { radius: 6, borderW: 1, border: col });
        vgl.pushText(tag, tx2 + 7, ty2 + 14.5, 10, FONT_MONO_BOLD, ink);
      }
    }
  }
}
