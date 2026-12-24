// VectorUX Pure 0-Byte Z-Buffer WebGL2 6-World 3D Spatial Stage (Home /)
// Zero Three.js, zero hardware Z-buffer (painter-sorted!), zero CanvasTexture/bitmap-glyph-blit/raster-blit!
// Renders World 01 Fresnel TorusKnot + Voxels, World 02 7-Target 2DGS Splat Monolith Ring,
// and World 03 17-Crate Fresnel Constellation with analytical Slug 3D vector labels!

import { FONT_MONO, FONT_MONO_BOLD } from './vux-fonts.js';

export const SHADER_PRESETS = [
  { name: 'Shader: Fresnel SDF', kind: 1 },
  { name: 'Shader: Holo Iso-Field', kind: 2 },
  { name: 'Shader: Thermal Spec', kind: 3 },
];

export const HW_TARGETS = [
  { id: 'atari',   label: 'Atari 520ST',  spec: '8 MHz MC68000 · 512 KiB ST-RAM · 0 B Z-Buf', plate: 'atari_splash_solid',          cls: 'CLASS 1A // BARE-METAL MC68000',             title: 'Atari 520STfm — Shadow Dojo OS v2.5.0 (8 MHz 68000)', desc: 'Original copyright-free Shadow Dojo OS (SSP-68K v2.5.0) booting live in-browser via Web Hatari v2.6.1. Zero bitmap fonts, runtime vux-font glyph synthesis, Hannya crest vector art, global F6 Wireframe, and 0-byte Z-buffer 3D.', arith: 'Q16.16 / Q2.30 Integer', zbuf: '0 Bytes (Tier-2 BSP)', foot: '512 KiB ST-RAM · 720 KiB Floppy', proof: 'Live Web Hatari 2.6.1', link: 'atari/', color: [0.20, 0.83, 0.60] },
  { id: 'atari3d', label: 'Atari 3D',     spec: 'Q12 DDA Raycaster · SM124 1-Bit Mono',       plate: 'atari_maze3d_solid',          cls: 'CLASS 1A // 68000 Q12 DDA & BSP 3D',         title: 'Atari 520STfm — Dojo 3D Labyrinth & SM124 Mono',       desc: 'Walkable 3D Q12 integer DDA raycaster with minimap, interactive F7 3D BSP Showcase Hub, global F6 wireframe, and automatic 640×400 1-bit SM124 monochrome fallback — runnable live in /atari/.', arith: 'Pure Integer Q12 / Q16.16', zbuf: '0 Bytes (Exact Painter)', foot: '0 FPU Ops · 32 KB VRAM', proof: 'Live Web Hatari + 7 Splats', link: 'atari/', color: [0.22, 0.74, 0.97] },
  { id: 'flipper', label: 'Flipper Zero', spec: 'ARMv6-M 128×64 · 1,024 B VRAM · 0 FPU',      plate: 'flipper_wasm_maze',           cls: 'CLASS 1A // BARE-METAL ARMv6-M',             title: 'Flipper Zero — Live Q16.16 128×64 ST7567 Emulator',     desc: 'Real #![no_std] Rust Flipper Zero showcase compiled to zero-import WASM (45.7 KB) and native hardware .fap (63.8 KB): playable 3D raycast maze, 6 BSP 3D scenes, wireframe mode, and live 1,024-byte VRAM inspector.', arith: 'Pure Integer Q16.16 (0 float)', zbuf: '0 Bytes (Tier-2 BSP)', foot: '25,891 B Flash / 1,040 B SRAM', proof: 'Live WASM Emulator + .fap', link: 'flipper/', color: [0.96, 0.62, 0.04] },
  { id: 'lumina',  label: 'Lumina 3DGS',  spec: '44,015 3DGS Splats · 34.41 dB · 0 B Z-Buf', plate: 'lumina_photorealistic_3dgs', cls: 'CLASS 3 // 2.5D-LIFTED 3D GAUSSIAN SPLATS', title: 'VectorUX Lumina — 44,015 3DGS Optical Lens (/lumina/)', desc: 'Zero-CDN WebGL2 0-bit depth-buffer optical lens lifting a Kyoto garden plate into 44,015 oriented 3D Gaussians (488 KB VUXP, 0 textures, SSIM 0.9555) with interactive split-curtain ellipsoid X-Ray.', arith: 'EWA 3DGS -> GPU f32', zbuf: '0-Bit DEPTH_BITS (Sorted)', foot: '44,015 Splats · 488 KB VUXP', proof: 'Playwright E2E · 34.41 dB', link: 'lumina/', color: [0.22, 0.74, 0.97] },
  { id: 'html3d',  label: 'HTML5 -> 3D',  spec: '199 Web Specs · Zero Raster · 0 Inversions', plate: 'studio_09_cyber_crt_eurostile', cls: 'CLASS 3 // ZERO-RASTER HTML5 + SVG + MATHML', title: 'Live HTML5-to-3D Exploded BSP Stack',                 desc: 'Compiles 199 WHATWG HTML, SVG 2.0, and MathML Core specifications directly into analytical WebGL2 SDF and exploded 3D BSP layers with zero browser DOM widgets.', arith: 'det_f64 (100% x86==WASM)', zbuf: '0 Bytes (Exact Render-BSP)', foot: '199 Web Specs · 0 Raster', proof: 'Playwright E2E · PASS', link: 'examples/', color: [0.22, 0.74, 0.97] },
  { id: 'linux',   label: 'Linux OS',     spec: '/dev/fb0 · 0 Xorg/Wayland · 13.5 MB RSS',    plate: 'vbox_v2_multitask',           cls: 'CLASS 1B // BARE-METAL LINUX /dev/fb0',      title: 'VectorUX OS 2.1 — Bare-Metal Linux Desktop',            desc: 'Boots directly into Linux /dev/fb0 with 0 Xorg, 0 Wayland, 0 GTK/Qt, and 0 FreeType packages — 8 native pure-vector apps, HTML5 browser, diff-blit compositor, and F2 X-Ray.', arith: 'det_f64 Analytical SDF', zbuf: '0 Bytes (Window Painter)', foot: '13.5 MB RSS · 0% Idle CPU', proof: 'VirtualBox 7.2.8 Verified', link: 'examples/#linux', color: [0.20, 0.83, 0.60] },
  { id: 'openxr',  label: 'OpenXR VR',    spec: 'Spatial XR · 13 Hardware Profiles',          plate: 'openxr_vr_sim',               cls: 'CLASS 3 // SPATIAL XR & 13-HW SIMULATOR',    title: 'OpenXR Spatial VR & Multi-Hardware Simulator',          desc: 'Deterministic multi-hardware simulator proving identical VectorUX layouts across Flipper Zero 1-bit LCD, Braille TTY, Linux /dev/fb0, WebGL2, and OpenXR spatial viewports.', arith: 'det_f64 + Spatial Shaders', zbuf: '0 B BSP Layer Stack', foot: '13 Hardware Profiles', proof: 'Verified Hardware Matrix', link: 'examples/#xr', color: [0.96, 0.62, 0.04] },
];

