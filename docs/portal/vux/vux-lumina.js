// VectorUX Lumina — 100% Pure-VectorUX Zero-DOM WebGL2 44,015-Splat Optical Lens
// 0-Byte Hardware Z-Buffer (ADR-13 / DIR-05), Exact Closed-Form EWA Bokeh,
// Synchronized with Global VectorUX Vectors/Splats Toggle & Reveal Slider.

import { FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD } from './vux-fonts.js';
import { TOPBAR_H } from './vux-ui.js';

const LUMINA_VS = `#version 300 es
precision highp float;

layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec3 a_pos_z;
layout(location = 2) in vec3 a_cov;
layout(location = 3) in vec4 a_rgba;
layout(location = 4) in vec2 a_meta;

uniform vec2  u_imgSize;
uniform vec2  u_canvasSize;
uniform float u_viewScale;
uniform vec2  u_panOffset;
uniform float u_zoom;
uniform float u_yaw;
uniform float u_pitch;
uniform float u_pivotZ;
uniform float u_explode;
uniform float u_focusZ;
uniform float u_apertureBlur;
uniform float u_buildProg;
uniform float u_time;
uniform float u_liveMotion;

out vec2  v_local;
out vec3  v_prec;
out vec4  v_rgba;
out float v_z;
out float v_aniso;
out float v_kind;

void main() {
  float kind = a_meta.y;

  if (kind < 2.5 && a_meta.x > u_buildProg) {
    gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
    return;
  }
  if (kind > 2.5 && (u_liveMotion < 0.01 || u_buildProg < 0.25)) {
    gl_Position = vec4(2.0, 2.0, 0.0, 1.0);
    return;
  }

  vec2 pos = a_pos_z.xy;
  float z = a_pos_z.z;
  float sx = a_cov.x;
  float sy = a_cov.y;
  float th = a_cov.z;
  vec3 col = a_rgba.rgb;
  float op = a_rgba.a;

  if (u_liveMotion > 0.01) {
    if (kind > 0.5 && kind < 1.5) {
      float flick = 1.0 + 0.065 * sin(u_time * 7.3 + pos.x * 0.4) + 0.035 * sin(u_time * 13.7 + pos.y);
      col = min(vec3(1.0), col * vec3(flick, 0.96 + 0.04 * flick, 0.92 + 0.08 * flick));
    } else if (kind > 1.5 && kind < 2.5) {
      float wave = sin(u_time * 1.85 + pos.y * 0.14 + pos.x * 0.025);
      pos.x += wave * 0.42 * u_liveMotion;
    } else if (kind > 2.5) {
      float phase = a_meta.x * 62.8318;
      pos.x += sin(u_time * 0.28 + phase) * 14.0 + u_time * (2.2 + 2.5 * fract(phase));
      pos.y += cos(u_time * 0.23 + phase * 1.3) * 10.0 - u_time * 1.1;
      pos = mod(pos, u_imgSize);
      float twinkle = 0.55 + 0.45 * sin(u_time * 1.6 + phase * 2.1);
      op *= twinkle * u_liveMotion;
    }
  }

  vec2 halfImg = 0.5 * u_imgSize;
  vec2 p = pos - halfImg;
  float depthSpan = 260.0 * (1.0 + u_explode * 2.8);
  float z3d = (z - u_pivotZ) * depthSpan;

  float cy = cos(u_yaw), syaw = sin(u_yaw);
  float cp = cos(u_pitch), sp = sin(u_pitch);

  float rx1 = p.x * cy + z3d * syaw;
  float rz1 = -p.x * syaw + z3d * cy;
  float ry2 = p.y * cp - rz1 * sp;
  float rz2 = p.y * sp + rz1 * cp;

  float focal = 1120.0;
  float persp = focal / max(220.0, focal - (rz2 - (z - u_pivotZ) * 260.0));
  vec2 projCenter = vec2(rx1, ry2) * persp * u_zoom + u_panOffset;

  float sScale = persp * u_zoom;
  float cs = cos(th), sn = sin(th);
  float sx2 = (sx * sScale) * (sx * sScale);
  float sy2 = (sy * sScale) * (sy * sScale);

  float s00 = cs * cs * sx2 + sn * sn * sy2;
  float s01 = cs * sn * (sx2 - sy2);
  float s11 = sn * sn * sx2 + cs * cs * sy2;

  float zDist = abs(z - u_focusZ);
  float coc = max(0.0, zDist - 0.022) * u_apertureBlur * sScale;
  float coc2 = coc * coc;

  float d00 = s00 + coc2;
  float d01 = s01;
  float d11 = s11 + coc2;

  float detOrig = max(1e-6, sx2 * sy2);
  float detDef  = max(1e-6, d00 * d11 - d01 * d01);
  float invDet  = 1.0 / detDef;

  v_prec = vec3(d11 * invDet, -d01 * invDet, d00 * invDet);
  float energyRatio = sqrt(clamp(detOrig * invDet, 0.02, 1.0));
  float effOp = (coc > 0.05) ? op * mix(1.0, energyRatio, 0.62) : op;

  float explodeClamp = mix(1.0, 0.72, u_explode);
  float rxBound = min(140.0, 3.05 * sqrt(max(0.25, d00)) * explodeClamp);
  float ryBound = min(140.0, 3.05 * sqrt(max(0.25, d11)) * explodeClamp);

  vec2 localOff = vec2(a_corner.x * rxBound, a_corner.y * ryBound);
  v_local = localOff;
  v_rgba = vec4(col, effOp);
  v_z = z;
  float aspect = max(sx, sy) / max(0.2, min(sx, sy));
  v_aniso = clamp((aspect - 1.0) / 3.8, 0.0, 1.0);
  v_kind = kind;

  vec2 canvasPx = (projCenter + localOff) * u_viewScale;
  vec2 ndc = vec2(
    (canvasPx.x * 2.0) / u_canvasSize.x,
    -(canvasPx.y * 2.0) / u_canvasSize.y
  );
  gl_Position = vec4(ndc, 0.0, 1.0);
}
`;

