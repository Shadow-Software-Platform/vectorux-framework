// Flagship 6-World Three.js 3D Spatial + Custom GLSL Shaders + Ease-In-Out Choreography
import * as THREE from './vendor/three.module.min.js';

const easeInOutCubic = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
const easeInOutQuart = (x) => (x < 0.5 ? 8 * x * x * x * x : 1 - Math.pow(-2 * x + 2, 4) / 2);

class EaseTween {
  constructor(initial, duration = 0.65, easeFn = easeInOutCubic) {
    this.value = initial;
    this.from = initial;
    this.to = initial;
    this.elapsed = duration;
    this.duration = duration;
    this.easeFn = easeFn;
  }
  setTarget(next, duration = this.duration) {
    if (Math.abs(next - this.to) < 1e-6) return;
    this.from = this.value;
    this.to = next;
    this.elapsed = 0;
    this.duration = Math.max(0.05, duration);
  }
  step(dt) {
    if (this.elapsed >= this.duration) {
      this.value = this.to;
      return this.value;
    }
    this.elapsed = Math.min(this.duration, this.elapsed + dt);
    const p = this.easeFn(this.elapsed / this.duration);
    this.value = this.from + (this.to - this.from) * p;
    return this.value;
  }
}

const canvas = document.getElementById('vux-3d-stage');
if (!canvas) throw new Error('Missing #vux-3d-stage canvas');

const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: false, powerPreference: 'high-performance' });
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
renderer.setSize(window.innerWidth, window.innerHeight);
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.18;

const scene = new THREE.Scene();
const darkBg = new THREE.Color(0x04070f);
const lightBg = new THREE.Color(0xeef2f7);
const initialLight = document.documentElement.getAttribute('data-theme') === 'light' ? 1.0 : 0.0;
scene.background = darkBg.clone().lerp(lightBg, initialLight);
scene.fog = new THREE.FogExp2(scene.background.getHex(), 0.018);

const camera = new THREE.PerspectiveCamera(46, window.innerWidth / window.innerHeight, 0.1, 220);
camera.position.set(0, 0, 12.2);

scene.add(new THREE.AmbientLight(0xbcd8ff, 0.5));
const keyLight = new THREE.DirectionalLight(0x38bdf8, 1.7);
keyLight.position.set(10, 14, 16);
scene.add(keyLight);

// =========================================================================
// SHADER 1: World 01 Analytical Fresnel + Iso-Contour SDF Manifold
// =========================================================================
const SHADER_PRESETS = [
  { name: 'Fresnel SDF', mode: 0.0 },
  { name: 'Holo Iso-Field', mode: 1.0 },
  { name: 'Thermal Spec', mode: 2.0 }
];
let shaderIdx = 0;

const manifoldUniforms = {
  uTime: { value: 0 },
  uWireMix: { value: 0 },
  uMode: { value: 0 },
  uZoom: { value: 0 },
  uLightMix: { value: initialLight }
};

const manifoldShaderMat = new THREE.ShaderMaterial({
  uniforms: manifoldUniforms,
  transparent: true,
  side: THREE.DoubleSide,
  vertexShader: /* glsl */ `
    uniform float uTime;
    uniform float uZoom;
    varying vec3 vNormalW;
    varying vec3 vPosW;
    varying vec3 vLocal;
    varying vec2 vUv;
    void main() {
      vUv = uv;
      vLocal = position;
      float wave = sin(position.x * 2.4 + uTime * 1.35) * cos(position.y * 2.1 - uTime * 1.1) * (0.045 + uZoom * 0.02);
      vec3 displaced = position + normal * wave;
      vec4 wp = modelMatrix * vec4(displaced, 1.0);
      vPosW = wp.xyz;
      vNormalW = normalize(mat3(modelMatrix) * normal);
      gl_Position = projectionMatrix * viewMatrix * wp;
    }
  `,
  fragmentShader: /* glsl */ `
    uniform float uTime;
    uniform float uWireMix;
    uniform float uMode;
    uniform float uLightMix;
    varying vec3 vNormalW;
    varying vec3 vPosW;
    varying vec3 vLocal;
    varying vec2 vUv;

    void main() {
      vec3 N = normalize(vNormalW);
      vec3 V = normalize(cameraPosition - vPosW);
      float ndv = clamp(abs(dot(N, V)), 0.0, 1.0);
      float fresnel = pow(1.0 - ndv, 2.5);

      float isoA = smoothstep(0.45, 0.495, abs(fract(vLocal.y * 2.6 - uTime * 0.35) - 0.5));
      float isoB = smoothstep(0.46, 0.496, abs(fract(vUv.x * 36.0 + uTime * 0.2) - 0.5));
      float isoC = smoothstep(0.46, 0.496, abs(fract(vUv.y * 12.0) - 0.5));
      float wireGrid = max(isoB, isoC);

      vec3 cDeep  = mix(vec3(0.03, 0.14, 0.28), vec3(0.06, 0.28, 0.48), uLightMix);
      vec3 cCyan  = vec3(0.22, 0.74, 0.97);
      vec3 cEm    = vec3(0.20, 0.83, 0.60);
      vec3 cAmber = vec3(0.96, 0.62, 0.04);

      vec3 col0 = mix(cDeep, cCyan, 0.38 + 0.42 * ndv) + cCyan * fresnel * 1.35 + cEm * isoA * 0.75;
      vec3 col1 = cDeep * 0.45 + cEm * (fresnel * 1.45 + isoA * 0.95) + cCyan * wireGrid * 0.7;
      vec3 col2 = mix(vec3(0.06, 0.08, 0.24), cAmber, fresnel * 1.15) + cCyan * (1.0 - fresnel) * 0.35 + vec3(1.0, 0.85, 0.45) * isoA * 0.85;

      float w1 = smoothstep(0.0, 1.0, uMode) * (1.0 - smoothstep(1.0, 2.0, uMode));
      float w2 = smoothstep(1.0, 2.0, uMode);
      float w0 = max(0.0, 1.0 - w1 - w2);
      vec3 solidCol = col0 * w0 + col1 * w1 + col2 * w2;

      vec3 wireCol = mix(cCyan, cAmber, fresnel) * (0.65 + 0.85 * wireGrid + 0.5 * isoA);
      vec3 finalCol = mix(solidCol, wireCol, uWireMix);
      float alpha = mix(0.96, clamp(0.14 + wireGrid * 0.92 + fresnel * 0.55, 0.0, 1.0), uWireMix);

      gl_FragColor = vec4(finalCol, alpha);
    }
  `
});

const w1Group = new THREE.Group();
w1Group.position.set(3.2, 0.2, 0);
scene.add(w1Group);

const knotMesh = new THREE.Mesh(new THREE.TorusKnotGeometry(2.15, 0.56, 240, 40, 2, 3), manifoldShaderMat);
w1Group.add(knotMesh);

const ringMat = new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.42 });
for (let r = 0; r < 3; r++) {
  const pts = [];
  const rad = 3.55 + r * 0.62;
  for (let a = 0; a <= 112; a++) {
    const th = (a / 112) * Math.PI * 2;
    pts.push(new THREE.Vector3(Math.cos(th) * rad, Math.sin(th) * rad * 0.42, Math.sin(th * 2) * 0.55));
  }
  const orbit = new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), ringMat);
  orbit.rotation.set(0.55 * r, 0.4 * r, 0.25 * r);
  w1Group.add(orbit);
}