export const CONSTELLATION_CRATES = [
  { id: 'vux-math',    api: 'api/vux_math/index.html',    stratum: 0, pos: [0, -1.6, 0],     color: [0.22, 0.74, 0.97], deps: [], role: 'Q16.16/Q2.30 integer + pure-Rust det_f64, SDFs, EWA/2DGS splats, OKLCH, SHA-256.' },
  { id: 'vux-font',    api: 'api/vux_font/index.html',    stratum: 1, pos: [-2.5, 0.0, 1.1], color: [0.20, 0.83, 0.60], deps: ['vux-math'], role: '486-glyph Dual-Mode analytical vector font (6,088 B stroke ROM + quadratic Beziers, BiDi).' },
  { id: 'vux-bsp',     api: 'api/vux_bsp/index.html',     stratum: 1, pos: [0.0, 0.0, 2.2],  color: [0.20, 0.83, 0.60], deps: ['vux-math'], role: 'Two-Tier N-D VUXB BFOS codec, .vuxs spatial splat tree, Stiefel Pade(13) & 0 B Render-BSP.' },
  { id: 'vux-html',    api: 'api/vux_html/index.html',    stratum: 1, pos: [2.5, 0.0, 1.1],  color: [0.20, 0.83, 0.60], deps: ['vux-math', 'vux-font', 'vux-bsp'], role: '199-spec zero-raster WHATWG HTML + SVG 2.0 + MathML Core compiler & 87 HCI patterns.' },
  { id: 'vux-render',  api: 'api/vux_render/index.html',  stratum: 1, pos: [1.7, 0.0, -1.9], color: [0.20, 0.83, 0.60], deps: ['vux-math', 'vux-font', 'vux-bsp', 'vux-html'], role: '7 Zero-Z backends (WebGL2 SDF, RGB, 1-Bit Mono, Braille TTY, SVG, HPGL-2, Canvas2D) & Screen SoR.' },
  { id: 'vux-dsl',     api: 'api/vux_dsl/index.html',     stratum: 1, pos: [-1.7, 0.0, -1.9],color: [0.20, 0.83, 0.60], deps: ['vux-math', 'vux-font', 'vux-render'], role: 'Zero-unsafe VUX-DSL lexer, parser, compiler, fuel-bounded bytecode VM, NavFSM & IDE.' },
  { id: 'vux-runtime', api: 'api/vux_runtime/index.html', stratum: 2, pos: [-2.5, 1.65, 0.7],color: [0.96, 0.62, 0.04], deps: ['vux-math', 'vux-bsp', 'vux-render'], role: 'Native GPU UI runtime (Taffy, Parley, Vello, AccessKit & 4-pass 0 B Z-buf wgpu 30 splats).' },
  { id: 'vux-splat',   api: 'api/vux_splat/index.html',   stratum: 2, pos: [0.0, 2.2, 1.8],  color: [0.22, 0.74, 0.97], deps: ['vux-math', 'vux-bsp'], role: 'Clean-room .ply/.spz/.glb/gzip codecs & 2DGS analytical image fitter (0 external deps).' },
  { id: 'vux-genui',     api: 'api/vux_genui/index.html',     stratum: 2, pos: [2.5, 1.45, 0.7],  color: [0.96, 0.62, 0.04], deps: ['vux-runtime'], role: 'A2UI v1.0 (SplatView + INV-SPLAT-01..04), AG-UI streaming, MCP Apps & Verification Gate.' },
  { id: 'vux-semantic',  api: 'api/vux_semantic/index.html',  stratum: 3, pos: [0.0, 2.35, 0.0],  color: [0.20, 0.83, 0.60], deps: ['vux-math', 'vux-bsp', 'vux-runtime'], role: 'Domain-agnostic 8/12-col grids, WizardFsm, CameraBasis, SpatialGraph, K-P-4 cinematics & gates (0 ext deps).' },
  { id: 'vux-web',       api: 'api/vux_web/index.html',       stratum: 3, pos: [-2.1, 2.75, 1.3], color: [0.22, 0.74, 0.97], deps: ['vux-semantic', 'vux-runtime'], role: 'Domain 1 Web Replacement: Bootstrap-parity 8-col grid + subgrids, wizard forms & focus traps.' },
  { id: 'vux-viz3d',     api: 'api/vux_viz3d/index.html',     stratum: 3, pos: [2.1, 2.75, 1.3],  color: [0.22, 0.74, 0.97], deps: ['vux-semantic', 'vux-bsp', 'vux-runtime'], role: 'Domain 2 3D Viz: math surfaces, 50k VUXB+Stiefel big data + SplatViewport, live 3D telemetry.' },
  { id: 'vux-present3d',   api: 'api/vux_present3d/index.html',   stratum: 3, pos: [0.0, 2.95, -1.7], color: [0.96, 0.62, 0.04], deps: ['vux-semantic', 'vux-html', 'vux-runtime'], role: 'Domain 3 Sequenced 3D Presentations: diegetic 3D slides, live 3D/widget embeds & JSON persistence.' },
  { id: 'vux-studio-core', api: 'api/vux_studio_core/index.html', stratum: 3, pos: [0.0, 3.25, 1.85], color: [0.20, 0.83, 0.60], deps: ['vux-genui', 'vux-web', 'vux-viz3d', 'vux-present3d', 'vux-render'], role: 'VUX-Studio multi-domain bridge: GenUI inspector + repair loop, 5-target exporter, 13-HW matrix & R-09 sanitizer.' },
  { id: 'vux-platform',    api: 'api/vux_platform/index.html',    stratum: 3, pos: [0.0, 3.35, -2.0], color: [0.22, 0.74, 0.97], deps: ['vux-math', 'vux-splat', 'vux-render', 'vux-dsl', 'vux-studio-core'], role: 'Local & SaaS Platform daemon: .vuxproj/ hash-chained WAL, .vuxbundle codec, hardened HTTP/1.1 & CSWSH WebSocket relay.' },
  { id: 'vux-cli',       api: 'api/vux/index.html',           stratum: 2, pos: [-1.4, 1.45, -1.7],color: [0.96, 0.62, 0.04], deps: ['vux-render', 'vux-dsl', 'vux-bsp', 'vux-splat', 'vux-web', 'vux-viz3d', 'vux-present3d'], role: 'Unified vux CLI (10 commands incl. demo & splat), LSP 3.17 server, hardware simulator & dev server.' },
  { id: 'vux-desktop',   api: 'api/vux_desktop/index.html',   stratum: 2, pos: [1.4, 1.45, -1.7], color: [0.96, 0.62, 0.04], deps: ['vux-render', 'vux-html', 'vux-font'], role: 'Native desktop & bare-metal Linux /dev/fb0 pure-vector OS compositor with 8 built-in apps.' },
];

// Compact 4x4 Column-Major Matrix Math
function mat4Mul(a, b) {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    }
  }
  return o;
}

function mat4Persp(fovRad, aspect, near, far) {
  const f = 1.0 / Math.tan(fovRad * 0.5);
  const nf = 1.0 / (near - far);
  return new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ]);
}

function mat4LookAt(eye, target, up) {
  let zx = eye[0] - target[0], zy = eye[1] - target[1], zz = eye[2] - target[2];
  let zl = Math.hypot(zx, zy, zz) || 1;
  zx /= zl; zy /= zl; zz /= zl;
  let xx = up[1] * zz - up[2] * zy;
  let xy = up[2] * zx - up[0] * zz;
  let xz = up[0] * zy - up[1] * zx;
  let xl = Math.hypot(xx, xy, xz) || 1;
  xx /= xl; xy /= xl; xz /= xl;
  const yx = zy * xz - zz * xy;
  const yy = zz * xx - zx * xz;
  const yz = zx * xy - zy * xx;
  return new Float32Array([
    xx, yx, zx, 0,
    xy, yy, zy, 0,
    xz, yz, zz, 0,
    -(xx * eye[0] + xy * eye[1] + xz * eye[2]),
    -(yx * eye[0] + yy * eye[1] + yz * eye[2]),
    -(zx * eye[0] + zy * eye[1] + zz * eye[2]),
    1,
  ]);
}

function mat4TR(tx, ty, tz, ry, rx = 0) {
  const cy = Math.cos(ry), sy = Math.sin(ry);
  const cx = Math.cos(rx), sx = Math.sin(rx);
  return new Float32Array([
    cy, sy * sx, sy * cx, 0,
    0, cx, -sx, 0,
    -sy, cy * sx, cy * cx, 0,
    tx, ty, tz, 1,
  ]);
}

function projectPoint(mvp, p, cssW, cssH) {
  const x = mvp[0] * p[0] + mvp[4] * p[1] + mvp[8] * p[2] + mvp[12];
  const y = mvp[1] * p[0] + mvp[5] * p[1] + mvp[9] * p[2] + mvp[13];
  const z = mvp[2] * p[0] + mvp[6] * p[1] + mvp[10] * p[2] + mvp[14];
  const w = mvp[3] * p[0] + mvp[7] * p[1] + mvp[11] * p[2] + mvp[15];
  if (w <= 0.05) return null;
  return [(x / w * 0.5 + 0.5) * cssW, (0.5 - y / w * 0.5) * cssH, z / w, w];
}

// Analytical (2,3) Torus Knot Parametric Mesh Generator
function buildTorusKnot(p = 2, q = 3, R = 2.05, r = 0.54, segU = 72, segV = 14) {
  function knotPos(u) {
    const cu = Math.cos(u), su = Math.sin(u);
    const qu = (q / p) * u;
    const cs = Math.cos(qu);
    const rr = R * (0.52 + 0.48 * cs) + 1.05;
    return [rr * cu, rr * su, -R * 0.45 * Math.sin(qu)];
  }
  const verts = [];
  const norms = [];
  for (let i = 0; i <= segU; i++) {
    const u = (i / segU) * Math.PI * 2 * p;
    const p0 = knotPos(u);
    const p1 = knotPos(u + 0.004);
    let tx = p1[0] - p0[0], ty = p1[1] - p0[1], tz = p1[2] - p0[2];
    const tl = Math.hypot(tx, ty, tz) || 1;
    tx /= tl; ty /= tl; tz /= tl;
    // Binormal & normal via radial reference
    let bx = ty * p0[2] - tz * p0[1];
    let by = tz * p0[0] - tx * p0[2];
    let bz = tx * p0[1] - ty * p0[0];
    const bl = Math.hypot(bx, by, bz) || 1;
    bx /= bl; by /= bl; bz /= bl;
    const nx = by * tz - bz * ty;
    const ny = bz * tx - bx * tz;
    const nz = bx * ty - by * tx;

    for (let j = 0; j <= segV; j++) {
      const v = (j / segV) * Math.PI * 2;
      const cv = Math.cos(v), sv = Math.sin(v);
      const cx = nx * cv + bx * sv;
      const cy = ny * cv + by * sv;
      const cz = nz * cv + bz * sv;
      verts.push([p0[0] + cx * r, p0[1] + cy * r, p0[2] + cz * r]);
      norms.push([cx, cy, cz]);
    }
  }
  const tris = [];
  const stride = segV + 1;
  for (let i = 0; i < segU; i++) {
    for (let j = 0; j < segV; j++) {
      const a = i * stride + j;
      const b = (i + 1) * stride + j;
      const c = (i + 1) * stride + (j + 1);
      const d = i * stride + (j + 1);
      tris.push([verts[a], norms[a], verts[b], norms[b], verts[c], norms[c]]);
      tris.push([verts[a], norms[a], verts[c], norms[c], verts[d], norms[d]]);
    }
  }
  return tris;
}