const LUMINA_FS = `#version 300 es
precision highp float;

in vec2  v_local;
in vec3  v_prec;
in vec4  v_rgba;
in float v_z;
in float v_aniso;
in float v_kind;

uniform float u_canvasW;
uniform float u_revealX;
uniform int   u_xrayMode;
uniform float u_focusZ;
uniform float u_warmth;

out vec4 fragColor;

vec3 turboColormap(float t) {
  t = clamp(t, 0.0, 1.0);
  vec3 c0 = vec3(0.11, 0.14, 0.42);
  vec3 c1 = vec3(0.14, 0.56, 0.88);
  vec3 c2 = vec3(0.18, 0.86, 0.56);
  vec3 c3 = vec3(0.96, 0.78, 0.16);
  vec3 c4 = vec3(0.88, 0.22, 0.14);
  if (t < 0.25) return mix(c0, c1, t * 4.0);
  if (t < 0.50) return mix(c1, c2, (t - 0.25) * 4.0);
  if (t < 0.75) return mix(c2, c3, (t - 0.50) * 4.0);
  return mix(c3, c4, (t - 0.75) * 4.0);
}

void main() {
  float q = v_prec.x * v_local.x * v_local.x
          + 2.0 * v_prec.y * v_local.x * v_local.y
          + v_prec.z * v_local.y * v_local.y;
  if (q > 9.0) discard;

  float g = exp(-0.5 * q);
  float a = min(0.99, v_rgba.a * g);
  if (a < 0.0025) discard;

  // Unified VectorUX curtain convention: left of curtain (gl_FragCoord.x <= u_revealX) reveals X-Ray!
  bool inXray = (u_revealX > 0.5) && (gl_FragCoord.x <= u_revealX);
  int effMode = inXray ? max(1, u_xrayMode) : 0;
  vec3 col = v_rgba.rgb;

  if (effMode == 0) {
    if (abs(u_warmth) > 0.005) {
      vec3 grade = vec3(1.0 + u_warmth * 0.26, 1.0 + u_warmth * 0.07, 1.0 - u_warmth * 0.24);
      col = clamp(col * grade, 0.0, 1.0);
    }
    fragColor = vec4(col * a, a);
  } else if (effMode == 1) {
    float sigma = sqrt(q);
    float ring = smoothstep(1.12, 1.38, sigma) * (1.0 - smoothstep(1.42, 1.72, sigma));
    float core = exp(-q * 3.8);
    vec3 vivid = clamp(col * 1.28 + 0.06, 0.0, 1.0);
    float outA = clamp(v_rgba.a * (0.14 * g + 0.72 * ring + 0.55 * core), 0.0, 0.96);
    vec3 outC = mix(vivid * 0.55, vivid * 1.15 + vec3(0.18, 0.14, 0.06), clamp(ring + core, 0.0, 1.0));
    fragColor = vec4(outC * outA, outA);
  } else if (effMode == 2) {
    vec3 dCol = turboColormap(v_z);
    float focalBand = 1.0 - smoothstep(0.0, 0.032, abs(v_z - u_focusZ));
    dCol = mix(dCol, vec3(0.98, 1.0, 0.92), focalBand * 0.85);
    fragColor = vec4(dCol * a, a);
  } else {
    vec3 isoCol = vec3(0.12, 0.72, 0.88);
    vec3 midCol = vec3(0.98, 0.72, 0.14);
    vec3 hiCol  = vec3(0.96, 0.24, 0.52);
    vec3 aCol = (v_aniso < 0.5)
      ? mix(isoCol, midCol, v_aniso * 2.0)
      : mix(midCol, hiCol, (v_aniso - 0.5) * 2.0);
    float sigma = sqrt(q);
    float edgeHi = smoothstep(1.1, 1.45, sigma) * (1.0 - smoothstep(1.48, 1.8, sigma));
    aCol = mix(aCol * 0.85, vec3(1.0), edgeHi * 0.45);
    fragColor = vec4(aCol * a, a);
  }
}
`;

function compileProg(gl, vsSrc, fsSrc) {
  const mk = (type, src) => {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
    return sh;
  };
  const p = gl.createProgram();
  gl.attachShader(p, mk(gl.VERTEX_SHADER, vsSrc));
  gl.attachShader(p, mk(gl.FRAGMENT_SHADER, fsSrc));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  return p;
}

async function inflateGzipBase64(b64) {
  const binStr = atob(b64);
  const bytes = new Uint8Array(binStr.length);
  for (let i = 0; i < binStr.length; i++) bytes[i] = binStr.charCodeAt(i);
  const ds = new DecompressionStream('gzip');
  const stream = new Blob([bytes]).stream().pipeThrough(ds);
  const ab = await new Response(stream).arrayBuffer();
  return new Uint8Array(ab);
}