const rasterPhantom = new THREE.Group();
rasterPhantom.position.set(2.9, -2.1, 1.4);
const voxelGeo = new THREE.BoxGeometry(0.40, 0.40, 0.40);
const voxelMat = new THREE.MeshStandardMaterial({ color: 0xf59e0b, emissive: 0x451a03, roughness: 0.55, metalness: 0.2, transparent: true, opacity: 0.88 });
const voxels = [];
for (let x = -1; x <= 1; x++) {
  for (let y = -1; y <= 1; y++) {
    for (let z = -1; z <= 1; z++) {
      if (Math.abs(x) + Math.abs(y) + Math.abs(z) <= 2) {
        const v = new THREE.Mesh(voxelGeo, voxelMat);
        v.userData.base = new THREE.Vector3(x * 0.44, y * 0.44, z * 0.44);
        v.position.copy(v.userData.base);
        rasterPhantom.add(v);
        voxels.push(v);
      }
    }
  }
}
w1Group.add(rasterPhantom);

// =========================================================================
// SHADER 2: World 02 Holographic 3D Hardware Monolith Ring
// =========================================================================
const HW_TARGETS = [
  { id: 'atari', img: 'assets/screenshots/atari_splash_solid.png', cls: 'CLASS 1A // BARE-METAL MC68000', title: 'Atari 520STfm — Shadow Dojo OS v2.5.0 (8 MHz 68000)', desc: 'Original copyright-free Shadow Dojo OS (SSP-68K v2.5.0) booting live in-browser via Web Hatari v2.6.1. Zero bitmap fonts, runtime vux-font glyph synthesis, Hannya crest vector art, global F6 Wireframe, and 0-byte Z-buffer 3D.', arith: 'Q16.16 / Q2.30 Integer', zbuf: '0 Bytes (Tier-2 BSP)', foot: '512 KiB ST-RAM · 720 KiB Floppy', proof: 'Live Web Hatari 2.6.1', link: 'atari/', color: 0x34d399 },
  { id: 'atari3d', img: 'assets/screenshots/atari_maze3d_solid.png', cls: 'CLASS 1A // 68000 Q12 DDA & BSP 3D', title: 'Atari 520STfm — Dojo 3D Labyrinth & SM124 Mono', desc: 'Walkable 3D Q12 integer DDA raycaster with minimap, interactive F7 3D BSP Showcase Hub, global F6 wireframe, and automatic 640×400 1-bit SM124 monochrome fallback — runnable live in /atari/.', arith: 'Pure Integer Q12 / Q16.16', zbuf: '0 Bytes (Exact Painter)', foot: '0 FPU Ops · 32 KB VRAM', proof: 'Live Web Hatari + 7 PNGs', link: 'atari/', color: 0x38bdf8 },
  { id: 'flipper', img: 'assets/screenshots/flipper_wasm_maze.png', cls: 'CLASS 1A // BARE-METAL ARMv6-M', title: 'Flipper Zero — Live Q16.16 128×64 ST7567 Emulator', desc: 'Real #![no_std] Rust Flipper Zero showcase compiled to zero-import WASM (45.7 KB) and native hardware .fap (63.8 KB): playable 3D raycast maze, 6 BSP 3D scenes, wireframe mode, and live 1,024-byte VRAM inspector.', arith: 'Pure Integer Q16.16 (0 float)', zbuf: '0 Bytes (Tier-2 BSP)', foot: '25,891 B Flash / 1,040 B SRAM', proof: 'Live WASM Emulator + .fap', link: 'flipper/', color: 0xf59e0b },
  { id: 'studio', img: 'assets/screenshots/studio_01_solid.png', cls: 'CLASS 3 // ZERO-IMPORT WASM32 + WEBGL2', title: 'Pure-Vector WebGL2 3D Studio (/studio/)', desc: 'Zero HTML/CSS DOM UI elements, 0-bit WebGL2 depth buffer, 0 host WASM imports, and 0 B frame arena leak across 120 frames with live solid, occluded wire, and X-ray modes.', arith: 'det_f64 Rebase -> GPU f32', zbuf: '0-Bit DEPTH_BITS (BSP)', foot: '0 B Leak / 120 Frames', proof: 'Playwright E2E · 13/13 PASS', link: 'studio/', color: 0x38bdf8 },
  { id: 'html3d', img: 'assets/screenshots/studio_09_cyber_crt_eurostile.png', cls: 'CLASS 3 // ZERO-RASTER HTML5 + SVG + MATHML', title: 'Live HTML5-to-3D Exploded BSP Stack', desc: 'Compiles 199 WHATWG HTML, SVG 2.0, and MathML Core specifications directly into analytical WebGL2 SDF and exploded 3D BSP layers with zero browser DOM widgets.', arith: 'det_f64 (100% x86==WASM)', zbuf: '0 Bytes (Exact Render-BSP)', foot: '199 Web Specs · 0 Raster', proof: 'Playwright E2E · PASS', link: 'examples/', color: 0x38bdf8 },
  { id: 'linux', img: 'assets/screenshots/vbox_v2_multitask.png', cls: 'CLASS 1B // BARE-METAL LINUX /dev/fb0', title: 'VectorUX OS 2.1 — Bare-Metal Linux Desktop', desc: 'Boots directly into Linux /dev/fb0 with 0 Xorg, 0 Wayland, 0 GTK/Qt, and 0 FreeType packages — 8 native pure-vector apps, HTML5 browser, diff-blit compositor, and F2 X-Ray.', arith: 'det_f64 Analytical SDF', zbuf: '0 Bytes (Window Painter)', foot: '13.5 MB RSS · 0% Idle CPU', proof: 'VirtualBox 7.2.8 Verified', link: 'examples/#linux', color: 0x34d399 },
  { id: 'openxr', img: 'assets/screenshots/openxr_vr_sim.png', cls: 'CLASS 3 // SPATIAL XR & 13-HW SIMULATOR', title: 'OpenXR Spatial VR & Multi-Hardware Simulator', desc: 'Deterministic multi-hardware simulator proving identical VectorUX layouts across Flipper Zero 1-bit LCD, Braille TTY, Linux /dev/fb0, WebGL2, and OpenXR spatial viewports.', arith: 'det_f64 + Spatial Shaders', zbuf: '0 B BSP Layer Stack', foot: '13 Hardware Profiles', proof: 'Verified Hardware Matrix', link: 'examples/#xr', color: 0xf59e0b }
];

const w2Group = new THREE.Group();
w2Group.position.set(2.4, -20.6, -2.4);
scene.add(w2Group);
const monolithRing = new THREE.Group();
w2Group.add(monolithRing);

const hwMeshes = [];
const hwHolders = [];
const hwShaderUniforms = [];
const hwFocusTweens = [];
const ringRadius = 5.8;