// Analytical Octahedron / Box primitives for World 01 Voxels & World 03 Crates
function buildBoxTris(hx, hy, hz) {
  const faces = [
    [[0, 0, 1], [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]]],
    [[0, 0, -1], [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]]],
    [[1, 0, 0], [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]]],
    [[-1, 0, 0], [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]]],
    [[0, 1, 0], [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]]],
    [[0, -1, 0], [[-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]]],
  ];
  const tris = [];
  for (const [n, v] of faces) {
    tris.push([v[0], n, v[1], n, v[2], n]);
    tris.push([v[0], n, v[2], n, v[3], n]);
  }
  return tris;
}

function buildOctaTris(rad) {
  const p = [
    [0, rad, 0], [rad, 0, 0], [0, 0, rad], [-rad, 0, 0], [0, 0, -rad], [0, -rad, 0],
  ];
  const idx = [
    [0, 2, 1], [0, 3, 2], [0, 4, 3], [0, 1, 4],
    [5, 1, 2], [5, 2, 3], [5, 3, 4], [5, 4, 1],
  ];
  return idx.map(([a, b, c]) => {
    const u = [p[b][0] - p[a][0], p[b][1] - p[a][1], p[b][2] - p[a][2]];
    const v = [p[c][0] - p[a][0], p[c][1] - p[a][1], p[c][2] - p[a][2]];
    let nx = u[1] * v[2] - u[2] * v[1], ny = u[2] * v[0] - u[0] * v[2], nz = u[0] * v[1] - u[1] * v[0];
    const nl = Math.hypot(nx, ny, nz) || 1;
    const n = [nx / nl, ny / nl, nz / nl];
    return [p[a], n, p[b], n, p[c], n];
  });
}

export class Home3DStage {
  constructor(rootPrefix) {
    this.rootPrefix = rootPrefix || './';
    this.shaderIdx = 0;
    this.hwIdx = 0;
    this.hwAngle = 0;
    this.hwTargetAngle = 0;
    this.zoomMult = 1;
    this.exploded = false;
    this.explodeMix = 0;
    this.activeCrate = 'vux-math';
    this.dragYaw = 0;
    this.dragPitch = 0;
    this.dragging = false;
    this.lastMx = 0;
    this.lastMy = 0;

    this.knotTris = buildTorusKnot(2, 3, 2.15, 0.56, 64, 14);
    this.voxelTris = buildBoxTris(0.21, 0.21, 0.21);
    this.octaTris = buildOctaTris(0.46);
    this.chassisTris = buildBoxTris(1.98, 1.26, 0.08);
    this.strataSlabTris = buildBoxTris(2.10, 0.032, 1.10);
    this.archNodeTris = buildBoxTris(0.36, 0.14, 0.24);
    this.planeTris = [
      [[-1, -1, 0], [0, 0, 1], [1, -1, 0], [0, 0, 1], [1, 1, 0], [0, 0, 1]],
      [[-1, -1, 0], [0, 0, 1], [1, 1, 0], [0, 0, 1], [-1, 1, 0], [0, 0, 1]],
    ];

    // Pre-allocated staging float buffer for sorted 3D triangles (0-byte Z-buffer painter!)
    this.triStaging = new Float32Array(24000 * 15);
    this.crateHitZones = [];
    this.hwHitZones = [];
    this._camY = 0;
  }

  cycleShader() {
    this.shaderIdx = (this.shaderIdx + 1) % SHADER_PRESETS.length;
    return SHADER_PRESETS[this.shaderIdx].name;
  }

  selectHw(idx) {
    const n = HW_TARGETS.length;
    this.hwIdx = ((idx % n) + n) % n;
    this.hwTargetAngle = -(this.hwIdx / n) * Math.PI * 2;
  }