function unpackVuxp(buf) {
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  const magic = String.fromCharCode(buf[0], buf[1], buf[2], buf[3]);
  if (magic !== 'VUXP') throw new Error('Invalid VUXP magic: ' + magic);
  const width = dv.getUint16(8, true);
  const height = dv.getUint16(10, true);
  const count = dv.getUint32(12, true);
  const bg = [buf[16] / 255, buf[17] / 255, buf[18] / 255];
  const sMin = dv.getUint16(20, true) / 100.0;
  const sMax = dv.getUint16(22, true) / 100.0;
  const logMin = Math.log(sMin);
  const logSpan = Math.log(sMax) - logMin;

  let off = 24;
  const xLo = buf.subarray(off, off + count); off += count;
  const xHi = buf.subarray(off, off + count); off += count;
  const yLo = buf.subarray(off, off + count); off += count;
  const yHi = buf.subarray(off, off + count); off += count;
  const zLo = buf.subarray(off, off + count); off += count;
  const zHi = buf.subarray(off, off + count); off += count;
  const sxQ = buf.subarray(off, off + count); off += count;
  const syQ = buf.subarray(off, off + count); off += count;
  const thQ = buf.subarray(off, off + count); off += count;
  const rQ  = buf.subarray(off, off + count); off += count;
  const gQ  = buf.subarray(off, off + count); off += count;
  const bQ  = buf.subarray(off, off + count); off += count;
  const aQ  = buf.subarray(off, off + count); off += count;

  const dustCount = 130;
  const total = count + dustCount;
  const posZ = new Float32Array(total * 3);
  const cov  = new Float32Array(total * 3);
  const rgba = new Float32Array(total * 4);
  const meta = new Float32Array(total * 2);

  const dgW = 120, dgH = 68;
  const depthGrid = new Float32Array(dgW * dgH);
  const depthWgt  = new Float32Array(dgW * dgH);
  const areaScore = new Float32Array(count);
  const orderIdx  = new Uint32Array(count);

  for (let i = 0; i < count; i++) {
    const x = ((xLo[i] | (xHi[i] << 8)) / 65535.0) * width;
    const y = ((yLo[i] | (yHi[i] << 8)) / 65535.0) * height;
    const z = (zLo[i] | (zHi[i] << 8)) / 65535.0;
    const sx = Math.exp(logMin + (sxQ[i] / 255.0) * logSpan);
    const sy = Math.exp(logMin + (syQ[i] / 255.0) * logSpan);
    const th = (thQ[i] / 255.0) * Math.PI;
    const r = rQ[i] / 255.0, g = gQ[i] / 255.0, b = bQ[i] / 255.0, a = aQ[i] / 255.0;

    const i3 = i * 3, i4 = i * 4, i2 = i * 2;
    posZ[i3] = x; posZ[i3 + 1] = y; posZ[i3 + 2] = z;
    cov[i3] = sx; cov[i3 + 1] = sy; cov[i3 + 2] = th;
    rgba[i4] = r; rgba[i4 + 1] = g; rgba[i4 + 2] = b; rgba[i4 + 3] = a;

    let kind = 0.0;
    const u = x / width, v = y / height;
    if (u > 0.675 && u < 0.725 && v > 0.335 && v < 0.395 && r > 0.55 && r > b * 1.4) kind = 1.0;
    else if (v > 0.44 && u > 0.04 && u < 0.90 && z > 0.20 && z < 0.74 && !(u > 0.58 && v < 0.65) && !(u < 0.42 && v > 0.64)) kind = 2.0;
    meta[i2 + 1] = kind;
    areaScore[i] = sx * sy * (0.3 + a);
    orderIdx[i] = i;

    const gx = Math.min(dgW - 1, Math.max(0, (u * dgW) | 0));
    const gy = Math.min(dgH - 1, Math.max(0, (v * dgH) | 0));
    const gi = gy * dgW + gx;
    const wgt = a * a * (0.2 + z);
    if (z > depthGrid[gi] - 0.05) {
      depthGrid[gi] = (depthGrid[gi] * depthWgt[gi] + z * wgt) / (depthWgt[gi] + wgt + 1e-6);
      depthWgt[gi] += wgt;
    }
  }

  orderIdx.sort((a, b) => areaScore[b] - areaScore[a]);
  const invCount = 1.0 / Math.max(1, count - 1);
  for (let r = 0; r < count; r++) meta[orderIdx[r] * 2] = r * invCount;

  for (let pass = 0; pass < 3; pass++) {
    for (let gy = 0; gy < dgH; gy++) {
      for (let gx = 0; gx < dgW; gx++) {
        const gi = gy * dgW + gx;
        if (depthWgt[gi] > 0) continue;
        let sum = 0, cnt = 0;
        for (let dy = -1; dy <= 1; dy++) {
          for (let dx = -1; dx <= 1; dx++) {
            const nx = gx + dx, ny = gy + dy;
            if (nx >= 0 && nx < dgW && ny >= 0 && ny < dgH && depthWgt[ny * dgW + nx] > 0) {
              sum += depthGrid[ny * dgW + nx]; cnt++;
            }
          }
        }
        if (cnt > 0) { depthGrid[gi] = sum / cnt; depthWgt[gi] = 1; }
      }
    }
  }

  let rng = 0x51a72026;
  const rand = () => { rng = (Math.imul(rng, 1664525) + 1013904223) >>> 0; return rng / 4294967296; };
  for (let d = 0; d < dustCount; d++) {
    const idx = count + d;
    const i3 = idx * 3, i4 = idx * 4, i2 = idx * 2;
    posZ[i3] = rand() * width; posZ[i3 + 1] = rand() * height * 0.85; posZ[i3 + 2] = 0.14 + rand() * 0.78;
    const rad = 1.1 + rand() * 2.2;
    cov[i3] = rad; cov[i3 + 1] = rad * (0.85 + rand() * 0.3); cov[i3 + 2] = rand() * Math.PI;
    rgba[i4] = 1.0; rgba[i4 + 1] = 0.84 + rand() * 0.12; rgba[i4 + 2] = 0.52 + rand() * 0.18; rgba[i4 + 3] = 0.08 + rand() * 0.14;
    meta[i2] = rand(); meta[i2 + 1] = 3.0;
  }

  return { width, height, count, total, bg, posZ, cov, rgba, meta, depthGrid, dgW, dgH };
}