function makeScreenTexture(url, label, accentHex) {
  const fallback = document.createElement('canvas');
  fallback.width = 512; fallback.height = 320;
  const ctx = fallback.getContext('2d');
  ctx.fillStyle = '#07111f'; ctx.fillRect(0, 0, 512, 320);
  ctx.strokeStyle = '#' + accentHex.toString(16).padStart(6, '0');
  ctx.lineWidth = 3; ctx.strokeRect(12, 12, 488, 296);
  ctx.fillStyle = '#e2e8f0'; ctx.font = 'bold 18px monospace';
  ctx.fillText(label.slice(0, 34), 24, 168);
  const tex = new THREE.CanvasTexture(fallback);
  tex.colorSpace = THREE.SRGBColorSpace;
  const img = new Image();
  img.onload = () => { ctx.drawImage(img, 0, 0, 512, 320); tex.needsUpdate = true; };
  img.src = url;
  return tex;
}

HW_TARGETS.forEach((hw, idx) => {
  const angle = (idx / HW_TARGETS.length) * Math.PI * 2;
  const holder = new THREE.Group();
  holder.userData.baseAngle = angle;
  holder.position.set(Math.sin(angle) * ringRadius, 0.5, Math.cos(angle) * ringRadius);
  holder.rotation.y = angle;

  const chassis = new THREE.Mesh(
    new THREE.BoxGeometry(4.32, 2.78, 0.22),
    new THREE.MeshStandardMaterial({ color: 0x0b1220, metalness: 0.72, roughness: 0.25 })
  );
  holder.add(chassis);

  holder.add(new THREE.LineSegments(
    new THREE.EdgesGeometry(new THREE.BoxGeometry(4.44, 2.90, 0.28)),
    new THREE.LineBasicMaterial({ color: hw.color, transparent: true, opacity: 0.85 })
  ));

  const uScreen = {
    uMap: { value: makeScreenTexture(hw.img, hw.title, hw.color) },
    uTime: { value: 0 },
    uFocus: { value: idx === 0 ? 1.0 : 0.0 },
    uWireMix: { value: 0.0 },
    uAccent: { value: new THREE.Color(hw.color) }
  };
  hwShaderUniforms.push(uScreen);
  hwFocusTweens.push(new EaseTween(idx === 0 ? 1.0 : 0.0, 0.72, easeInOutCubic));

  const screenMat = new THREE.ShaderMaterial({
    uniforms: uScreen,
    transparent: true,
    vertexShader: /* glsl */ `
      varying vec2 vUv;
      void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }
    `,
    fragmentShader: /* glsl */ `
      uniform sampler2D uMap;
      uniform float uTime;
      uniform float uFocus;
      uniform float uWireMix;
      uniform vec3 uAccent;
      varying vec2 vUv;
      void main() {
        vec4 tex = texture2D(uMap, vUv);
        float scan = 0.96 + 0.04 * sin(vUv.y * 220.0 + uTime * 3.0);
        float sweep = smoothstep(0.0, 0.14, 0.14 - abs((vUv.x * 0.7 + vUv.y * 0.3) - fract(uTime * 0.16)));
        vec2 edge = min(vUv, 1.0 - vUv);
        float rim = smoothstep(0.055, 0.0, min(edge.x, edge.y));
        vec3 col = tex.rgb * scan * (0.62 + 0.42 * uFocus);
        col += uAccent * (rim * (0.25 + 0.65 * uFocus) + sweep * 0.14 * uFocus);
        float gx = smoothstep(0.46, 0.5, abs(fract(vUv.x * 16.0) - 0.5));
        float gy = smoothstep(0.46, 0.5, abs(fract(vUv.y * 10.0) - 0.5));
        col = mix(col, mix(col * 0.35, uAccent * 1.15, max(gx, gy)), uWireMix * 0.75);
        gl_FragColor = vec4(col, 0.98);
      }
    `
  });

  const screen = new THREE.Mesh(new THREE.PlaneGeometry(4.12, 2.58), screenMat);
  screen.position.z = 0.125;
  screen.userData = { hwIndex: idx, kind: 'hw' };
  holder.add(screen);
  hwMeshes.push(screen);

  const baseRing = new THREE.Mesh(
    new THREE.TorusGeometry(1.45, 0.025, 8, 56),
    new THREE.MeshBasicMaterial({ color: hw.color, transparent: true, opacity: 0.55 })
  );
  baseRing.rotation.x = Math.PI / 2;
  baseRing.position.y = -1.72;
  holder.add(baseRing);

  monolithRing.add(holder);
  hwHolders.push(holder);
});

// =========================================================================
// SHADER 3: World 03 11-Crate Energy-Core Fresnel Polyhedra Constellation
// =========================================================================
const CRATES = [
  { id: 'vux-math', api: 'api/vux_math/index.html', stratum: 0, pos: [0, -1.6, 0], color: 0x38bdf8, info: '15 modules · no_std · 0 unsafe · Q16.16/Q2.30, det_f64, EWA/2DGS splat kernel', deps: [] },
  { id: 'vux-font', api: 'api/vux_font/index.html', stratum: 1, pos: [-2.6, 0.0, 1.2], color: 0x34d399, info: '11 modules · no_std · 486-glyph Dual-Mode ROM (6,088 B core)', deps: ['vux-math'] },
  { id: 'vux-bsp', api: 'api/vux_bsp/index.html', stratum: 1, pos: [0.0, 0.0, 2.3], color: 0x34d399, info: '7 modules · no_std · Two-Tier VUXB/VUXS Codec, Stiefel Padé(13), 0B RenderBsp', deps: ['vux-math'] },
  { id: 'vux-html', api: 'api/vux_html/index.html', stratum: 1, pos: [2.6, 0.0, 1.2], color: 0x34d399, info: '14 modules · no_std · 199 HTML/SVG/MathML specs, 87 HCI patterns', deps: ['vux-math', 'vux-font', 'vux-bsp'] },
  { id: 'vux-render', api: 'api/vux_render/index.html', stratum: 1, pos: [1.8, 0.0, -2.0], color: 0x34d399, info: '19 modules · no_std · 7 Zero-Z Backends (incl. splat_render), Tessellator, 13-HW Sim', deps: ['vux-math', 'vux-font', 'vux-bsp', 'vux-html'] },
  { id: 'vux-dsl', api: 'api/vux_dsl/index.html', stratum: 1, pos: [-1.8, 0.0, -2.0], color: 0x34d399, info: '15 modules · no_std · Compiler, Entity Runtime, splat_view, NavFSM, VM', deps: ['vux-math', 'vux-font', 'vux-render'] },
  { id: 'vux-runtime', api: 'api/vux_runtime/index.html', stratum: 2, pos: [-2.6, 1.7, 0.7], color: 0xf59e0b, info: 'Tier-1 Native Runtime · Taffy + Parley + Vello + AccessKit + 4-Pass wgpu 30 Splat Compositor', deps: ['vux-math', 'vux-bsp', 'vux-render'] },
  { id: 'vux-splat', api: 'api/vux_splat/index.html', stratum: 2, pos: [0.0, 2.35, 1.9], color: 0x38bdf8, info: 'Tier-1 Clean-Room Codecs · std · 0 ext deps · .ply/.spz/.glb/gzip + 2DGS image fitter', deps: ['vux-math', 'vux-bsp'] },
  { id: 'vux-genui', api: 'api/vux_genui/index.html', stratum: 2, pos: [2.6, 1.7, 0.7], color: 0xf59e0b, info: 'Tier-2 Verified GenUI · A2UI v1.0 (SplatView), AG-UI, MCP Apps & INV-SPLAT Gate', deps: ['vux-runtime'] },
  { id: 'vux-cli', api: 'api/vux/index.html', stratum: 2, pos: [-1.4, 1.7, -1.7], color: 0xf59e0b, info: '9 developer subcommands · std · Unified vux CLI (incl. splat), LSP 3.17, hardware sim', deps: ['vux-render', 'vux-dsl', 'vux-bsp', 'vux-splat'] },
  { id: 'vux-desktop', api: 'api/vux_desktop/index.html', stratum: 2, pos: [1.4, 1.7, -1.7], color: 0xf59e0b, info: 'Linux /dev/fb0 Pure-Vector OS Compositor & 8 Built-In Apps', deps: ['vux-render', 'vux-html', 'vux-font'] }
];