  render(gl, timeSec, worldFloat, worldIdx, registerHit, onPickCrate, onPickHw) {
    const W = gl.cssW;
    const H = gl.cssH;
    const aspect = W / Math.max(1, H);
    const isNarrow = W < 820;

    // Smooth tweens
    this.hwAngle += (this.hwTargetAngle - this.hwAngle) * 0.12;
    this.explodeMix += ((this.exploded ? 1.0 : 0.0) - this.explodeMix) * 0.12;

    // Camera travels cleanly through World 01 -> World 06 locked directly to world anchors (-22 units/world!)
    const targetCamY = -worldFloat * 22.0;
    if (Math.abs(targetCamY - this._camY) > 16) this._camY = targetCamY;
    else this._camY += (targetCamY - this._camY) * 0.22;
    const camY = this._camY;

    const camZ = isNarrow ? 15.2 : 12.6;
    const eye = [
      Math.sin(this.dragYaw) * 1.8,
      camY + Math.sin(this.dragPitch) * 1.1,
      camZ,
    ];
    const target = [0, camY, 0];
    const proj = mat4Persp(46 * Math.PI / 180, aspect, 0.2, 160);
    const view = mat4LookAt(eye, target, [0, 1, 0]);
    const vp = mat4Mul(proj, view);

    const triList = [];
    const pushTransformed = (srcTris, ox, oy, oz, ry, rx, scale, col, kind, layerTag) => {
      const cy = Math.cos(ry), sy = Math.sin(ry);
      const cx = Math.cos(rx), sx = Math.sin(rx);
      const xformP = (p) => {
        const px = p[0] * scale, py = p[1] * scale, pz = p[2] * scale;
        const y1 = py * cx - pz * sx;
        const z1 = py * sx + pz * cx;
        const x2 = px * cy + z1 * sy;
        const z2 = -px * sy + z1 * cy;
        return [x2 + ox, y1 + oy, z2 + oz];
      };
      const xformN = (n) => {
        const y1 = n[1] * cx - n[2] * sx;
        const z1 = n[1] * sx + n[2] * cx;
        const x2 = n[0] * cy + z1 * sy;
        const z2 = -n[0] * sy + z1 * cy;
        return [x2, y1, z2];
      };
      for (let i = 0; i < srcTris.length; i++) {
        const t = srcTris[i];
        const a = xformP(t[0]);
        const b = xformP(t[2]);
        const c = xformP(t[4]);
        const na = xformN(t[1]);
        const nb = xformN(t[3]);
        const nc = xformN(t[5]);
        const mx = (a[0] + b[0] + c[0]) / 3 - eye[0];
        const my = (a[1] + b[1] + c[1]) / 3 - eye[1];
        const mz = (a[2] + b[2] + c[2]) / 3 - eye[2];
        const dist2 = mx * mx + my * my + mz * mz;
        triList.push({ a, b, c, na, nb, nc, col, kind, layerTag, dist2 });
      }
    };

    const stageX = isNarrow ? 0.6 : 3.0;
    const rightStageX = isNarrow ? 0.0 : 4.45;

    // WORLD 01: Analytical Fresnel TorusKnot + 3 Orbital Cyan Rings + Raster Voxel Phantom (y = 0)
    if (Math.abs(worldFloat - 0) < 0.85) {
      const fade = Math.max(0, Math.min(1, 1 - Math.abs(worldFloat) * 1.15));
      const zScale = 1.0 + Math.log10(Math.max(1, this.zoomMult)) * 0.24;
      const shKind = SHADER_PRESETS[this.shaderIdx].kind;
      pushTransformed(
        this.knotTris,
        stageX, 0.72, -0.35,
        timeSec * 0.36 + this.dragYaw,
        timeSec * 0.22 + this.dragPitch,
        zScale * (isNarrow ? 0.76 : 1.08),
        [0.22, 0.74, 0.97, 0.96 * fade],
        shKind,
        0.0,
      );
      for (let r = 0; r < 3; r++) {
        const rad = (3.55 + r * 0.62) * (isNarrow ? 0.72 : 1.0);
        const rxA = 0.55 * r + timeSec * 0.08 * (r + 1);
        const ryA = 0.40 * r + timeSec * 0.06;
        const cxR = Math.cos(rxA), sxR = Math.sin(rxA);
        const cyR = Math.cos(ryA), syR = Math.sin(ryA);
        const rPts = [];
        for (let s = 0; s <= 48; s++) {
          const th = (s / 48) * Math.PI * 2;
          const px = Math.cos(th) * rad;
          const py = Math.sin(th) * rad * 0.42;
          const pz = Math.sin(th * 2) * 0.55;
          const y1 = py * cxR - pz * sxR;
          const z1 = py * sxR + pz * cxR;
          const x2 = px * cyR + z1 * syR + stageX;
          const z2 = -px * syR + z1 * cyR - 0.35;
          const sp = projectPoint(vp, [x2, y1 + 0.72, z2], W, H);
          if (sp) rPts.push([sp[0], sp[1]]);
        }
        if (rPts.length > 4) gl.pushPolyline2D(rPts, 1.0, [0.22, 0.74, 0.97, 0.32 * fade], true);
      }
      const vSpread = 0.44 + Math.log10(Math.max(1, this.zoomMult)) * 0.14;
      for (let vx = -1; vx <= 1; vx++) {
        for (let vy = -1; vy <= 1; vy++) {
          for (let vz = -1; vz <= 1; vz++) {
            if (Math.abs(vx) + Math.abs(vy) + Math.abs(vz) <= 2) {
              pushTransformed(
                this.voxelTris,
                stageX + (isNarrow ? 1.7 : 2.65) + vx * vSpread,
                -1.85 + vy * vSpread,
                1.2 + vz * vSpread,
                timeSec * 0.45, timeSec * 0.3, 1.0,
                [0.96, 0.62, 0.04, 0.88 * fade],
                4, 1.0,
              );
            }
          }
        }
      }
    }

    // WORLD 02: 7-Target 3D Hardware Monolith Ring cleanly framed in RIGHT HALF (y = -22, ZERO text collision!)
    const w2Monoliths = [];
    if (Math.abs(worldFloat - 1) < 0.72) {
      const ringR = isNarrow ? 2.55 : 3.05;
      const w2X = isNarrow ? 0.0 : 4.55;
      const w2Y = -22.0 + (isNarrow ? 0.25 : 1.12);
      const w2Z = isNarrow ? -5.0 : -3.75;
      const monoScale = isNarrow ? 0.56 : 0.74;
      HW_TARGETS.forEach((hw, idx) => {
        const ang = (idx / HW_TARGETS.length) * Math.PI * 2 + this.hwAngle;
        const focusBoost = idx === this.hwIdx ? 0.52 : 0.0;
        const r = ringR + focusBoost;
        const hx = w2X + Math.sin(ang) * r;
        const hy = w2Y + (idx === this.hwIdx ? 0.22 : 0.0) + Math.sin(timeSec * 1.15 + idx) * 0.09;
        const hz = w2Z + Math.cos(ang) * r;
        const dx = hx - eye[0], dy = hy - eye[1], dz = hz - eye[2];
        const dist2 = dx * dx + dy * dy + dz * dz;
        w2Monoliths.push({ hw, idx, hx, hy, hz, ang, dist2, sc: monoScale * (idx === this.hwIdx ? 1.08 : 0.88) });
      });
      w2Monoliths.sort((a, b) => b.dist2 - a.dist2);
      for (const m of w2Monoliths) {
        pushTransformed(
          this.chassisTris, m.hx, m.hy, m.hz, m.ang, 0, m.sc,
          [0.04, 0.07, 0.13, 0.96], 4, m.idx === this.hwIdx ? 1.0 : 0.3,
        );
      }
    }

    // WORLD 03: 17-Crate Fresnel Polyhedra Constellation framed cleanly in RIGHT UPPER HALF (y = -44)
    const crateScreenPts = [];
    if (Math.abs(worldFloat - 2) < 0.76) {
      const w3X = isNarrow ? 0.0 : 4.45;
      const w3Y = -44.0 + (isNarrow ? 0.65 : 2.38);
      const w3Z = isNarrow ? -4.4 : -2.6;
      const cRad = isNarrow ? 0.56 : 0.62;
      const rotY = timeSec * 0.24 + this.dragYaw;
      const cy = Math.cos(rotY), sy = Math.sin(rotY);

      const posMap = new Map();
      for (const c of CONSTELLATION_CRATES) {
        const sx0 = c.pos[0] * cRad;
        const sy0 = (c.pos[1] + (c.stratum - 1) * this.explodeMix * 1.25) * cRad;
        const sz0 = c.pos[2] * cRad;
        const wx = w3X + (sx0 * cy + sz0 * sy);
        const wy = w3Y + sy0;
        const wz = w3Z + (-sx0 * sy + sz0 * cy);
        posMap.set(c.id, [wx, wy, wz]);
        const isAct = c.id === this.activeCrate;
        const sc = (c.stratum === 0 ? 1.05 : (c.stratum === 1 ? 0.82 : 0.72)) * (isAct ? 1.22 : 1.0);
        pushTransformed(
          this.octaTris, wx, wy, wz, timeSec * 0.8, timeSec * 0.5, sc,
          [c.color[0], c.color[1], c.color[2], isAct ? 0.98 : 0.78],
          4, isAct ? 1.5 : 0.2,
        );
        const sp = projectPoint(vp, [wx, wy + 0.52, wz], W, H);
        if (sp) crateScreenPts.push({ crate: c, sx: sp[0], sy: sp[1], isAct, world: [wx, wy, wz] });
      }
      this._cratePosMap = posMap;
      this._lastVp = vp;
    }

    // WORLD 04: 3D Layered Architectural Blueprint Stack (Tier-0 Core -> Runtime/Platform -> Anywhere Targets)
    // Framed cleanly in RIGHT UPPER HALF (y = -66) so it sits beside the World 04 headline above the Archify panel!
    const w4Overlay = [];
    if (Math.abs(worldFloat - 3) < 0.76) {
      const w4X = isNarrow ? 0.0 : 4.35;
      const w4Y = -66.0 + (isNarrow ? 1.15 : 2.28);
      const w4Z = isNarrow ? -4.2 : -2.55;
      const rotY = 0.36 + Math.sin(timeSec * 0.28) * 0.16 + this.dragYaw * 0.5;
      const tiltX = 0.28 + this.dragPitch * 0.35;
      const cy = Math.cos(rotY), sy = Math.sin(rotY);
      const cx = Math.cos(tiltX), sx = Math.sin(tiltX);
      const w4Pt = (lx, ly, lz) => {
        const y1 = ly * cx - lz * sx;
        const z1 = ly * sx + lz * cx;
        return [w4X + lx * cy + z1 * sy, w4Y + y1, w4Z - lx * sy + z1 * cy];
      };

      const strata = [
        {
          y: 0.92,
          label: 'TIER-0 // NO_STD CORE',
          slabCol: [0.06, 0.26, 0.34, 0.42],
          rimCol: [0.22, 0.80, 0.96, 0.85],
          nodes: [
            { x: -1.35, z: 0.0, col: [0.20, 0.83, 0.60, 0.95] },
            { x: -0.45, z: 0.0, col: [0.20, 0.83, 0.60, 0.95] },
            { x:  0.45, z: 0.0, col: [0.66, 0.58, 0.98, 0.95] },
            { x:  1.35, z: 0.0, col: [0.22, 0.78, 0.98, 0.95] },
          ],
        },
        {
          y: 0.0,
          label: 'RUNTIME // DSL & PLATFORM',
          slabCol: [0.06, 0.20, 0.30, 0.42],
          rimCol: [0.20, 0.83, 0.60, 0.82],
          nodes: [
            { x: -1.35, z: 0.0, col: [0.96, 0.68, 0.14, 0.95] },
            { x: -0.45, z: 0.0, col: [0.96, 0.36, 0.48, 0.95] },
            { x:  0.45, z: 0.0, col: [0.20, 0.83, 0.60, 0.95] },
            { x:  1.35, z: 0.0, col: [0.22, 0.78, 0.98, 0.95] },
          ],
        },
        {
          y: -0.92,
          label: 'ANYWHERE // 4 TARGET CLASSES',
          slabCol: [0.07, 0.16, 0.26, 0.44],
          rimCol: [0.96, 0.68, 0.14, 0.80],
          nodes: [
            { x: -1.35, z: 0.0, col: [0.64, 0.76, 0.86, 0.95] },
            { x: -0.45, z: 0.0, col: [0.22, 0.78, 0.98, 0.95] },
            { x:  0.45, z: 0.0, col: [0.96, 0.68, 0.14, 0.95] },
            { x:  1.35, z: 0.0, col: [0.96, 0.56, 0.22, 0.95] },
          ],
        },
      ];

      const sc4 = isNarrow ? 0.76 : 0.96;
      const tierNodeWorlds = [];
      for (let si = 0; si < strata.length; si++) {
        const st = strata[si];
        const center = w4Pt(0, st.y * sc4, 0);
        pushTransformed(this.strataSlabTris, center[0], center[1], center[2], rotY, tiltX, sc4, st.slabCol, 4, si * 0.4);
        const rowPts = [];
        for (const nd of st.nodes) {
          const wp = w4Pt(nd.x * sc4, (st.y + 0.16) * sc4, nd.z * sc4);
          pushTransformed(this.archNodeTris, wp[0], wp[1], wp[2], rotY, tiltX, sc4, nd.col, 4, 1.0);
          rowPts.push({ world: wp, col: nd.col });
        }
        tierNodeWorlds.push(rowPts);
        // Save rim corners + label anchor to draw crisply after 3D triangles!
        const hx = 2.10 * sc4, hz = 1.10 * sc4, ly = (st.y + 0.036) * sc4;
        w4Overlay.push({
          kind: 'stratum',
          label: st.label,
          rimCol: st.rimCol,
          corners: [w4Pt(-hx, ly, -hz), w4Pt(hx, ly, -hz), w4Pt(hx, ly, hz), w4Pt(-hx, ly, hz)],
          gridPairs: [
            [w4Pt(-hx, ly, 0), w4Pt(hx, ly, 0)],
            [w4Pt(-0.9 * sc4, ly, -hz), w4Pt(-0.9 * sc4, ly, hz)],
            [w4Pt(0.0, ly, -hz), w4Pt(0.0, ly, hz)],
            [w4Pt(0.9 * sc4, ly, -hz), w4Pt(0.9 * sc4, ly, hz)],
          ],
          labelPos: w4Pt(hx + 0.16 * sc4, ly + 0.04 * sc4, hz * 0.25),
        });
      }
      // Horizontal bus links within each stratum + vertical conduits between strata
      for (let si = 0; si < tierNodeWorlds.length; si++) {
        for (let ni = 0; ni < tierNodeWorlds[si].length - 1; ni++) {
          w4Overlay.push({
            kind: 'bus',
            a: tierNodeWorlds[si][ni].world,
            b: tierNodeWorlds[si][ni + 1].world,
            col: [0.22, 0.78, 0.98, 0.55],
            pulseCol: [0.20, 0.90, 0.68, 0.95],
            phase: si * 0.27 + ni * 0.19,
          });
        }
        if (si + 1 < tierNodeWorlds.length) {
          for (let ni = 0; ni < tierNodeWorlds[si].length; ni++) {
            w4Overlay.push({
              kind: 'bus',
              a: tierNodeWorlds[si][ni].world,
              b: tierNodeWorlds[si + 1][ni].world,
              col: [0.20, 0.83, 0.60, 0.48],
              pulseCol: [0.22, 0.84, 1.0, 0.96],
              phase: 0.15 + si * 0.31 + ni * 0.23,
            });
          }
        }
      }
    }

    // WORLD 05: Exact 0-Inversion 3-Level 3D BSP Spatial Vault + Live VUXB O(h) Query Tree (y = -88)
    // Mathematically disjoint splitting hyperplanes (H0 X -> H1L/H1R Y -> H2 Z) traversed in exact
    // back-to-front BSP order relative to eyeLocal (0 Z-buffer, 0 occlusion inversions, 0 seam glitches!).
    const w5BspTris = [];
    let w5Scene = null;
    if (Math.abs(worldFloat - 4) < 0.76) {
      const fade5 = Math.max(0, Math.min(1, 1.0 - Math.abs(worldFloat - 4) * 1.45));
      const w5X = isNarrow ? 0.0 : 4.05;
      const w5Y = -88.0 + (isNarrow ? 0.85 : 1.72);
      const w5Z = isNarrow ? -4.2 : -2.15;
      const S = isNarrow ? 1.24 : 1.54;
      const rotY = 0.56 + timeSec * 0.20 + this.dragYaw;
      const tiltX = 0.34 + this.dragPitch * 0.42;
      const cy = Math.cos(rotY), sy = Math.sin(rotY);
      const cx = Math.cos(tiltX), sx = Math.sin(tiltX);

      const w5Pt = (lx, ly, lz) => {
        const y1 = ly * cx - lz * sx;
        const z1 = ly * sx + lz * cx;
        return [w5X + lx * cy + z1 * sy, w5Y + y1, w5Z - lx * sy + z1 * cy];
      };
      const w5Norm = (nx, ny, nz) => {
        const y1 = ny * cx - nz * sx;
        const z1 = ny * sx + nz * cx;
        return [nx * cy + z1 * sy, y1, -nx * sy + z1 * cy];
      };

      // Exact inverse rigid transform (eye in vault local coordinates) for exact BSP side test!
      const dex = eye[0] - w5X, dey = eye[1] - w5Y, dez = eye[2] - w5Z;
      const ex1 = dex * cy - dez * sy;
      const ez1 = dex * sy + dez * cy;
      const eyeLocal = [ex1, dey * cx + ez1 * sx, -dey * sx + ez1 * cx];

      // Adaptive asymmetric 3-level BSP tree (7 strictly disjoint splitting hyperplanes -> 8 convex octants)
      const x0 = 0.08 * S;
      const yL = 0.16 * S;
      const yR = -0.20 * S;
      const zLL = -0.14 * S, zLU = 0.18 * S, zRL = 0.14 * S, zRU = -0.18 * S;

      const bspRoot = {
        id: 'H0', depth: 0, axis: 0, val: x0,
        bounds: [-S, S, -S, S, -S, S],
        left: {
          id: 'H1L', depth: 1, axis: 1, val: yL,
          bounds: [-S, x0, -S, S, -S, S],
          left: {
            id: 'H2_0', depth: 2, axis: 2, val: zLL,
            bounds: [-S, x0, -S, yL, -S, S],
            left:  { leaf: 0, path: [0, 0, 0], bounds: [-S, x0, -S, yL, -S, zLL] },
            right: { leaf: 1, path: [0, 0, 1], bounds: [-S, x0, -S, yL, zLL, S] },
          },
          right: {
            id: 'H2_1', depth: 2, axis: 2, val: zLU,
            bounds: [-S, x0, yL, S, -S, S],
            left:  { leaf: 2, path: [0, 1, 0], bounds: [-S, x0, yL, S, -S, zLU] },
            right: { leaf: 3, path: [0, 1, 1], bounds: [-S, x0, yL, S, zLU, S] },
          },
        },
        right: {
          id: 'H1R', depth: 1, axis: 1, val: yR,
          bounds: [x0, S, -S, S, -S, S],
          left: {
            id: 'H2_2', depth: 2, axis: 2, val: zRL,
            bounds: [x0, S, -S, yR, -S, S],
            left:  { leaf: 4, path: [1, 0, 0], bounds: [x0, S, -S, yR, -S, zRL] },
            right: { leaf: 5, path: [1, 0, 1], bounds: [x0, S, -S, yR, zRL, S] },
          },
          right: {
            id: 'H2_3', depth: 2, axis: 2, val: zRU,
            bounds: [x0, S, yR, S, -S, S],
            left:  { leaf: 6, path: [1, 1, 0], bounds: [x0, S, yR, S, -S, zRU] },
            right: { leaf: 7, path: [1, 1, 1], bounds: [x0, S, yR, S, zRU, S] },
          },
        },
      };

      const activeLeaf = Math.floor(timeSec / 3.2) % 8;
      const pulse = 0.5 + 0.5 * Math.sin(timeSec * 3.8);
      const planeDraws = [];
      let activeBounds = null;
      let activePath = [0, 0, 0];
      const leafDots = [];

      const pushLocalOcta = (outArr, lx, ly, lz, sc, col, kind, tag) => {
        const wp = w5Pt(lx, ly, lz);
        const ory = rotY + timeSec * 0.55;
        const orx = tiltX + timeSec * 0.35;
        const ocy = Math.cos(ory), osy = Math.sin(ory);
        const ocx = Math.cos(orx), osx = Math.sin(orx);
        const xp = (p) => {
          const px = p[0] * sc, py = p[1] * sc, pz = p[2] * sc;
          const y1 = py * ocx - pz * osx;
          const z1 = py * osx + pz * ocx;
          return [wp[0] + px * ocy + z1 * osy, wp[1] + y1, wp[2] - px * osy + z1 * ocy];
        };
        const xn = (n) => {
          const y1 = n[1] * ocx - n[2] * osx;
          const z1 = n[1] * osx + n[2] * ocx;
          return [n[0] * ocy + z1 * osy, y1, -n[0] * osy + z1 * ocy];
        };
        for (let i = 0; i < this.octaTris.length; i++) {
          const t = this.octaTris[i];
          const a = xp(t[0]), b = xp(t[2]), c = xp(t[4]);
          const na = xn(t[1]), nb = xn(t[3]), nc = xn(t[5]);
          const mx = (a[0] + b[0] + c[0]) / 3 - eye[0];
          const my = (a[1] + b[1] + c[1]) / 3 - eye[1];
          const mz = (a[2] + b[2] + c[2]) / 3 - eye[2];
          outArr.push({ a, b, c, na, nb, nc, col, kind, layerTag: tag, dist2: mx * mx + my * my + mz * mz });
        }
      };

      const buildPlaneQuad = (node) => {
        const [x0b, x1b, y0b, y1b, z0b, z1b] = node.bounds;
        let q;
        let nLocal;
        if (node.axis === 0) {
          q = [[node.val, y0b, z0b], [node.val, y1b, z0b], [node.val, y1b, z1b], [node.val, y0b, z1b]];
          nLocal = [1, 0, 0];
        } else if (node.axis === 1) {
          q = [[x0b, node.val, z0b], [x1b, node.val, z0b], [x1b, node.val, z1b], [x0b, node.val, z1b]];
          nLocal = [0, 1, 0];
        } else {
          q = [[x0b, y0b, node.val], [x1b, y0b, node.val], [x1b, y1b, node.val], [x0b, y1b, node.val]];
          nLocal = [0, 0, 1];
        }
        return { q, nLocal };
      };

      const depthStyles = [
        { fill: [0.16, 0.72, 0.98, 0.13 * fade5], rim: [0.22, 0.80, 0.99, 0.88 * fade5], grid: [0.22, 0.78, 0.98, 0.24 * fade5] }, // H0 Cyan
        { fill: [0.14, 0.82, 0.58, 0.12 * fade5], rim: [0.20, 0.86, 0.62, 0.82 * fade5], grid: [0.20, 0.84, 0.60, 0.22 * fade5] }, // H1 Emerald
        { fill: [0.96, 0.62, 0.08, 0.10 * fade5], rim: [0.98, 0.68, 0.14, 0.72 * fade5], grid: [0.96, 0.64, 0.10, 0.18 * fade5] }, // H2 Amber
      ];

      // Exact Back-to-Front Mathematical BSP Tree Traversal (0 Occlusion Inversions!)
      const traverseBsp = (node) => {
        if (node.leaf !== undefined) {
          const [bx0, bx1, by0, by1, bz0, bz1] = node.bounds;
          const isHit = node.leaf === activeLeaf;
          if (isHit) {
            activeBounds = node.bounds;
            activePath = node.path;
          }
          // Deterministic 3D faceted data cluster strictly inside this convex leaf octant
          const cxL = (bx0 + bx1) * 0.5, cyL = (by0 + by1) * 0.5, czL = (bz0 + bz1) * 0.5;
          const rx = (bx1 - bx0) * 0.26, ry = (by1 - by0) * 0.26, rz = (bz1 - bz0) * 0.26;
          const localTris = [];
          const offsets = [
            [0.0, 0.0, 0.0, isHit ? 0.36 : 0.20],
            [-0.85, 0.65, -0.55, isHit ? 0.22 : 0.13],
            [0.82, -0.58, 0.62, isHit ? 0.21 : 0.13],
            [0.45, 0.72, -0.78, isHit ? 0.19 : 0.12],
          ];
          const baseCol = isHit
            ? [0.20, 0.90, 0.66, (0.90 + 0.08 * pulse) * fade5]
            : [0.30, 0.56, 0.76, 0.44 * fade5];
          const accentCol = isHit
            ? [0.24, 0.84, 1.0, 0.95 * fade5]
            : [0.52, 0.64, 0.78, 0.36 * fade5];
          for (let oi = 0; oi < offsets.length; oi++) {
            const [ox, oy, oz, os] = offsets[oi];
            const px = cxL + ox * rx;
            const py = cyL + oy * ry;
            const pz = czL + oz * rz;
            pushLocalOcta(localTris, px, py, pz, os * (S / 1.72), oi === 0 ? baseCol : accentCol, isHit ? 1 : 4, isHit ? 1.0 : 0.2);
            if (isHit) leafDots.push(w5Pt(px, py, pz));
          }
          localTris.sort((a, b) => b.dist2 - a.dist2);
          for (let i = 0; i < localTris.length; i++) w5BspTris.push(localTris[i]);
          return;
        }

        const eyeOnRight = eyeLocal[node.axis] >= node.val;
        const farChild = eyeOnRight ? node.left : node.right;
        const nearChild = eyeOnRight ? node.right : node.left;

        traverseBsp(farChild);

        // Emit this exact splitting hyperplane between FAR and NEAR subtrees!
        const { q, nLocal } = buildPlaneQuad(node);
        const wq = q.map((p) => w5Pt(p[0], p[1], p[2]));
        const wn = w5Norm(nLocal[0], nLocal[1], nLocal[2]);
        const st = depthStyles[node.depth];
        const onQueryBranch = (node.depth === 0)
          || (node.depth === 1 && ((node.id === 'H1L' && activeLeaf < 4) || (node.id === 'H1R' && activeLeaf >= 4)))
          || (node.depth === 2 && Number(node.id.slice(3)) === Math.floor(activeLeaf / 2));
        const fillCol = onQueryBranch
          ? [st.fill[0], st.fill[1], st.fill[2], Math.min(0.24, st.fill[3] * 1.45)]
          : st.fill;

        w5BspTris.push({ a: wq[0], b: wq[1], c: wq[2], na: wn, nb: wn, nc: wn, col: fillCol, kind: 4, layerTag: node.depth * 0.4, dist2: 0 });
        w5BspTris.push({ a: wq[0], b: wq[2], c: wq[3], na: wn, nb: wn, nc: wn, col: fillCol, kind: 4, layerTag: node.depth * 0.4, dist2: 0 });

        // Store exact plane wireframe + internal drafting ticks in exact back-to-front BSP order
        const mid01 = [(wq[0][0] + wq[1][0]) * 0.5, (wq[0][1] + wq[1][1]) * 0.5, (wq[0][2] + wq[1][2]) * 0.5];
        const mid23 = [(wq[2][0] + wq[3][0]) * 0.5, (wq[2][1] + wq[3][1]) * 0.5, (wq[2][2] + wq[3][2]) * 0.5];
        const mid12 = [(wq[1][0] + wq[2][0]) * 0.5, (wq[1][1] + wq[2][1]) * 0.5, (wq[1][2] + wq[2][2]) * 0.5];
        const mid30 = [(wq[3][0] + wq[0][0]) * 0.5, (wq[3][1] + wq[0][1]) * 0.5, (wq[3][2] + wq[0][2]) * 0.5];
        planeDraws.push({
          id: node.id, depth: node.depth, wq, mid01, mid23, mid12, mid30,
          rimCol: onQueryBranch ? st.rim : [st.rim[0], st.rim[1], st.rim[2], st.rim[3] * 0.55],
          gridCol: st.grid,
          onQueryBranch,
        });

        traverseBsp(nearChild);
      };

      traverseBsp(bspRoot);

      w5Scene = {
        fade5, S, w5X, w5Y, w5Z, w5Pt,
        planeDraws, activeBounds, activeLeaf, activePath, leafDots, pulse,
        h0Anchor: w5Pt(x0, S, 0),
        h1Anchor: w5Pt(S, yR, 0),
        h2Anchor: w5Pt(S, -S * 0.52, zRL),
      };
    }

    // WORLD 06: Course Atomics Torus + Emerald Wireframe Cube + Amber Splat Orbit (y = -110)
    if (Math.abs(worldFloat - 5) < 0.76) {
      const w6X = rightStageX;
      const w6Y = -110.0 + 1.15;
      const w6Z = -2.0;
      pushTransformed(
        this.knotTris, w6X, w6Y, w6Z, timeSec * 0.30 + this.dragYaw, timeSec * 0.22, 0.74,
        [0.20, 0.83, 0.60, 0.86], 1, 0.0,
      );
      for (let i = 0; i < 36; i++) {
        const th = (i / 36) * Math.PI * 2 + timeSec * 0.35;
        const r = 2.4 + (i % 4) * 0.25;
        const sp = projectPoint(vp, [w6X + Math.cos(th) * r, w6Y + Math.sin(th * 2) * 0.85, w6Z + Math.sin(th) * r * 0.8], W, H);
        if (sp) gl.pushCircle(sp[0], sp[1], 2.6, [0.96, 0.62, 0.04, 0.82]);
      }
    }

    // Back-to-Front Painter Sort (0-Byte Hardware Z-Buffer!)
    const emitTris = (list, preSorted = false) => {
      if (list.length <= 0) return;
      if (!preSorted) list.sort((a, b) => b.dist2 - a.dist2);
      const needed = list.length * 3 * 15;
      if (needed > this.triStaging.length) this.triStaging = new Float32Array(needed);
      const buf = this.triStaging;
      let vi = 0;
      for (let i = 0; i < list.length; i++) {
        const t = list[i];
        const pts = [[t.a, t.na, 1, 0, 0], [t.b, t.nb, 0, 1, 0], [t.c, t.nc, 0, 0, 1]];
        for (let k = 0; k < 3; k++) {
          const o = vi * 15;
          buf[o] = pts[k][0][0]; buf[o + 1] = pts[k][0][1]; buf[o + 2] = pts[k][0][2];
          buf[o + 3] = pts[k][1][0]; buf[o + 4] = pts[k][1][1]; buf[o + 5] = pts[k][1][2];
          buf[o + 6] = t.col[0]; buf[o + 7] = t.col[1]; buf[o + 8] = t.col[2]; buf[o + 9] = t.col[3];
          buf[o + 10] = pts[k][2]; buf[o + 11] = pts[k][3]; buf[o + 12] = pts[k][4];
          buf[o + 13] = t.kind; buf[o + 14] = t.layerTag;
          vi++;
        }
      }
      gl.draw3DTris(buf, vi, vp, eye, timeSec, 0.0);
    };
    emitTris(triList, false);
    // World 05 exact mathematical BSP-traversed triangles (strictly pre-sorted with 0 occlusion inversions!)
    emitTris(w5BspTris, true);

    // Draw LIVE 2DGS Splat Screens + Luminous Edge Bezels onto World 02 Hardware Monoliths (back-to-front!)
    for (const m of w2Monoliths) {
      const sc = m.sc;
      const pw = 3.76 * sc;
      const ph = 2.34 * sc;
      const sx = m.hx + Math.sin(m.ang) * (0.10 * sc);
      const sz = m.hz + Math.cos(m.ang) * (0.10 * sc);
      const model = mat4TR(sx, m.hy, sz, m.ang, 0);
      const mvp = mat4Mul(vp, model);
      const plateUrl = `${this.rootPrefix}assets/splat_plates/${m.hw.plate}.vuxp`;
      gl.drawSplatPlate3D(plateUrl, pw, ph, mvp, 0.0);

      // Crisp 3D glowing bezel rim around each monolith screen (matching home-3d.js EdgesGeometry!)
      const hw2 = pw * 0.51, hh2 = ph * 0.51;
      const ca = Math.cos(m.ang), sa = Math.sin(m.ang);
      const corners = [
        [-hw2, -hh2], [hw2, -hh2], [hw2, hh2], [-hw2, hh2],
      ].map(([lx, ly]) => projectPoint(vp, [sx + lx * ca, m.hy + ly, sz - lx * sa], W, H));
      if (corners.every(Boolean)) {
        const isFoc = m.idx === this.hwIdx;
        const rimCol = [m.hw.color[0], m.hw.color[1], m.hw.color[2], isFoc ? 0.92 : 0.42];
        gl.pushPolyline2D(corners.map((c) => [c[0], c[1]]), isFoc ? 2.0 : 1.1, rimCol, true);
      }

      // Hovering orbital base ring underneath active monolith
      if (m.idx === this.hwIdx) {
        const rPts = [];
        for (let s = 0; s <= 28; s++) {
          const th = (s / 28) * Math.PI * 2;
          const sp = projectPoint(vp, [m.hx + Math.cos(th) * 1.15, m.hy - hh2 - 0.34, m.hz + Math.sin(th) * 1.15], W, H);
          if (sp) rPts.push([sp[0], sp[1]]);
        }
        if (rPts.length > 4) gl.pushPolyline2D(rPts, 1.3, [m.hw.color[0], m.hw.color[1], m.hw.color[2], 0.52], true);
      }

      // Register click hit-zone for foreground monoliths
      const pCenter = projectPoint(vp, [sx, m.hy, sz], W, H);
      if (pCenter && registerHit && Math.cos(m.ang) > 0.15) {
        const mIdx = m.idx;
        registerHit({
          x: pCenter[0] - 85, y: pCenter[1] - 54, w: 170, h: 108, cursor: 'pointer',
          onClick: () => { this.selectHw(mIdx); if (onPickHw) onPickHw(mIdx); },
        });
      }
    }

    // Draw World 03 Dependency Beams + Analytical Slug 3D Labels (zero bitmap-glyph-blit!)
    if (crateScreenPts.length > 0 && this._cratePosMap) {
      for (const c of CONSTELLATION_CRATES) {
        const toW = this._cratePosMap.get(c.id);
        const toS = toW ? projectPoint(vp, toW, W, H) : null;
        if (!toS) continue;
        for (const dep of c.deps) {
          const fromW = this._cratePosMap.get(dep);
          const fromS = fromW ? projectPoint(vp, fromW, W, H) : null;
          if (!fromS) continue;
          const hi = c.id === this.activeCrate || dep === this.activeCrate;
          gl.pushLine2D(fromS[0], fromS[1], toS[0], toS[1], hi ? 1.8 : 0.9, hi ? [0.20, 0.83, 0.60, 0.85] : [0.22, 0.74, 0.97, 0.26]);
        }
      }
      for (const item of crateScreenPts) {
        const c = item.crate;
        const lblW = gl.fontBank.measureWidth(c.id, FONT_MONO_BOLD, 10.5);
        gl.pushText(c.id, item.sx - lblW * 0.5, item.sy, 10.5, FONT_MONO_BOLD, [c.color[0], c.color[1], c.color[2], item.isAct ? 1.0 : 0.85]);
        if (registerHit) {
          const cid = c.id;
          registerHit({
            x: item.sx - 44, y: item.sy - 20, w: 88, h: 48, cursor: 'pointer',
            onClick: () => { this.activeCrate = cid; if (onPickCrate) onPickCrate(cid); },
          });
        }
      }
    }

    // Draw World 04 3D Blueprint Strata Outlines, Orthogonal Conduits, Signal Pulses & Stratum Labels
    if (w4Overlay.length > 0) {
      for (const ov of w4Overlay) {
        if (ov.kind === 'stratum') {
          const cp = ov.corners.map((p) => projectPoint(vp, p, W, H));
          if (cp.every(Boolean)) {
            gl.pushPolyline2D(cp.map((p) => [p[0], p[1]]), 1.35, ov.rimCol, true);
          }
          for (const [ga, gb] of ov.gridPairs) {
            const pa = projectPoint(vp, ga, W, H);
            const pb = projectPoint(vp, gb, W, H);
            if (pa && pb) gl.pushLine2D(pa[0], pa[1], pb[0], pb[1], 0.8, [ov.rimCol[0], ov.rimCol[1], ov.rimCol[2], 0.22]);
          }
          const lp = projectPoint(vp, ov.labelPos, W, H);
          if (lp && !isNarrow && lp[0] < W - 120) {
            gl.pushText(ov.label, lp[0], lp[1] + 3, 8.6, FONT_MONO_BOLD, ov.rimCol, { letterSpacing: 0.6 });
          }
        } else if (ov.kind === 'bus') {
          const pa = projectPoint(vp, ov.a, W, H);
          const pb = projectPoint(vp, ov.b, W, H);
          if (pa && pb) {
            gl.pushLine2D(pa[0], pa[1], pb[0], pb[1], 1.15, ov.col);
            const t = (timeSec * 0.48 + ov.phase) % 1.0;
            gl.pushCircle(pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, 2.5, ov.pulseCol, { glow: 6 });
          }
        }
      }
    }

    // Draw World 05 Exact 3D BSP Vault Frame, Splitting Plane Perimeters, Active VUXB Query Box & Live Binary Tree HUD
    if (w5Scene) {
      const { fade5, S, w5Pt, planeDraws, activeBounds, activeLeaf, activePath, leafDots, pulse, h0Anchor, h1Anchor, h2Anchor } = w5Scene;
      const isLight = gl.lightMix > 0.5;
      const cCyan = isLight ? [0.02, 0.50, 0.78, 1.0] : [0.22, 0.80, 0.99, 1.0];
      const cEm   = isLight ? [0.02, 0.58, 0.40, 1.0] : [0.20, 0.88, 0.64, 1.0];
      const cAmb  = isLight ? [0.82, 0.46, 0.04, 1.0] : [0.98, 0.68, 0.14, 1.0];
      const cRim  = isLight ? [0.26, 0.40, 0.54, 0.42 * fade5] : [0.46, 0.72, 0.88, 0.36 * fade5];
      const cTick = isLight ? [0.04, 0.52, 0.80, 0.85 * fade5] : [0.26, 0.84, 1.0, 0.86 * fade5];

      // 1. Crisp 12-edge Outer Spatial Vault Wireframe + Corner L-Ticks
      const drawBoxWire = (b, lw, col, tickFrac = 0) => {
        const [x0, x1, y0, y1, z0, z1] = b;
        const v = [
          w5Pt(x0, y0, z0), w5Pt(x1, y0, z0), w5Pt(x1, y1, z0), w5Pt(x0, y1, z0),
          w5Pt(x0, y0, z1), w5Pt(x1, y0, z1), w5Pt(x1, y1, z1), w5Pt(x0, y1, z1),
        ];
        const edges = [
          [0, 1], [1, 2], [2, 3], [3, 0],
          [4, 5], [5, 6], [6, 7], [7, 4],
          [0, 4], [1, 5], [2, 6], [3, 7],
        ];
        for (const [i, j] of edges) {
          const pa = projectPoint(vp, v[i], W, H);
          const pb = projectPoint(vp, v[j], W, H);
          if (pa && pb) {
            gl.pushLine2D(pa[0], pa[1], pb[0], pb[1], lw, col);
            if (tickFrac > 0) {
              const dx = (pb[0] - pa[0]) * tickFrac, dy = (pb[1] - pa[1]) * tickFrac;
              gl.pushLine2D(pa[0], pa[1], pa[0] + dx, pa[1] + dy, lw + 0.8, cTick);
              gl.pushLine2D(pb[0], pb[1], pb[0] - dx, pb[1] - dy, lw + 0.8, cTick);
            }
          }
        }
      };
      drawBoxWire([-S, S, -S, S, -S, S], 1.05, cRim, 0.14);

      // 2. Crisp Splitting Hyperplane Perimeters & Subtle Crosshair Grids (exact back-to-front BSP order!)
      for (const pl of planeDraws) {
        const cp = pl.wq.map((p) => projectPoint(vp, p, W, H));
        if (cp.every(Boolean)) {
          gl.pushPolyline2D(cp.map((p) => [p[0], p[1]]), pl.onQueryBranch ? 1.55 : 1.0, pl.rimCol, true);
        }
        const m01 = projectPoint(vp, pl.mid01, W, H), m23 = projectPoint(vp, pl.mid23, W, H);
        const m12 = projectPoint(vp, pl.mid12, W, H), m30 = projectPoint(vp, pl.mid30, W, H);
        if (m01 && m23) gl.pushLine2D(m01[0], m01[1], m23[0], m23[1], 0.8, pl.gridCol);
        if (m12 && m30) gl.pushLine2D(m12[0], m12[1], m30[0], m30[1], 0.8, pl.gridCol);
      }

      // 3. Luminous Active VUXB Range-Query Octant Bounding Box + Internal Signal Links
      if (activeBounds) {
        drawBoxWire(activeBounds, 1.9, [cEm[0], cEm[1], cEm[2], (0.86 + 0.14 * pulse) * fade5], 0);
        if (leafDots.length >= 2) {
          const p0 = projectPoint(vp, leafDots[0], W, H);
          if (p0) {
            for (let i = 1; i < leafDots.length; i++) {
              const pi = projectPoint(vp, leafDots[i], W, H);
              if (pi) gl.pushLine2D(p0[0], p0[1], pi[0], pi[1], 1.1, [cCyan[0], cCyan[1], cCyan[2], 0.62 * fade5]);
            }
          }
        }
      }

      // 4. Clean Non-Overlapping Outer Margin Leader Callouts + Live 3-Level Binary Tree HUD (desktop only)
      if (!isNarrow) {
        const hudW = 368, hudH = 96;
        const vaultCenter = projectPoint(vp, [w5Scene.w5X, w5Scene.w5Y, w5Scene.w5Z], W, H);
        const hudX = Math.max(W * 0.52, Math.min(W - hudW - 36, (vaultCenter ? vaultCenter[0] : W * 0.74) - hudW * 0.5));
        const hudY = Math.min(H - 252, Math.max(524, (vaultCenter ? vaultCenter[1] + 225 : H * 0.62)));
        const panelBg = isLight ? [0.96, 0.98, 1.0, 0.92 * fade5] : [0.02, 0.05, 0.10, 0.90 * fade5];
        const panelBdr = isLight ? [0.08, 0.44, 0.68, 0.35 * fade5] : [0.22, 0.74, 0.97, 0.32 * fade5];
        const dimNode = isLight ? [0.55, 0.64, 0.72, 0.58 * fade5] : [0.35, 0.46, 0.58, 0.58 * fade5];

        // Crisp right-edge stacked callout pills with subtle leader lines to each splitting plane (ZERO collisions!)
        const tagX = Math.min(W - 118, hudX + hudW - 92);
        const tagRows = [
          { anchor: h0Anchor, y: 112, txt: 'H0 · X-SPLIT', col: cCyan },
          { anchor: h1Anchor, y: 138, txt: 'H1 · Y-CUT',   col: cEm },
          { anchor: h2Anchor, y: 164, txt: 'H2 · Z-LEAF',  col: cAmb },
        ];
        for (const tr of tagRows) {
          const sp = projectPoint(vp, tr.anchor, W, H);
          const tw = gl.fontBank.measureWidth(tr.txt, FONT_MONO_BOLD, 8.4, 0.5);
          const bw = tw + 12;
          const bx = Math.min(W - bw - 26, tagX);
          if (sp && sp[0] > W * 0.48 && sp[1] > 76 && sp[1] < hudY - 12) {
            gl.pushLine2D(sp[0], sp[1], bx, tr.y, 0.85, [tr.col[0], tr.col[1], tr.col[2], 0.40 * fade5]);
            gl.pushCircle(sp[0], sp[1], 2.2, [tr.col[0], tr.col[1], tr.col[2], 0.92 * fade5]);
          }
          gl.pushBox(bx, tr.y - 8, bw, 16, panelBg, { radius: 3, borderW: 0.9, border: [tr.col[0], tr.col[1], tr.col[2], 0.72 * fade5] });
          gl.pushText(tr.txt, bx + 6, tr.y + 3, 8.4, FONT_MONO_BOLD, [tr.col[0], tr.col[1], tr.col[2], fade5], { letterSpacing: 0.5 });
        }

        // 5. Compact Live 3-Level Binary Tree Topology HUD cleanly separated below the 3D BSP Vault!
        gl.pushBox(hudX, hudY, hudW, hudH, panelBg, { radius: 5, borderW: 1, border: panelBdr });
        gl.pushBox(hudX, hudY, 2.5, hudH, [cEm[0], cEm[1], cEm[2], 0.9 * fade5]);
        gl.pushText('LIVE BSP // 0 INVERSIONS', hudX + 12, hudY + 15, 8.6, FONT_MONO_BOLD, [cCyan[0], cCyan[1], cCyan[2], fade5], { letterSpacing: 0.5 });
        const hitLbl = `LEAF 0${activeLeaf + 1}/08 · 1.8% BYTES`;
        const hitW = gl.fontBank.measureWidth(hitLbl, FONT_MONO_BOLD, 8.6, 0.3);
        gl.pushText(hitLbl, hudX + hudW - hitW - 12, hudY + 15, 8.6, FONT_MONO_BOLD, [cEm[0], cEm[1], cEm[2], fade5], { letterSpacing: 0.3 });

        // 3-Level Binary Tree Graph (Root -> 2 -> 4 -> 8 Leaves) illuminating exact active query path!
        const ty0 = hudY + 29, ty1 = hudY + 43, ty2 = hudY + 56, ty3 = hudY + 69;
        const cxTree = hudX + hudW * 0.5;
        const span0 = 84, span1 = 42, span2 = 20;
        const pRoot = [cxTree, ty0];
        const pL1 = [[cxTree - span0, ty1], [cxTree + span0, ty1]];
        const pL2 = [
          [cxTree - span0 - span1, ty2], [cxTree - span0 + span1, ty2],
          [cxTree + span0 - span1, ty2], [cxTree + span0 + span1, ty2],
        ];
        const pL3 = [];
        for (let i = 0; i < 4; i++) {
          pL3.push([pL2[i][0] - span2, ty3], [pL2[i][0] + span2, ty3]);
        }

        const idx1 = activePath[0];
        const idx2 = idx1 * 2 + activePath[1];
        const idx3 = activeLeaf;

        for (let i = 0; i < 2; i++) {
          const act = i === idx1;
          gl.pushLine2D(pRoot[0], pRoot[1], pL1[i][0], pL1[i][1], act ? 1.8 : 0.9, act ? [cCyan[0], cCyan[1], cCyan[2], fade5] : dimNode);
        }
        for (let i = 0; i < 4; i++) {
          const par = pL1[i >> 1];
          const act = i === idx2;
          gl.pushLine2D(par[0], par[1], pL2[i][0], pL2[i][1], act ? 1.8 : 0.9, act ? [cEm[0], cEm[1], cEm[2], fade5] : dimNode);
        }
        for (let i = 0; i < 8; i++) {
          const par = pL2[i >> 1];
          const act = i === idx3;
          gl.pushLine2D(par[0], par[1], pL3[i][0], pL3[i][1], act ? 1.8 : 0.85, act ? [cAmb[0], cAmb[1], cAmb[2], fade5] : dimNode);
        }
        gl.pushCircle(pRoot[0], pRoot[1], 3.8, [cCyan[0], cCyan[1], cCyan[2], fade5], { glow: 6 });
        for (let i = 0; i < 2; i++) {
          const act = i === idx1;
          gl.pushCircle(pL1[i][0], pL1[i][1], act ? 3.4 : 2.3, act ? [cEm[0], cEm[1], cEm[2], fade5] : dimNode, { glow: act ? 5 : 0 });
        }
        for (let i = 0; i < 4; i++) {
          const act = i === idx2;
          gl.pushCircle(pL2[i][0], pL2[i][1], act ? 3.2 : 2.1, act ? [cAmb[0], cAmb[1], cAmb[2], fade5] : dimNode, { glow: act ? 5 : 0 });
        }
        for (let i = 0; i < 8; i++) {
          const act = i === idx3;
          gl.pushBox(pL3[i][0] - (act ? 3.6 : 2.2), pL3[i][1] - (act ? 3.6 : 2.2), act ? 7.2 : 4.4, act ? 7.2 : 4.4, act ? [cEm[0], cEm[1], cEm[2], fade5] : dimNode, {
            radius: 1.5, glow: act ? 8 : 0,
          });
        }
        // Clean bottom footer row strictly below all 8 leaves (ZERO overlap on Leaf 01..08!)
        gl.pushBox(hudX + 10, hudY + 79, hudW - 20, 1, panelBdr);
        gl.pushText('PRUNED SUBTREES: 7/8 SKIPPED', hudX + 12, hudY + 90, 7.6, FONT_MONO, dimNode, { letterSpacing: 0.3 });
        const qTxt = 'O(h) VUXB HIT';
        const qW = gl.fontBank.measureWidth(qTxt, FONT_MONO_BOLD, 7.6, 0.3);
        gl.pushText(qTxt, hudX + hudW - qW - 12, hudY + 90, 7.6, FONT_MONO_BOLD, [cEm[0], cEm[1], cEm[2], fade5], { letterSpacing: 0.3 });
      }
    }
  }
}