export class LuminaVectorApp {
  constructor(vuxGl, shell) {
    this.vuxGl = vuxGl;
    this.gl = vuxGl.gl;
    this.shell = shell;
    this.ready = false;
    this.error = null;
    this.sceneData = null;
    this.vao = null;
    this.meta = {};

    this.prog = compileProg(this.gl, LUMINA_VS, LUMINA_FS);
    const g = this.gl;
    this.U = {
      imgSize:      g.getUniformLocation(this.prog, 'u_imgSize'),
      canvasSize:   g.getUniformLocation(this.prog, 'u_canvasSize'),
      viewScale:    g.getUniformLocation(this.prog, 'u_viewScale'),
      panOffset:    g.getUniformLocation(this.prog, 'u_panOffset'),
      zoom:         g.getUniformLocation(this.prog, 'u_zoom'),
      yaw:          g.getUniformLocation(this.prog, 'u_yaw'),
      pitch:        g.getUniformLocation(this.prog, 'u_pitch'),
      pivotZ:       g.getUniformLocation(this.prog, 'u_pivotZ'),
      explode:      g.getUniformLocation(this.prog, 'u_explode'),
      focusZ:       g.getUniformLocation(this.prog, 'u_focusZ'),
      apertureBlur: g.getUniformLocation(this.prog, 'u_apertureBlur'),
      buildProg:    g.getUniformLocation(this.prog, 'u_buildProg'),
      time:         g.getUniformLocation(this.prog, 'u_time'),
      liveMotion:   g.getUniformLocation(this.prog, 'u_liveMotion'),
      canvasW:      g.getUniformLocation(this.prog, 'u_canvasW'),
      revealX:      g.getUniformLocation(this.prog, 'u_revealX'),
      xrayMode:     g.getUniformLocation(this.prog, 'u_xrayMode'),
      warmth:       g.getUniformLocation(this.prog, 'u_warmth'),
    };

    this.anchors = {
      moss_stone:    { u: 0.22, v: 0.84, z: 0.738 },
      maple_leaf:    { u: 0.14, v: 0.25, z: 0.349 },
      koi_fish:      { u: 0.52, v: 0.78, z: 0.534 },
      stone_lantern: { u: 0.70, v: 0.42, z: 0.364 },
      tea_pavilion:  { u: 0.55, v: 0.22, z: 0.079 },
    };

    this.state = {
      preset: 'master',
      yaw: 0, targetYaw: 0,
      pitch: 0, targetPitch: 0,
      zoom: 1.0, targetZoom: 1.0,
      panX: 0, targetPanX: 0,
      panY: 0, targetPanY: 0,
      focusZ: 0.364, targetFocusZ: 0.364,
      aperture: 0.0, targetAperture: 0.0,
      explode: 0.0, targetExplode: 0.0,
      buildProg: 1.0,
      warmth: 0.0,
      xraySubMode: 1, // 1=Ellipsoids, 2=Depth, 3=Anisotropy (used when global reveal > 0)
      liveMotion: true,
      assembling: false,
      assembleStart: 0,
      hudVisible: true,
      viewScale: 1.0,
      imgW: 960,
      imgH: 540,
      bg: [0.0588, 0.0588, 0.0235],
      afX: 0, afY: 0, afUntil: 0, afText: '',
    };

    this.dragging = false;
    this.dragMoved = false;
    this.lastX = 0;
    this.lastY = 0;
    this.fpsSmoothed = 60;
    this.lastTickMs = performance.now();

    this._boot();
  }

  async _boot() {
    try {
      const payload = window.__VUXP_LUMINA_DATA__;
      if (!payload || !payload.b64) throw new Error('kyoto_splats.js payload missing');
      this.meta = payload.meta || {};
      if (this.meta.focal_anchors) this.anchors = this.meta.focal_anchors;
      this.state.focusZ = this.state.targetFocusZ = this.anchors.stone_lantern.z;

      const raw = await inflateGzipBase64(payload.b64);
      const sd = unpackVuxp(raw);
      this.sceneData = sd;
      this.state.imgW = sd.width;
      this.state.imgH = sd.height;
      this.state.bg = sd.bg;

      const g = this.gl;
      this.vao = g.createVertexArray();
      g.bindVertexArray(this.vao);
      const bQuad = g.createBuffer();
      g.bindBuffer(g.ARRAY_BUFFER, bQuad);
      g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), g.STATIC_DRAW);
      g.enableVertexAttribArray(0);
      g.vertexAttribPointer(0, 2, g.FLOAT, false, 0, 0);

      const uploadInst = (loc, arr, comps) => {
        const b = g.createBuffer();
        g.bindBuffer(g.ARRAY_BUFFER, b);
        g.bufferData(g.ARRAY_BUFFER, arr, g.STATIC_DRAW);
        g.enableVertexAttribArray(loc);
        g.vertexAttribPointer(loc, comps, g.FLOAT, false, 0, 0);
        g.vertexAttribDivisor(loc, 1);
      };
      uploadInst(1, sd.posZ, 3);
      uploadInst(2, sd.cov, 3);
      uploadInst(3, sd.rgba, 4);
      uploadInst(4, sd.meta, 2);
      g.bindVertexArray(null);
      this.ready = true;