const w3Group = new THREE.Group();
w3Group.position.set(3.4, -42.5, -1.2);
scene.add(w3Group);

function makeLabelSprite(text, colorHex) {
  const c = document.createElement('canvas');
  c.width = 256; c.height = 56;
  const ctx = c.getContext('2d');
  ctx.font = 'bold 24px monospace';
  ctx.fillStyle = '#' + colorHex.toString(16).padStart(6, '0');
  ctx.textAlign = 'center';
  ctx.fillText(text, 128, 36);
  const sp = new THREE.Sprite(new THREE.SpriteMaterial({ map: new THREE.CanvasTexture(c), transparent: true, depthTest: false }));
  sp.scale.set(2.1, 0.46, 1);
  sp.position.set(0, 0.88, 0);
  return sp;
}

const crateMap = new Map();
const crateMeshes = [];
const crateUniforms = new Map();
const crateGlowTweens = new Map();
const crateEdges = [];
const flowParticles = [];

CRATES.forEach((c) => {
  const geo = c.stratum === 0 ? new THREE.IcosahedronGeometry(0.68, 1) : (c.stratum === 1 ? new THREE.OctahedronGeometry(0.50, 0) : new THREE.DodecahedronGeometry(0.42, 0));
  const uCrate = {
    uTime: { value: 0 },
    uColor: { value: new THREE.Color(c.color) },
    uGlow: { value: c.id === 'vux-math' ? 1.0 : 0.2 },
    uWireMix: { value: 0.0 }
  };
  crateUniforms.set(c.id, uCrate);
  crateGlowTweens.set(c.id, new EaseTween(c.id === 'vux-math' ? 1.0 : 0.2, 0.55, easeInOutCubic));

  const mat = new THREE.ShaderMaterial({
    uniforms: uCrate,
    transparent: true,
    vertexShader: /* glsl */ `
      varying vec3 vN;
      varying vec3 vPosW;
      void main() {
        vec4 wp = modelMatrix * vec4(position, 1.0);
        vPosW = wp.xyz;
        vN = normalize(mat3(modelMatrix) * normal);
        gl_Position = projectionMatrix * viewMatrix * wp;
      }
    `,
    fragmentShader: /* glsl */ `
      uniform float uTime;
      uniform vec3 uColor;
      uniform float uGlow;
      uniform float uWireMix;
      varying vec3 vN;
      varying vec3 vPosW;
      void main() {
        vec3 V = normalize(cameraPosition - vPosW);
        float fr = pow(1.0 - abs(dot(normalize(vN), V)), 2.0);
        float pulse = 0.88 + 0.12 * sin(uTime * 3.0 + vPosW.x * 2.0);
        vec3 col = uColor * (0.35 + 0.65 * pulse + fr * (0.9 + 0.9 * uGlow)) + vec3(0.85, 0.96, 1.0) * fr * uGlow * 0.55;
        gl_FragColor = vec4(col, mix(0.92, 0.18 + fr * 0.78, uWireMix));
      }
    `
  });

  const mesh = new THREE.Mesh(geo, mat);
  mesh.position.set(c.pos[0], c.pos[1], c.pos[2]);
  mesh.userData = { crateId: c.id, stratum: c.stratum, baseY: c.pos[1], kind: 'crate' };
  mesh.add(new THREE.LineSegments(new THREE.EdgesGeometry(geo), new THREE.LineBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.52 })));
  mesh.add(makeLabelSprite(c.id, c.color));
  w3Group.add(mesh);
  crateMap.set(c.id, mesh);
  crateMeshes.push(mesh);
});

CRATES.forEach((c) => {
  const toMesh = crateMap.get(c.id);
  c.deps.forEach((depId) => {
    const fromMesh = crateMap.get(depId);
    if (!fromMesh) return;
    const lineGeo = new THREE.BufferGeometry().setFromPoints([fromMesh.position.clone(), toMesh.position.clone()]);
    const lineMat = new THREE.LineBasicMaterial({ color: 0x38bdf8, transparent: true, opacity: 0.34 });
    const line = new THREE.Line(lineGeo, lineMat);
    w3Group.add(line);
    crateEdges.push({ from: depId, to: c.id, fromMesh, toMesh, line, mat: lineMat });
    const dot = new THREE.Mesh(new THREE.SphereGeometry(0.075, 8, 8), new THREE.MeshBasicMaterial({ color: 0x34d399 }));
    w3Group.add(dot);
    flowParticles.push({ dot, fromMesh, toMesh, t: Math.random() });
  });
});

// World 04 Grid & Beacon
const w4Group = new THREE.Group();
w4Group.position.set(0, -66, -4);
scene.add(w4Group);
const gridHelper = new THREE.GridHelper(36, 36, 0x38bdf8, 0x1e293b);
gridHelper.position.y = -3.8;
w4Group.add(gridHelper);
const beaconMesh = new THREE.Mesh(
  new THREE.IcosahedronGeometry(1.7, 0),
  new THREE.MeshBasicMaterial({ color: 0x38bdf8, wireframe: true, transparent: true, opacity: 0.36 })
);
beaconMesh.position.set(4.5, 1.5, -1);
w4Group.add(beaconMesh);

// =========================================================================
// SHADER 4: World 05 Analytical BSP Hyperplane Wave & Grid Shader
// =========================================================================
const w5Group = new THREE.Group();
w5Group.position.set(3.8, -86.2, -1.0);
scene.add(w5Group);

const bspCloudGeo = new THREE.BufferGeometry();
const bspPts = new Float32Array(360 * 3);
for (let i = 0; i < 360; i++) {
  bspPts[i * 3] = (Math.random() - 0.5) * 6.4;
  bspPts[i * 3 + 1] = (Math.random() - 0.5) * 4.8;
  bspPts[i * 3 + 2] = (Math.random() - 0.5) * 4.8;
}
bspCloudGeo.setAttribute('position', new THREE.BufferAttribute(bspPts, 3));
w5Group.add(new THREE.Points(bspCloudGeo, new THREE.PointsMaterial({ color: 0x34d399, size: 0.11 })));