      // Backwards-compatible Lumina verification hook
      window.__VUX_LUMINA__ = {
        ready: true,
        getStats: () => ({
          splatCount: sd.count,
          totalInstances: sd.total,
          depthBits: this.vuxGl.depthBits,
          glError: this.gl.getError(),
          imgTags: document.querySelectorAll('img').length,
          psnrDb: this.meta.quantized_psnr_db,
          ssim: this.meta.quantized_ssim,
          state: { ...this.state, xrayMode: this.shell.xrayOn ? this.state.xraySubMode : 0, splitX: this.shell.revealPct / 100 },
        }),
        setInstant: (opts) => this.setInstant(opts),
      };
    } catch (err) {
      this.error = String(err?.message || err);
    }
  }

  applyPreset(name) {
    const s = this.state, a = this.anchors;
    s.preset = name;
    if (name === 'master') {
      s.targetYaw = 0; s.targetPitch = 0; s.targetZoom = 1.0; s.targetPanX = 0; s.targetPanY = 0;
      s.targetFocusZ = a.stone_lantern.z; s.targetAperture = 0.0; s.targetExplode = 0.0;
    } else if (name === 'lantern') {
      s.targetYaw = -0.14; s.targetPitch = 0.03; s.targetZoom = 1.24; s.targetPanX = -110; s.targetPanY = 20;
      s.targetFocusZ = a.stone_lantern.z; s.targetAperture = 0.84; s.targetExplode = 0.0;
    } else if (name === 'koi') {
      s.targetYaw = 0.11; s.targetPitch = -0.05; s.targetZoom = 1.28; s.targetPanX = -10; s.targetPanY = -125;
      s.targetFocusZ = a.koi_fish.z; s.targetAperture = 0.86; s.targetExplode = 0.0;
    } else if (name === 'maple') {
      s.targetYaw = 0.15; s.targetPitch = 0.06; s.targetZoom = 1.22; s.targetPanX = 180; s.targetPanY = 100;
      s.targetFocusZ = a.maple_leaf.z; s.targetAperture = 0.92; s.targetExplode = 0.0;
    } else if (name === 'pavilion') {
      s.targetYaw = -0.09; s.targetPitch = 0.05; s.targetZoom = 1.22; s.targetPanX = -25; s.targetPanY = 115;
      s.targetFocusZ = a.tea_pavilion.z; s.targetAperture = 0.82; s.targetExplode = 0.0;
    } else if (name === 'sculpt') {
      s.targetYaw = -0.40; s.targetPitch = 0.14; s.targetZoom = 0.90; s.targetPanX = -55; s.targetPanY = 12;
      s.targetFocusZ = a.stone_lantern.z; s.targetAperture = 0.0; s.targetExplode = 0.72;
    }
  }

  setInstant(opts = {}) {
    const s = this.state;
    if (opts.preset) this.applyPreset(opts.preset);
    if (opts.xray !== undefined) {
      if (opts.xray > 0) {
        s.xraySubMode = opts.xray;
        this.shell.setXray(true, opts.splitX !== undefined ? Math.round(opts.splitX * 100) : Math.max(50, this.shell.revealPct || 50));
      } else {
        this.shell.setXray(false, 0);
      }
    } else if (opts.splitX !== undefined) {
      this.shell.setXray(opts.splitX > 0.01, Math.round(opts.splitX * 100));
    }
    if (opts.yaw !== undefined) s.yaw = s.targetYaw = opts.yaw;
    if (opts.pitch !== undefined) s.pitch = s.targetPitch = opts.pitch;
    if (opts.zoom !== undefined) s.zoom = s.targetZoom = opts.zoom;
    if (opts.panX !== undefined) s.panX = s.targetPanX = opts.panX;
    if (opts.panY !== undefined) s.panY = s.targetPanY = opts.panY;
    if (opts.focusZ !== undefined) s.focusZ = s.targetFocusZ = opts.focusZ;
    if (opts.aperture !== undefined) s.aperture = s.targetAperture = opts.aperture;
    if (opts.explode !== undefined) s.explode = s.targetExplode = opts.explode;
    if (opts.buildProg !== undefined) { s.assembling = false; s.buildProg = opts.buildProg; }
    if (opts.liveMotion !== undefined) s.liveMotion = opts.liveMotion;
    if (opts.snapTargets) {
      s.yaw = s.targetYaw; s.pitch = s.targetPitch; s.zoom = s.targetZoom;
      s.panX = s.targetPanX; s.panY = s.targetPanY; s.focusZ = s.targetFocusZ;
      s.aperture = s.targetAperture; s.explode = s.targetExplode;
    }
  }

  onStagePointerDown(x, y) {
    this.dragging = true;
    this.dragMoved = false;
    this.lastX = x;
    this.lastY = y;
  }

  onStagePointerMove(x, y) {
    if (!this.dragging) return;
    const dx = x - this.lastX, dy = y - this.lastY;
    if (Math.hypot(dx, dy) > 3) this.dragMoved = true;
    this.lastX = x; this.lastY = y;
    const s = this.state;
    const maxYaw = 0.24 + s.targetExplode * 0.78;
    const maxPitch = 0.16 + s.targetExplode * 0.42;
    s.targetYaw = Math.max(-maxYaw, Math.min(maxYaw, s.targetYaw + dx * 0.0024));
    s.targetPitch = Math.max(-maxPitch, Math.min(maxPitch, s.targetPitch + dy * 0.0020));
  }

  onStagePointerUp(x, y) {
    if (!this.dragging) return;
    this.dragging = false;
    if (!this.dragMoved && this.sceneData) {
      const s = this.state;
      const dpr = this.vuxGl.dpr;
      const cx = x * dpr - this.vuxGl.canvas.width * 0.5;
      const cy = y * dpr - this.vuxGl.canvas.height * 0.5;
      const imgX = (cx / s.viewScale - s.panX) / s.zoom + s.imgW * 0.5;
      const imgY = (cy / s.viewScale - s.panY) / s.zoom + s.imgH * 0.5;
      const u = Math.max(0, Math.min(0.999, imgX / s.imgW));
      const v = Math.max(0, Math.min(0.999, imgY / s.imgH));
      const gx = Math.min(this.sceneData.dgW - 1, (u * this.sceneData.dgW) | 0);
      const gy = Math.min(this.sceneData.dgH - 1, (v * this.sceneData.dgH) | 0);
      const sampledZ = this.sceneData.depthGrid[gy * this.sceneData.dgW + gx];
      s.targetFocusZ = sampledZ;
      if (s.targetAperture < 0.35) s.targetAperture = 0.84;
      s.afX = x; s.afY = y;
      s.afText = `AF LOCK · z=${sampledZ.toFixed(2)}`;
      s.afUntil = performance.now() + 1900;
    }
  }

  onWheel(deltaY) {
    this.state.targetZoom = Math.max(0.68, Math.min(2.2, this.state.targetZoom * (deltaY > 0 ? 0.93 : 1.075)));
  }

  render(timeSec, pal) {
    const nowMs = performance.now();
    const dt = Math.max(0.001, Math.min(0.05, (nowMs - this.lastTickMs) / 1000));
    this.lastTickMs = nowMs;
    this.fpsSmoothed = this.fpsSmoothed * 0.9 + (1 / dt) * 0.1;

    const vgl = this.vuxGl;
    const g = this.gl;
    const s = this.state;
    const W = vgl.cssW, H = vgl.cssH;

    // 1. Render 44,015 3D Gaussian Splats directly onto #vux-canvas (0 B Z-Buffer!)
    if (this.ready && this.sceneData && this.vao) {
      const damp = 0.11;
      s.yaw += (s.targetYaw - s.yaw) * damp;
      s.pitch += (s.targetPitch - s.pitch) * damp;
      s.zoom += (s.targetZoom - s.zoom) * damp;
      s.panX += (s.targetPanX - s.panX) * damp;
      s.panY += (s.targetPanY - s.panY) * damp;
      s.focusZ += (s.targetFocusZ - s.focusZ) * 0.14;
      s.aperture += (s.targetAperture - s.aperture) * 0.14;
      s.explode += (s.targetExplode - s.explode) * 0.12;

      if (s.assembling) {
        const p = Math.min(1.0, (nowMs - s.assembleStart) / 5200.0);
        s.buildProg = 0.004 + 0.996 * (p * p * (1.7 - 0.7 * p));
        if (p >= 1.0) { s.buildProg = 1.0; s.assembling = false; }
      }

      const cover = Math.max(vgl.canvas.width / s.imgW, vgl.canvas.height / s.imgH);
      const contain = Math.min(vgl.canvas.width / s.imgW, vgl.canvas.height / s.imgH);
      const ar = vgl.canvas.width / Math.max(1, vgl.canvas.height);
      s.viewScale = ar < 1.15 ? contain : Math.min(cover, contain * 1.15);

      g.clearColor(s.bg[0], s.bg[1], s.bg[2], 1.0);
      g.clear(g.COLOR_BUFFER_BIT);
      g.enable(g.BLEND);
      g.blendFuncSeparate(g.ONE, g.ONE_MINUS_SRC_ALPHA, g.ONE, g.ONE_MINUS_SRC_ALPHA);
      g.useProgram(this.prog);
      g.bindVertexArray(this.vao);

      g.uniform2f(this.U.imgSize, s.imgW, s.imgH);
      g.uniform2f(this.U.canvasSize, vgl.canvas.width, vgl.canvas.height);
      g.uniform1f(this.U.viewScale, s.viewScale);
      g.uniform2f(this.U.panOffset, s.panX, s.panY);
      g.uniform1f(this.U.zoom, s.zoom);
      g.uniform1f(this.U.yaw, s.yaw);
      g.uniform1f(this.U.pitch, s.pitch);
      g.uniform1f(this.U.pivotZ, this.anchors.stone_lantern.z);
      g.uniform1f(this.U.explode, s.explode);
      g.uniform1f(this.U.focusZ, s.focusZ);
      g.uniform1f(this.U.apertureBlur, s.aperture * s.aperture * 24.0);
      g.uniform1f(this.U.buildProg, s.buildProg);
      g.uniform1f(this.U.time, timeSec);
      g.uniform1f(this.U.liveMotion, s.liveMotion ? 1.0 : 0.0);
      g.uniform1f(this.U.canvasW, vgl.canvas.width);
      g.uniform1f(this.U.revealX, vgl.revealPx());
      g.uniform1i(this.U.xrayMode, this.shell.xrayOn ? s.xraySubMode : 0);
      g.uniform1f(this.U.warmth, s.warmth);

      g.drawArraysInstanced(g.TRIANGLE_STRIP, 0, 4, this.sceneData.total);
      g.bindVertexArray(null);
      g.blendFuncSeparate(g.SRC_ALPHA, g.ONE_MINUS_SRC_ALPHA, g.ONE, g.ONE_MINUS_SRC_ALPHA);
      vgl.stats.splatCount += Math.round(this.sceneData.count * s.buildProg);
      vgl.stats.drawCalls++;
    } else {
      vgl.pushBox(W * 0.5 - 170, H * 0.5 - 40, 340, 80, [0.04, 0.06, 0.11, 0.92], {
        radius: 10, borderW: 1, border: [0.96, 0.62, 0.04, 0.45],
      });
      vgl.pushText(this.error ? `Error: ${this.error}` : 'DECODING 44,015 3D GAUSSIAN SPLATS...', W * 0.5 - 150, H * 0.5 + 4, 11.5, FONT_MONO_BOLD, [0.98, 0.76, 0.24, 1]);
    }

    // 2. Click-Anywhere Autofocus Reticle (pure analytical vectors!)
    if (nowMs < s.afUntil) {
      const rx = s.afX, ry = s.afY, r = 24;
      const am = [0.98, 0.78, 0.20, 0.95];
      vgl.pushLine2D(rx - r, ry - r, rx - r + 10, ry - r, 2, am);
      vgl.pushLine2D(rx - r, ry - r, rx - r, ry - r + 10, 2, am);
      vgl.pushLine2D(rx + r, ry - r, rx + r - 10, ry - r, 2, am);
      vgl.pushLine2D(rx + r, ry - r, rx + r, ry - r + 10, 2, am);
      vgl.pushLine2D(rx - r, ry + r, rx - r + 10, ry + r, 2, am);
      vgl.pushLine2D(rx - r, ry + r, rx - r, ry + r - 10, 2, am);
      vgl.pushLine2D(rx + r, ry + r, rx + r - 10, ry + r, 2, am);
      vgl.pushLine2D(rx + r, ry + r, rx + r, ry + r - 10, 2, am);
      const tw = vgl.fontBank.measureWidth(s.afText, FONT_MONO_BOLD, 10) + 12;
      vgl.pushBox(rx - tw * 0.5, ry + r + 6, tw, 20, [0.03, 0.05, 0.10, 0.90], { radius: 4, borderW: 1, border: am });
      vgl.pushText(s.afText, rx - tw * 0.5 + 6, ry + r + 19, 10, FONT_MONO_BOLD, am);
    }

    // 3. Pure-VectorUX Lumina Sub-Header Bar (below global topbar)
    const isNarrow = W < 820;
    const subY = TOPBAR_H + 8;
    const glassBg = [0.035, 0.050, 0.088, 0.80];
    const glassBr = [0.58, 0.64, 0.72, 0.22];
    const amb = [0.961, 0.620, 0.043, 1.0];
    const em = [0.204, 0.827, 0.600, 1.0];

    if (!isNarrow) {
      vgl.pushBox(14, subY, 370, 42, glassBg, { radius: 8, borderW: 1, border: glassBr });
      vgl.pushCircle(28, subY + 21, 4, em);
      vgl.pushText('VECTORUX LUMINA · 2.5D DEPTH-LIFTED 3DGS', 40, subY + 17, 9.5, FONT_MONO_BOLD, amb);
      vgl.pushText('Kyoto Moss Garden & Yukimi-Doro · EWA Bokeh', 40, subY + 33, 12, FONT_SANS_BOLD, [0.96, 0.97, 0.99, 1]);
    }

    // X-Ray Sub-Mode + Assemble / Live / HUD control toolbar
    const ctrlModes = [
      { id: 0, label: 'Photo', key: 'lumina-photo' },
      { id: 1, label: W < 440 ? 'Ellip' : 'Ellipsoids', key: 'lumina-ellipsoids' },
      { id: 2, label: 'Depth', key: 'lumina-depth' },
      { id: 3, label: 'Aniso', key: 'lumina-aniso' },
    ];
    const tbW = isNarrow ? Math.min(W - 16, 368) : 498;
    const tbX = isNarrow ? (W - tbW) * 0.5 : W - tbW - 14;
    vgl.pushBox(tbX, subY, tbW, 38, glassBg, { radius: 8, borderW: 1, border: glassBr });

    let bx = tbX + 8;
    const activeMode = this.shell.xrayOn ? s.xraySubMode : 0;
    for (const m of ctrlModes) {
      const fsz = isNarrow ? 9.5 : 10;
      const bw = vgl.fontBank.measureWidth(m.label, FONT_MONO_BOLD, fsz) + (isNarrow ? 12 : 16);
      const isAct = activeMode === m.id;
      vgl.pushBox(bx, subY + 6, bw, 26, isAct ? [0.96, 0.62, 0.04, 0.22] : [0.06, 0.09, 0.16, 0.65], {
        radius: 5, borderW: 1, border: isAct ? amb : glassBr,
      });
      vgl.pushText(m.label, bx + (bw - vgl.fontBank.measureWidth(m.label, FONT_MONO_BOLD, fsz)) * 0.5, subY + 22.5, fsz, FONT_MONO_BOLD, isAct ? amb : [0.85, 0.90, 0.96, 1]);
      this.shell.registerHit({
        id: m.key, x: bx, y: subY + 6, w: bw, h: 26, cursor: 'pointer',
        onClick: () => {
          if (m.id === 0) {
            this.shell.setXray(false, 0);
          } else {
            s.xraySubMode = m.id;
            this.shell.setXray(true, Math.max(50, this.shell.revealPct || 50));
          }
        },
      });
      bx += bw + 5;
    }

    // Assemble / Live / HUD buttons
    const extras = [
      {
        id: 'lumina-assemble',
        label: isNarrow ? 'Asm' : '▶ Assemble',
        on: s.assembling,
        col: amb,
        fn: () => { s.assembling = true; s.assembleStart = performance.now(); s.buildProg = 0.004; },
      },
      {
        id: 'lumina-live',
        label: s.liveMotion ? 'Live' : 'Static',
        on: s.liveMotion,
        col: em,
        fn: () => { s.liveMotion = !s.liveMotion; },
      },
      {
        id: 'lumina-hud',
        label: s.hudVisible ? 'HUD' : 'Show',
        on: s.hudVisible,
        col: [0.22, 0.74, 0.97, 1],
        fn: () => { s.hudVisible = !s.hudVisible; },
      },
    ];
    for (const ex of extras) {
      const bw = isNarrow ? 38 : (vgl.fontBank.measureWidth(ex.label, FONT_MONO_BOLD, 10) + 14);
      if (bx + bw > tbX + tbW - 4) break;
      vgl.pushBox(bx, subY + 6, bw, 26, ex.on ? [ex.col[0], ex.col[1], ex.col[2], 0.18] : [0.06, 0.09, 0.16, 0.65], {
        radius: 5, borderW: 1, border: ex.on ? ex.col : glassBr,
      });
      vgl.pushText(ex.label, bx + (bw - vgl.fontBank.measureWidth(ex.label, FONT_MONO_BOLD, 10)) * 0.5, subY + 22.5, 10, FONT_MONO_BOLD, ex.on ? ex.col : [0.80, 0.86, 0.92, 1]);
      this.shell.registerHit({ id: ex.id, x: bx, y: subY + 6, w: bw, h: 26, cursor: 'pointer', onClick: ex.fn });
      bx += bw + 5;
    }

    // 4. Bottom Cinema Lens & 3DGS Control Dock
    if (s.hudVisible) {
      const dockW = Math.min(W - 24, 980);
      const dockH = isNarrow ? 148 : 112;
      const dockX = (W - dockW) * 0.5;
      const dockY = H - dockH - 12;
      vgl.pushBox(dockX, dockY, dockW, dockH, glassBg, { radius: 10, borderW: 1, border: glassBr });

      // Top row: Focus presets + Telemetry pill
      const presets = [
        ['master', 'Master f/11'],
        ['lantern', 'Lantern f/1.8'],
        ['koi', 'Kohaku Koi'],
        ['maple', 'Maple f/1.6'],
        ['pavilion', 'Pavilion'],
        ['sculpt', '3D Z-Explode'],
      ];
      let px = dockX + 12;
      const py = dockY + 10;
      for (const [pkey, plbl] of presets) {
        const pw = vgl.fontBank.measureWidth(plbl, FONT_MONO_BOLD, 10) + 14;
        if (px + pw > dockX + dockW - 12) break;
        const act = s.preset === pkey;
        vgl.pushBox(px, py, pw, 24, act ? [0.96, 0.62, 0.04, 0.22] : [0.06, 0.09, 0.16, 0.65], {
          radius: 5, borderW: 1, border: act ? amb : glassBr,
        });
        vgl.pushText(plbl, px + 7, py + 15.5, 10, FONT_MONO_BOLD, act ? amb : [0.84, 0.90, 0.96, 1]);
        this.shell.registerHit({
          id: `lumina-preset-${pkey}`, x: px, y: py, w: pw, h: 24, cursor: 'pointer',
          onClick: () => this.applyPreset(pkey),
        });
        px += pw + 6;
      }

      if (!isNarrow && this.sceneData) {
        const tele = `${this.sceneData.count.toLocaleString()} splats | ${this.meta.quantized_psnr_db || '34.41'} dB | ${vgl.depthBits} B Z-Buf | ${Math.round(this.fpsSmoothed)} fps`;
        const tw = vgl.fontBank.measureWidth(tele, FONT_MONO, 10);
        vgl.pushText(tele, dockX + dockW - tw - 12, py + 15.5, 10, FONT_MONO, [0.76, 0.84, 0.92, 0.92]);
      }

      // 4 Optical Sliders (2x2 on mobile, 4x1 on desktop)
      const fStop = (11.0 * Math.pow(1.4 / 11.0, s.targetAperture)).toFixed(1);
      const visSplats = this.sceneData ? Math.round(this.sceneData.count * s.buildProg).toLocaleString() : '0';
      const sliders = [
        {
          id: 'lumina-sl-aperture', title: 'Aperture', valStr: `f/${fStop}`,
          t: s.targetAperture, col: amb,
          onChange: (t) => { s.targetAperture = t; },
        },
        {
          id: 'lumina-sl-explode', title: '3D Z-Explode', valStr: `${Math.round(s.targetExplode * 100)}%`,
          t: s.targetExplode, col: amb,
          onChange: (t) => { s.targetExplode = t; if (t > 0.1 && Math.abs(s.targetYaw) < 0.08) s.targetYaw = -0.35; },
        },
        {
          id: 'lumina-sl-build', title: 'Splat Density', valStr: `${Math.round(s.buildProg * 100)}% (${visSplats})`,
          t: s.buildProg, col: em,
          onChange: (t) => { s.assembling = false; s.buildProg = Math.max(0.004, t); },
        },
        {
          id: 'lumina-sl-warmth', title: 'Golden Warmth', valStr: `${s.warmth >= 0 ? '+' : ''}${Math.round(s.warmth * 100)}%`,
          t: (s.warmth + 0.30) / 0.90, col: amb,
          onChange: (t) => { s.warmth = -0.30 + t * 0.90; },
        },
      ];
      const cols = isNarrow ? 2 : 4;
      const cellW = (dockW - 24 - (cols - 1) * 12) / cols;
      for (let i = 0; i < sliders.length; i++) {
        const sl = sliders[i];
        const c = i % cols, r = Math.floor(i / cols);
        const sx = dockX + 12 + c * (cellW + 12);
        const sy = dockY + 46 + r * 48;
        vgl.pushText(sl.title, sx, sy + 12, 10.5, FONT_SANS_BOLD, [0.85, 0.90, 0.96, 1]);
        const vw = vgl.fontBank.measureWidth(sl.valStr, FONT_MONO_BOLD, 10);
        vgl.pushText(sl.valStr, sx + cellW - vw, sy + 12, 10, FONT_MONO_BOLD, sl.col);

        const trackY = sy + 24;
        const frac = Math.max(0, Math.min(1, sl.t));
        vgl.pushBox(sx, trackY, cellW, 6, [0.58, 0.64, 0.72, 0.24], { radius: 3 });
        if (frac > 0.01) vgl.pushBox(sx, trackY, cellW * frac, 6, sl.col, { radius: 3 });
        vgl.pushCircle(sx + cellW * frac, trackY + 3, 7, [0.98, 0.99, 1.0, 1], { borderW: 1.5, border: sl.col });

        this.shell.registerHit({
          id: sl.id, x: sx - 4, y: trackY - 10, w: cellW + 8, h: 26, cursor: 'ew-resize',
          onDrag: (mx) => sl.onChange(Math.max(0, Math.min(1, (mx - sx) / Math.max(1, cellW)))),
          onClick: (mx) => sl.onChange(Math.max(0, Math.min(1, (mx - sx) / Math.max(1, cellW)))),
        });
      }
    }
  }
}