const bspUniformsList = [];
const bspPlanes = [];
[
  { rot: [0, 0, 0], col: 0x38bdf8, sz: 6.2 },
  { rot: [0, Math.PI / 2, 0], col: 0x34d399, sz: 5.4 },
  { rot: [Math.PI / 2, 0, 0], col: 0xf59e0b, sz: 5.0 },
  { rot: [0.55, 0.72, 0.3], col: 0x38bdf8, sz: 4.4 }
].forEach((ps, i) => {
  const uPlane = { uTime: { value: 0 }, uColor: { value: new THREE.Color(ps.col) }, uPhase: { value: i * 1.4 } };
  bspUniformsList.push(uPlane);
  const m = new THREE.ShaderMaterial({
    uniforms: uPlane,
    side: THREE.DoubleSide,
    transparent: true,
    depthWrite: false,
    vertexShader: /* glsl */ `varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`,
    fragmentShader: /* glsl */ `
      uniform float uTime; uniform vec3 uColor; uniform float uPhase; varying vec2 vUv;
      void main() {
        vec2 p = vUv * 2.0 - 1.0;
        float r = length(p);
        float wave = smoothstep(0.55, 0.98, 0.5 + 0.5 * sin(r * 14.0 - uTime * 2.2 + uPhase));
        float gx = smoothstep(0.46, 0.5, abs(fract(vUv.x * 12.0) - 0.5));
        float gy = smoothstep(0.46, 0.5, abs(fract(vUv.y * 12.0) - 0.5));
        float grid = max(gx, gy);
        float edge = smoothstep(0.92, 1.0, max(abs(p.x), abs(p.y)));
        gl_FragColor = vec4(uColor * (0.45 + 0.75 * wave + 0.55 * grid + edge), clamp(0.06 + wave * 0.14 + grid * 0.22 + edge * 0.55, 0.0, 0.75));
      }
    `
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(ps.sz, ps.sz), m);
  mesh.rotation.set(ps.rot[0], ps.rot[1], ps.rot[2]);
  w5Group.add(mesh);
  bspPlanes.push(mesh);
});

// =========================================================================
// SHADER 5: World 06 Atomics of VectorUX Training Course 3D Sculpture
// =========================================================================
const w6Group = new THREE.Group();
w6Group.position.set(3.6, -108.2, -1.0);
scene.add(w6Group);

const courseKnot = new THREE.Mesh(
  new THREE.TorusGeometry(2.15, 0.12, 24, 96),
  new THREE.MeshBasicMaterial({ color: 0x38bdf8, wireframe: true, transparent: true, opacity: 0.45 })
);
w6Group.add(courseKnot);

const courseCube = new THREE.LineSegments(
  new THREE.EdgesGeometry(new THREE.BoxGeometry(1.75, 1.75, 1.75)),
  new THREE.LineBasicMaterial({ color: 0x34d399, transparent: true, opacity: 0.85 })
);
w6Group.add(courseCube);

const courseSlice = new THREE.Mesh(
  new THREE.PlaneGeometry(3.8, 3.8),
  new THREE.MeshBasicMaterial({ color: 0x34d399, side: THREE.DoubleSide, transparent: true, opacity: 0.14, depthWrite: false })
);
courseSlice.rotation.set(0.45, 0.55, 0.15);
w6Group.add(courseSlice);

const courseSplatGeo = new THREE.BufferGeometry();
const courseSplatPos = new Float32Array(240 * 3);
for (let i = 0; i < 240; i++) {
  const th = (i / 240) * Math.PI * 2 * 5;
  const r = 1.65 + (i % 13) * 0.16;
  courseSplatPos[i * 3] = Math.cos(th) * r;
  courseSplatPos[i * 3 + 1] = Math.sin(th * 0.7) * 1.45;
  courseSplatPos[i * 3 + 2] = Math.sin(th) * r * 0.75;
}
courseSplatGeo.setAttribute('position', new THREE.BufferAttribute(courseSplatPos, 3));
const courseSplats = new THREE.Points(
  courseSplatGeo,
  new THREE.PointsMaterial({ color: 0xf59e0b, size: 0.14, transparent: true, opacity: 0.82 })
);
w6Group.add(courseSplats);

// Subtle Drafting Starfield
const starGeo = new THREE.BufferGeometry();
const starPos = new Float32Array(1020 * 3);
for (let i = 0; i < 1020; i++) {
  starPos[i * 3] = (Math.random() - 0.5) * 70;
  starPos[i * 3 + 1] = 16 - Math.random() * 148;
  starPos[i * 3 + 2] = -28 + Math.random() * 34;
}
starGeo.setAttribute('position', new THREE.BufferAttribute(starPos, 3));
scene.add(new THREE.Points(starGeo, new THREE.PointsMaterial({ color: 0x38bdf8, size: 0.09, transparent: true, opacity: 0.42 })));

// =========================================================================
// TWEENS & INTERACTIVE CONTROLS
// =========================================================================
const wireTween = new EaseTween(0, 0.58, easeInOutCubic);
const shaderModeTween = new EaseTween(0, 0.65, easeInOutCubic);
const themeTween = new EaseTween(initialLight, 0.65, easeInOutCubic);
const ringAngleTween = new EaseTween(0, 0.78, easeInOutQuart);
const strataTween = new EaseTween(1.0, 0.68, easeInOutCubic);
const zoomTween = new EaseTween(1.0, 0.45, easeInOutCubic);

let currentWorld = 0;
let selectedHw = 0;
let exploded = false;
let wireMode = false;
let orbitYaw = 0, orbitPitch = 0;
let targetYaw = 0, targetPitch = 0;
let dragging = false, lastX = 0, lastY = 0;

const sections = [...document.querySelectorAll('.world-section')];
let scrollAnim = null;
function easeScrollToWorld(idx) {
  const targetEl = sections[idx];
  if (!targetEl) return;
  const startY = window.scrollY;
  const endY = targetEl.offsetTop;
  const t0 = performance.now();
  const dur = 760;
  if (scrollAnim) cancelAnimationFrame(scrollAnim);
  function tick(now) {
    const p = Math.min(1, (now - t0) / dur);
    window.scrollTo(0, startY + (endY - startY) * easeInOutQuart(p));
    if (p < 1) scrollAnim = requestAnimationFrame(tick);
  }
  scrollAnim = requestAnimationFrame(tick);
}

document.querySelectorAll('[data-jump]').forEach((el) => {
  el.addEventListener('click', (e) => {
    e.preventDefault();
    easeScrollToWorld(Number(el.dataset.jump));
  });
});

const io = new IntersectionObserver((entries) => {
  entries.forEach((en) => { if (en.isIntersecting) en.target.classList.add('in-view'); });
}, { threshold: 0.2 });
sections.forEach((s) => io.observe(s));

function swapTextWithEase(el, updateFn) {
  if (!el) return updateFn();
  el.classList.add('swapping');
  setTimeout(() => { updateFn(); el.classList.remove('swapping'); }, 150);
}

function selectHw(idx, immediate = false) {
  selectedHw = ((idx % HW_TARGETS.length) + HW_TARGETS.length) % HW_TARGETS.length;
  ringAngleTween.setTarget(-(selectedHw / HW_TARGETS.length) * Math.PI * 2, immediate ? 0.05 : 0.78);
  hwFocusTweens.forEach((tw, i) => tw.setTarget(i === selectedHw ? 1.0 : 0.0, 0.72));
  const hw = HW_TARGETS[selectedHw];
  const apply = () => {
    document.getElementById('hwClass').textContent = hw.cls;
    document.getElementById('hwTitle').textContent = hw.title;
    document.getElementById('hwDesc').textContent = hw.desc;
    document.getElementById('hwIndex').textContent = `TARGET 0${selectedHw + 1} / 0${HW_TARGETS.length}`;
    document.getElementById('hwArith').textContent = hw.arith;
    document.getElementById('hwZbuf').textContent = hw.zbuf;
    document.getElementById('hwFoot').textContent = hw.foot;
    document.getElementById('hwProof').textContent = hw.proof;
    const hwLink = document.getElementById('hwLink');
    if (hwLink) hwLink.setAttribute('href', hw.link);
  };
  if (immediate) apply();
  else swapTextWithEase(document.getElementById('hwTelemetry'), apply);
}

function highlightCrate(id) {
  const c = CRATES.find((x) => x.id === id);
  if (!c) return;
  const hud = document.getElementById('pickedCrateHud');
  if (hud) hud.textContent = `ACTIVE NODE: ${c.id} (${c.info})`;
  const apiLink = document.getElementById('pickedCrateApiLink');
  if (apiLink) {
    apiLink.setAttribute('href', c.api);
    apiLink.textContent = `Open ${c.id} rustdoc ->`;
  }
  CRATES.forEach((x) => crateGlowTweens.get(x.id).setTarget(x.id === id ? 1.0 : 0.15, 0.55));
  crateEdges.forEach((e) => {
    const linked = (e.from === id || e.to === id);
    e.mat.opacity = linked ? 0.95 : 0.12;
    e.mat.color.setHex(linked ? 0x34d399 : 0x38bdf8);
  });
  document.querySelectorAll('#crateTable tbody tr').forEach((tr) => {
    tr.classList.toggle('selected', tr.dataset.crate === id);
  });
}

const raycaster = new THREE.Raycaster();
const pointer = new THREE.Vector2();
let downX = 0, downY = 0;
let activePointerType = 'mouse';
let touchOrbitLocked = false;

canvas.addEventListener('pointerdown', (e) => {
  activePointerType = e.pointerType || 'mouse';
  touchOrbitLocked = activePointerType !== 'touch';
  dragging = true; lastX = downX = e.clientX; lastY = downY = e.clientY;
});
window.addEventListener('pointermove', (e) => {
  if (!dragging) return;
  if (activePointerType === 'touch' && !touchOrbitLocked) {
    const adx = Math.abs(e.clientX - downX);
    const ady = Math.abs(e.clientY - downY);
    if (ady > 10 && ady > adx) {
      dragging = false;
      return;
    }
    if (adx > 12 && adx > ady * 1.25) {
      touchOrbitLocked = true;
    } else {
      return;
    }
  }
  targetYaw += (e.clientX - lastX) * 0.0055;
  targetPitch = Math.max(-0.55, Math.min(0.55, targetPitch + (e.clientY - lastY) * 0.0045));
  lastX = e.clientX; lastY = e.clientY;
});
window.addEventListener('pointerup', (e) => {
  if (dragging && Math.hypot(e.clientX - downX, e.clientY - downY) < 6) {
    pointer.x = (e.clientX / window.innerWidth) * 2 - 1;
    pointer.y = -(e.clientY / window.innerHeight) * 2 + 1;
    raycaster.setFromCamera(pointer, camera);
    const hits = raycaster.intersectObjects([...hwMeshes, ...crateMeshes], false);
    if (hits.length > 0) {
      const ud = hits[0].object.userData;
      if (ud.kind === 'hw') selectHw(ud.hwIndex);
      if (ud.kind === 'crate') highlightCrate(ud.crateId);
    }
  }
  dragging = false;
  touchOrbitLocked = false;
});
window.addEventListener('pointercancel', () => {
  dragging = false;
  touchOrbitLocked = false;
});

const zoomSlider = document.getElementById('zoomSlider');
if (zoomSlider) {
  zoomSlider.addEventListener('input', () => {
    const v = Number(zoomSlider.value);
    zoomTween.setTarget(v, 0.42);
    const mult = v === 1 ? 1 : Math.round(Math.pow(1000, (v - 1) / 99));
    document.getElementById('zoomLbl').textContent = mult + '×';
    document.getElementById('rasErr').textContent = (0.5 + mult / 4).toFixed(1) + ' px';
  });
}

const shaderBtn = document.getElementById('shaderBtn');
const mShaderBtn = document.getElementById('mShaderBtn');
const drawerShaderBtn = document.getElementById('drawerShaderBtn');
const SHADER_SHORT = ['SDF', 'Iso', 'Therm'];
function syncShaderButtons() {
  const p = SHADER_PRESETS[shaderIdx];
  if (shaderBtn) shaderBtn.textContent = 'Shader: ' + p.name;
  if (drawerShaderBtn) drawerShaderBtn.textContent = 'Shader: ' + p.name;
  if (mShaderBtn) mShaderBtn.textContent = 'Shader: ' + SHADER_SHORT[shaderIdx];
}
function cycleShader() {
  shaderIdx = (shaderIdx + 1) % SHADER_PRESETS.length;
  const p = SHADER_PRESETS[shaderIdx];
  shaderModeTween.setTarget(p.mode, 0.72);
  syncShaderButtons();
}
[shaderBtn, mShaderBtn, drawerShaderBtn].forEach((b) => { if (b) b.addEventListener('click', cycleShader); });

const wireBtn = document.getElementById('wireBtn');
const mWireBtn = document.getElementById('mWireBtn');
const drawerWireBtn = document.getElementById('drawerWireBtn');
function syncWireButtons() {
  if (wireBtn) {
    wireBtn.textContent = 'DIR-05 Wire: ' + (wireMode ? 'ON' : 'OFF');
    wireBtn.classList.toggle('wire-on', wireMode);
  }
  if (drawerWireBtn) {
    drawerWireBtn.textContent = 'DIR-05 Wire: ' + (wireMode ? 'ON' : 'OFF');
    drawerWireBtn.classList.toggle('wire-on', wireMode);
  }
  if (mWireBtn) {
    mWireBtn.textContent = 'Wire: ' + (wireMode ? 'ON' : 'OFF');
    mWireBtn.classList.toggle('wire-on', wireMode);
  }
}
function toggleWireframe() {
  wireMode = !wireMode;
  wireTween.setTarget(wireMode ? 1.0 : 0.0, 0.62);
  voxelMat.wireframe = wireMode;
  syncWireButtons();
}
[wireBtn, mWireBtn, drawerWireBtn].forEach((b) => { if (b) b.addEventListener('click', toggleWireframe); });

window.addEventListener('vux-theme-change', (e) => {
  themeTween.setTarget(e.detail && e.detail.theme === 'light' ? 1.0 : 0.0, 0.65);
});

const prevHwBtn = document.getElementById('prevHwBtn');
const nextHwBtn = document.getElementById('nextHwBtn');
if (prevHwBtn) prevHwBtn.addEventListener('click', () => selectHw(selectedHw - 1));
if (nextHwBtn) nextHwBtn.addEventListener('click', () => selectHw(selectedHw + 1));

const explodeBtn = document.getElementById('explodeBtn');
if (explodeBtn) {
  explodeBtn.addEventListener('click', () => {
    exploded = !exploded;
    strataTween.setTarget(exploded ? 1.85 : 1.0, 0.68);
    explodeBtn.textContent = 'Explode Strata: ' + (exploded ? 'ON' : 'OFF');
  });
}

// Live Embedded Archify 5-Mode Blueprint Switcher
const ARCH_META = {
  arch: { href: 'diagrams/anywhere-runtime-architecture.html', sum: 'Maps the 10 public workspace crates & 4 Anywhere Runtime execution classes with repo-pinned source citations and zero-unsafe boundaries.', src: 'crates/vux-math/src/lib.rs · crates/vux-bsp/src/lib.rs · crates/vux-render/src/backend.rs' },
  dataflow: { href: 'diagrams/render-pipeline-dataflow.html', sum: 'Traces deterministic lineage from HTML 199 & VUX-DSL through SceneIR, vux-font, Exact N-D BSP, VUXB codec, and Dual Arithmetic into 6 backends.', src: 'crates/vux-html/src/scene_ir.rs · crates/vux-bsp/src/render_bsp.rs · crates/vux-render/src/webgl2_sdf.rs' },
  workflow: { href: 'diagrams/vux-dsl-compile-workflow.html', sum: 'Lexing, static scope validation, fuel-bounded bytecode VM execution, cross-ISA SHA-256 parity, and live Studio IDE / LSP diagnostics.', src: 'crates/vux-dsl/src/compiler.rs · crates/vux-dsl/src/vm.rs · crates/vux-cli/src/dsl_lsp.rs' },
  sequence: { href: 'diagrams/runtime-frame-sequence.html', sum: 'Complete DIR-05 120 FPS pure-vector frame call chain across host canvas, WASM32 runtime, DSL engine, Render-BSP, and WebGL2 SDF.', src: 'studio/index.html · crates/vux-dsl/src/vm.rs · crates/vux-render/src/webgl2_sdf.rs' },
  lifecycle: { href: 'diagrams/document-release-lifecycle.html', sum: 'End-to-end verification and release gate from BMAD Specs + Lean 4 through Rust CI, Cross-ISA Parity, Sealed SHA-256 Ledger, and Release v0.1.0.', src: 'formal/lean/SVGUIFormal/Geometry.lean · proofs/ledger_manifest.json · .github/workflows/release.yml' }
};
const archTabs = document.getElementById('archTabs');
if (archTabs) {
  archTabs.addEventListener('click', (e) => {
    const btn = e.target.closest('button[data-diag]');
    if (!btn) return;
    document.querySelectorAll('#archTabs button').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    const m = ARCH_META[btn.dataset.diag];
    const frame = document.getElementById('archLiveFrame');
    const openBtn = document.getElementById('archOpenFull');
    if (frame) frame.src = m.href;
    if (openBtn) openBtn.href = m.href;
    swapTextWithEase(document.getElementById('archSwap'), () => {
      document.getElementById('diagRoute').textContent = m.href;
      document.getElementById('diagSummary').textContent = m.sum;
      document.getElementById('diagSources').textContent = m.src;
    });
  });
}

const crateSearch = document.getElementById('crateSearch');
if (crateSearch) {
  crateSearch.addEventListener('input', (e) => {
    const q = e.target.value.toLowerCase();
    document.querySelectorAll('#crateTable tbody tr').forEach((tr) => {
      tr.style.display = tr.textContent.toLowerCase().includes(q) ? '' : 'none';
    });
  });
}
document.querySelectorAll('#crateTable tbody tr').forEach((tr) => {
  tr.addEventListener('click', () => highlightCrate(tr.dataset.crate));
});

const CODE_SNIPS = {
  cli: `# Build, test & launch native GPU apps or multi-backend renderer\ncargo test --workspace --release\ncargo run -p vux-runtime --example counter_todo --release\ncargo run -p vux-cli --release -- render showcase --backend all\ncargo run -p vux-cli --release -- dsl lsp`,
  dsl: `tokens design {\n  bg: oklch(0.14, 0.02, 255, 1.0)\n  primary: oklch(0.62, 0.19, 250, 1.0)\n}\nnavigation app_nav initial: dashboard {\n  viewport dashboard route: "/dashboard" screen: main_screen {\n    on "open_detail" -> detail\n  }\n}`,
  mcu: `# Bare-Metal ARM Cortex-M0+ (25,891 B Flash, 1,040 B SRAM, 0 floats)\ncargo check -p vux-math -p vux-font -p vux-bsp -p vux-render \\\n  --no-default-features --target thumbv6m-none-eabi`,
  bsp: `// Two-Tier BSP: compress N-D data once, query in O(h) without decompressing, render with 0 B Z-buffer\nuse vux_bsp::{DataBspConfig, DecodeBudget, RenderBsp3D, VuxbView, encode_vuxb};\n\nlet mut diags = Vec::new();\nlet vuxb = encode_vuxb(&records, count, dims, &DataBspConfig::default(), &mut diags)?;\nlet view = VuxbView::parse(&vuxb)?;\nlet (hits, n, stats) = view.query_range(&min_b, &max_b, &DecodeBudget::default())?; // 0.8–2.6% scanned\nlet render_tree = RenderBsp3D::build_static(&prims, 2.0)?; // 0 B Z-buffer exact painter order`
};
const codeTabs = document.getElementById('codeTabs');
if (codeTabs) {
  codeTabs.addEventListener('click', (e) => {
    const btn = e.target.closest('button[data-code]');
    if (!btn) return;
    document.querySelectorAll('#codeTabs button').forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    const cb = document.getElementById('codeBlock');
    swapTextWithEase(cb, () => { cb.textContent = CODE_SNIPS[btn.dataset.code]; });
  });
}
const copyCodeBtn = document.getElementById('copyCodeBtn');
if (copyCodeBtn) {
  copyCodeBtn.addEventListener('click', () => {
    const txt = document.getElementById('codeBlock').textContent;
    if (navigator.clipboard) navigator.clipboard.writeText(txt).catch(() => {});
    copyCodeBtn.textContent = 'Copied';
    setTimeout(() => { copyCodeBtn.textContent = 'Copy Snippet'; }, 1200);
  });
}

window.addEventListener('keydown', (e) => {
  if (document.activeElement && document.activeElement.tagName === 'INPUT') return;
  if (e.key.toLowerCase() === 'w') toggleWireframe();
  else if (e.key.toLowerCase() === 's') cycleShader();
  else if (e.key === 'ArrowRight' && currentWorld === 1) selectHw(selectedHw + 1);
  else if (e.key === 'ArrowLeft' && currentWorld === 1) selectHw(selectedHw - 1);
});

let isPortrait = false;
function applyResponsiveFraming() {
  const w = window.innerWidth;
  const h = window.innerHeight;
  isPortrait = w < 768;
  camera.fov = isPortrait ? 56 : 46;
  camera.aspect = w / Math.max(1, h);
  camera.updateProjectionMatrix();
  renderer.setSize(w, h);
  if (isPortrait) {
    w1Group.position.set(0.0, 1.3, -0.6);
    w2Group.position.set(0.0, -20.6, -4.0);
    w3Group.position.set(0.0, -42.5, -3.2);
    w5Group.position.set(0.0, -86.2, -3.0);
    w6Group.position.set(0.0, -108.2, -3.0);
  } else {
    w1Group.position.set(3.2, 0.2, 0);
    w2Group.position.set(2.4, -20.6, -2.4);
    w3Group.position.set(3.4, -42.5, -1.2);
    w5Group.position.set(3.8, -86.2, -1.0);
    w6Group.position.set(3.6, -108.2, -1.0);
  }
}
applyResponsiveFraming();
window.addEventListener('resize', applyResponsiveFraming);

// =========================================================================
// RENDER LOOP
// =========================================================================
const coordEl = document.getElementById('coordReadout');
const clock = new THREE.Clock();

function animate() {
  requestAnimationFrame(animate);
  const dt = Math.min(0.05, clock.getDelta());
  const t = clock.elapsedTime;

  const wireVal = wireTween.step(dt);
  const modeVal = shaderModeTween.step(dt);
  const lightVal = themeTween.step(dt);
  const ringAng = ringAngleTween.step(dt);
  const strataMult = strataTween.step(dt);
  const zVal = zoomTween.step(dt);

  scene.background.lerpColors(darkBg, lightBg, lightVal);
  scene.fog.color.copy(scene.background);

  const sy = window.scrollY;
  let worldFloat = 0;
  for (let i = 0; i < sections.length - 1; i++) {
    const y0 = sections[i].offsetTop;
    const y1 = sections[i + 1].offsetTop;
    if (sy >= y1) worldFloat = i + 1;
    else if (sy >= y0) {
      worldFloat = i + easeInOutCubic((sy - y0) / Math.max(1, y1 - y0));
      break;
    }
  }
  const idx = Math.round(worldFloat);
  if (idx !== currentWorld) {
    currentWorld = idx;
    document.querySelectorAll('.depth-rail a, #mobileWorldBar [data-world], #mobileDrawer [data-world]').forEach((a) => {
      a.classList.toggle('active', Number(a.dataset.world) === currentWorld);
    });
  }

  orbitYaw += (targetYaw - orbitYaw) * 0.10;
  orbitPitch += (targetPitch - orbitPitch) * 0.10;

  const targetY = -worldFloat * 22;
  const zOffset = isPortrait ? 3.2 : 0.0;
  const baseZ = (currentWorld === 0 ? Math.max(4.8, 12.2 - (zVal - 1) * 0.072) : 11.4) + zOffset;
  camera.position.y += (targetY - camera.position.y) * 0.18;
  camera.position.x += (Math.sin(orbitYaw) * 3.8 - camera.position.x) * 0.14;
  camera.position.z += (baseZ + Math.cos(orbitYaw) * 0.8 - camera.position.z) * 0.14;
  camera.lookAt(isPortrait ? 0.0 : 1.6, camera.position.y + orbitPitch * 2.5, -1.2);

  manifoldUniforms.uTime.value = t;
  manifoldUniforms.uWireMix.value = wireVal;
  manifoldUniforms.uMode.value = modeVal;
  manifoldUniforms.uZoom.value = (zVal - 1) / 99;
  manifoldUniforms.uLightMix.value = lightVal;
  knotMesh.rotation.x = t * 0.22;
  knotMesh.rotation.y = t * 0.30;

  const spread = 1 + (zVal - 1) * 0.022;
  const vScale = 1 + (zVal - 1) * 0.014;
  voxels.forEach((vx) => {
    vx.position.copy(vx.userData.base).multiplyScalar(spread);
    vx.scale.set(vScale, vScale, vScale);
  });
  rasterPhantom.rotation.y = -t * 0.42;

  monolithRing.rotation.y = ringAng;
  hwHolders.forEach((h, i) => {
    const foc = hwFocusTweens[i].step(dt);
    const ang = h.userData.baseAngle;
    const rad = ringRadius + foc * 0.72;
    h.position.set(Math.sin(ang) * rad, 0.45 + foc * 0.35 + Math.sin(t * 1.4 + i) * 0.06, Math.cos(ang) * rad);
    hwShaderUniforms[i].uTime.value = t;
    hwShaderUniforms[i].uFocus.value = foc;
    hwShaderUniforms[i].uWireMix.value = wireVal;
  });

  w3Group.rotation.y = Math.sin(t * 0.20) * 0.32 + orbitYaw * 0.4;
  crateMeshes.forEach((m, i) => {
    const cid = m.userData.crateId;
    const gVal = crateGlowTweens.get(cid).step(dt);
    const u = crateUniforms.get(cid);
    u.uTime.value = t;
    u.uGlow.value = gVal;
    u.uWireMix.value = wireVal;
    m.position.y = m.userData.baseY * strataMult + Math.sin(t * 1.4 + i) * 0.08;
    const sc = 1.0 + gVal * 0.16;
    m.scale.set(sc, sc, sc);
    m.rotation.y = t * 0.38 + i;
  });
  crateEdges.forEach((e) => {
    const posAttr = e.line.geometry.attributes.position;
    posAttr.setXYZ(0, e.fromMesh.position.x, e.fromMesh.position.y, e.fromMesh.position.z);
    posAttr.setXYZ(1, e.toMesh.position.x, e.toMesh.position.y, e.toMesh.position.z);
    posAttr.needsUpdate = true;
  });
  flowParticles.forEach((fp) => {
    fp.t = (fp.t + dt * 0.52) % 1;
    fp.dot.position.lerpVectors(fp.fromMesh.position, fp.toMesh.position, easeInOutCubic(fp.t));
  });

  beaconMesh.rotation.y = t * 0.35;
  beaconMesh.rotation.x = t * 0.2;
  w5Group.rotation.y = t * 0.15;
  bspUniformsList.forEach((u) => { u.uTime.value = t; });
  bspPlanes.forEach((pl, i) => { pl.rotation.z = Math.sin(t * 0.42 + i * 1.1) * 0.20; });

  w6Group.rotation.y = t * 0.18 + orbitYaw * 0.3;
  courseKnot.rotation.x = t * 0.32;
  courseKnot.rotation.z = -t * 0.18;
  courseCube.rotation.x = -t * 0.28;
  courseCube.rotation.y = t * 0.36;
  courseSlice.rotation.z = Math.sin(t * 0.5) * 0.28;
  courseSplats.rotation.y = -t * 0.22;

  if (coordEl) {
    coordEl.textContent = `WORLD 0${currentWorld + 1} // SHADER: ${SHADER_PRESETS[shaderIdx].name.toUpperCase()} // ${wireMode ? 'DIR-05 WIRE' : 'SOLID VUX'} // Z-BUF 0 B`;
  }
  renderer.render(scene, camera);
}

selectHw(0, true);
highlightCrate('vux-math');
animate();
