// VectorUX Pure-Vector WebGL2 Live DSL IDE (DIR-01 / DIR-05 / ADR-06 / ADR-18)
// 100% Zero HTML/CSS UI chrome, 0-Byte Hardware Z-Buffer (DEPTH_BITS === 0, STENCIL_BITS === 0),
// Lengyel/Slug GPU Quadratic Bezier Typography (Inter + FiraCode + STIX), Flagship Obsidian &
// Porcelain Light Themes, Continuous 0-100% Vectors+Splats X-Ray Reveal Curtain, Bidirectional
// Analytical Preview<->Code Inspection, Zero-Browser Equation Testing VM, & Multi-Hardware Targets.

import {
  VuxFontBank,
  FONT_SANS,
  FONT_SANS_BOLD,
  FONT_MONO,
  FONT_MONO_BOLD,
  FONT_DISPLAY,
} from './vux-fonts.js';
import { VuxWebGlEngine } from './vux-gl.js';
import { getPalette, lerpCol } from './vux-ui.js';
import {
  VuxBrowserA11yBridge,
  isCompatA11yRequested,
  isSpatialBoundsRequested,
  installLazyA11yTrigger,
  computeRenderedDomUiPixels,
  computePaintedDomUiPixels,
} from './vux-a11y.js';

const DOM_UI_SELECTOR =
  'div,span,p,h1,h2,h3,h4,h5,h6,button,input,textarea,select,label,form,nav,header,footer,aside,main,section,article,ul,ol,li,table,svg,a,img,iframe';

// Canonical keyboard codes (100% backwards-compatible with vux-dsl & verify_dsl_ide_e2e.py)
export const KEYS = {
  BACKSPACE: 8,
  TAB: 9,
  ENTER: 13,
  ESCAPE: 27,
  LEFT: 0x1001,
  RIGHT: 0x1002,
  UP: 0x1003,
  DOWN: 0x1004,
  DELETE: 0x1005,
  HOME: 0x1006,
  END: 0x1007,
  PAGE_UP: 0x1008,
  PAGE_DOWN: 0x1009,
  CTRL_SPACE: 0x2001,
  CTRL_DOT: 0x2002,
  CTRL_Z: 0x2003,
  CTRL_Y: 0x2004,
};

// Canonical Hit Zone IDs (preserving studio_ide.rs numeric IDs for E2E compatibility)
const HIT_PRESET_BASE = 1000;
const HIT_MODE_SOLID = 1010;
const HIT_MODE_WIRE = 1011;
const HIT_MODE_XRAY = 1012;
const HIT_RUN_VM = 1015;
const HIT_OPEN_AC = 1016;
const HIT_MOBILE_SPLIT = 1017;
const HIT_MOBILE_CODE = 1018;
const HIT_MOBILE_PREVIEW = 1019;
const HIT_BREADCRUMB_BASE = 1020;
const HIT_EDITOR_AREA = 1040;
const HIT_PREVIEW_AREA = 1041;
const HIT_AC_ITEM_BASE = 1100;
const HIT_QUICKFIX_BASE = 1200;
const HIT_CTX_ITEM_BASE = 1300;
const HIT_DYNAMIC_BASE = 1400;

// Executive Action opcodes for wasm_dsl_ide_exec_action(action, arg)
const ACT_NAV_BREADCRUMB = 0;
const ACT_CTX_ITEM = 1;
const ACT_APPLY_FIX = 2;
const ACT_APPLY_ALL_FIXES = 3;
const ACT_RUN_VM = 4;
const ACT_FORMAT_SOURCE = 5;
const ACT_CLOSE_CTX = 6;
const ACT_RESET_PREVIEW = 7;

const DEFAULT_PRESETS = [
  { idx: 0, name: 'Mission Control', badge: 'APP', desc: 'Multi-screen NavFSM, 5-tier context menus, SDF orbs & journey VM' },
  { idx: 1, name: 'Tactical Bridge HUD', badge: 'HUD', desc: 'Diegetic 3D tactical console, OKLCH palette & contrast assertions' },
  { idx: 2, name: 'Salt + Components', badge: 'DSL', desc: 'Reusable parameterized component slots + wireframe shorthand' },
  { idx: 3, name: 'QuickFix & WCAG Lab', badge: 'FIX', desc: 'Live typo, radius & contrast errors with 1-click auto-repair' },
  { idx: 4, name: '3D Spatial & Splat Lab', badge: '3D', desc: 'Analytical 3D primitives & anisotropic 2DGS splat viewport' },
  { idx: 5, name: 'Reactive Wizard & Deck', badge: 'UI', desc: 'Interactive form controls, reactive provides & multi-step flow' },
];

const VIEWPORT_MODES = [
  { id: 'design', label: 'DESIGN', short: '640×520', w: 640, h: 520 },
  { id: 'desktop', label: 'DESKTOP', short: '1280×720', w: 1280, h: 720 },
  { id: 'mobile', label: 'MOBILE', short: '390×844', w: 390, h: 844 },
  { id: 'orbit3d', label: '3D ORBIT', short: '3D BSP', w: 640, h: 520 },
  { id: 'oled', label: 'OLED 1-BIT', short: '128×64', w: 128, h: 64 },
  { id: 'braille', label: 'BRAILLE TTY', short: '80×24', w: 80, h: 24 },
];

const DRAWER_TABS = [
  { idx: 0, id: 'problems', label: 'PROBLEMS' },
  { idx: 1, id: 'vm', label: 'EQUATION VM' },
  { idx: 2, id: 'inspector', label: 'INSPECTOR' },
  { idx: 3, id: 'scopes', label: 'SCOPES & EVENTS' },
];

// Syntax highlighting palette (13 HighlightKind codes: WCAG AA >= 4.5:1 in both Obsidian & Porcelain)
// 0=Plain, 1=Keyword, 2=Construct, 3=Property, 4=StringLit, 5=NumberLit,
// 6=ColorLit, 7=TokenRef, 8=Selector, 9=EventName, 10=Assertion, 11=Comment, 12=Operator
const SYNTAX_DARK = [
  [0.945, 0.961, 0.976, 1.0], // 0 Plain
  [0.753, 0.518, 0.988, 1.0], // 1 Keyword (#c084fc)
  [0.220, 0.741, 0.973, 1.0], // 2 Construct (#38bdf8)
  [0.490, 0.827, 0.988, 1.0], // 3 Property (#7dd3fc)
  [0.204, 0.827, 0.600, 1.0], // 4 StringLit (#34d399)
  [0.984, 0.749, 0.141, 1.0], // 5 NumberLit (#fbbf24)
  [0.984, 0.573, 0.235, 1.0], // 6 ColorLit (#fb923c)
  [0.176, 0.831, 0.749, 1.0], // 7 TokenRef (#2dd4bf)
  [0.980, 0.800, 0.082, 1.0], // 8 Selector (#facc15)
  [0.984, 0.443, 0.522, 1.0], // 9 EventName (#fb7185)
  [0.290, 0.871, 0.502, 1.0], // 10 Assertion (#4ade80)
  [0.460, 0.530, 0.630, 1.0], // 11 Comment (#7587a0, >= 5.1:1 on #070d1a)
  [0.640, 0.710, 0.800, 1.0], // 12 Operator
];

const SYNTAX_LIGHT = [
  [0.059, 0.090, 0.165, 1.0], // 0 Plain
  [0.494, 0.133, 0.808, 1.0], // 1 Keyword (#7e22ce)
  [0.008, 0.440, 0.680, 1.0], // 2 Construct (#0270ad)
  [0.012, 0.370, 0.580, 1.0], // 3 Property (#035e94)
  [0.016, 0.450, 0.320, 1.0], // 4 StringLit (#047352)
  [0.650, 0.300, 0.020, 1.0], // 5 NumberLit (#a64d05)
  [0.720, 0.235, 0.045, 1.0], // 6 ColorLit (#b83c0b)
  [0.045, 0.440, 0.410, 1.0], // 7 TokenRef (#0b7069)
  [0.580, 0.340, 0.020, 1.0], // 8 Selector (#945705)
  [0.745, 0.071, 0.235, 1.0], // 9 EventName (#be123c)
  [0.065, 0.470, 0.215, 1.0], // 10 Assertion (#117837)
  [0.278, 0.333, 0.412, 1.0], // 11 Comment (#475569)
  [0.220, 0.275, 0.355, 1.0], // 12 Operator
];

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

function syntaxColor(kind, lightMix) {
  const k = kind >= 0 && kind < SYNTAX_DARK.length ? kind : 0;
  return lerpCol(SYNTAX_DARK[k], SYNTAX_LIGHT[k], lightMix);
}

// =========================================================================
// UTF-8 Byte <-> JS UTF-16 Index Mapping (Exact, O(1) ASCII fast-path)
// =========================================================================
function buildUtf8Maps(str) {
  let isAscii = true;
  for (let i = 0; i < str.length; i++) {
    if (str.charCodeAt(i) >= 0x80) {
      isAscii = false;
      break;
    }
  }
  if (isAscii) {
    return {
      isAscii: true,
      byteLen: str.length,
      jsToByte(idx) {
        return Math.max(0, Math.min(str.length, idx | 0));
      },
      byteToJs(b) {
        return Math.max(0, Math.min(str.length, b | 0));
      },
    };
  }
  const jsToB = new Int32Array(str.length + 1);
  let bOff = 0;
  for (let i = 0; i < str.length; ) {
    jsToB[i] = bOff;
    const cp = str.codePointAt(i);
    const cu = cp > 0xffff ? 2 : 1;
    const bl = cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
    if (cu === 2) jsToB[i + 1] = bOff;
    bOff += bl;
    i += cu;
  }
  jsToB[str.length] = bOff;

  const bToJs = new Int32Array(bOff + 1);
  let lastJs = 0;
  for (let i = 0; i < str.length; ) {
    const b0 = jsToB[i];
    const cp = str.codePointAt(i);
    const cu = cp > 0xffff ? 2 : 1;
    const b1 = jsToB[i + cu];
    for (let b = b0; b < b1; b++) bToJs[b] = i;
    lastJs = i + cu;
    i += cu;
  }
  bToJs[bOff] = lastJs;

  return {
    isAscii: false,
    byteLen: bOff,
    jsToByte(idx) {
      const c = Math.max(0, Math.min(str.length, idx | 0));
      return jsToB[c];
    },
    byteToJs(b) {
      const c = Math.max(0, Math.min(bOff, b | 0));
      return bToJs[c];
    },
  };
}

function truncateUtf8ToCap(str, capBytes) {
  const bytes = encoder.encode(String(str));
  if (bytes.length <= capBytes) return bytes;
  let len = capBytes;
  while (len > 0 && (bytes[len - 1] & 0xc0) === 0x80) {
    let start = len - 1;
    while (start > 0 && (bytes[start] & 0xc0) === 0x80) start--;
    const lead = bytes[start];
    const expected =
      lead < 0x80 ? 1 : (lead & 0xe0) === 0xc0 ? 2 : (lead & 0xf0) === 0xe0 ? 3 : 4;
    if (start + expected <= len) break;
    len = start;
  }
  if (len > 0 && (bytes[len - 1] & 0xc0) === 0xc0) len -= 1;
  return bytes.subarray(0, len);
}

// =========================================================================
// VS Code Snippet Expander ($1, ${1:default}, $0)
// =========================================================================
function expandSnippet(snippet) {
  const s = String(snippet || '');
  let out = '';
  const stops = [];
  let i = 0;
  while (i < s.length) {
    if (s[i] === '$' && i + 1 < s.length) {
      if (s[i + 1] === '{') {
        let j = i + 2;
        let num = 0;
        while (j < s.length && s[j] >= '0' && s[j] <= '9') {
          num = num * 10 + (s.charCodeAt(j) - 48);
          j++;
        }
        if (j < s.length && s[j] === ':') {
          j++;
          const phStart = j;
          while (j < s.length && s[j] !== '}') j++;
          const ph = s.slice(phStart, j);
          const relStart = out.length;
          out += ph;
          stops.push([num, relStart, out.length]);
          i = Math.min(s.length, j + 1);
          continue;
        }
      } else if (s[i + 1] >= '0' && s[i + 1] <= '9') {
        const num = s.charCodeAt(i + 1) - 48;
        stops.push([num, out.length, out.length]);
        i += 2;
        continue;
      }
    }
    out += s[i++];
  }
  stops.sort((a, b) => {
    const ka = a[0] === 0 ? 1e9 : a[0];
    const kb = b[0] === 0 ? 1e9 : b[0];
    return ka - kb || a[1] - b[1];
  });
  return { text: out, tabstops: stops.map((t) => [t[1], t[2]]) };
}

// Deterministic fallback source formatter (mirrors Rust format_dsl_source)
function formatDslFallback(src) {
  const rawLines = String(src || '').replace(/\r\n/g, '\n').split('\n');
  let depth = 0;
  const out = [];
  let prevBlank = false;
  for (const raw of rawLines) {
    const trimmed = raw.trim();
    if (!trimmed) {
      if (!prevBlank && out.length > 0) out.push('');
      prevBlank = true;
      continue;
    }
    prevBlank = false;
    let leadClose = 0;
    while (leadClose < trimmed.length && trimmed[leadClose] === '}') leadClose++;
    const lineDepth = Math.max(0, depth - leadClose);
    out.push('    '.repeat(lineDepth) + trimmed);
    let inStr = false;
    let esc = false;
    for (let i = 0; i < trimmed.length; i++) {
      const ch = trimmed[i];
      if (!inStr && ch === '/' && trimmed[i + 1] === '/') break;
      if (inStr) {
        if (esc) esc = false;
        else if (ch === '\\') esc = true;
        else if (ch === '"') inStr = false;
        continue;
      }
      if (ch === '"') inStr = true;
      else if (ch === '{') depth++;
      else if (ch === '}') depth = Math.max(0, depth - 1);
    }
  }
  while (out.length > 0 && out[out.length - 1] === '') out.pop();
  return out.join('\n') + '\n';
}

// URL Share Encode / Decode (#src=<deflate-raw-base64url>)
async function encodeSharePayload(text) {
  const raw = encoder.encode(text);
  if (typeof CompressionStream === 'function') {
    try {
      const cs = new CompressionStream('deflate-raw');
      const stream = new Blob([raw]).stream().pipeThrough(cs);
      const ab = await new Response(stream).arrayBuffer();
      const bytes = new Uint8Array(ab);
      let bin = '';
      for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
      return 'z:' + btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
    } catch (_) {}
  }
  let bin = '';
  for (let i = 0; i < raw.length; i++) bin += String.fromCharCode(raw[i]);
  return 'p:' + btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

async function decodeSharePayload(token) {
  if (!token || token.length < 3) return null;
  const mode = token.slice(0, 2);
  let b64 = token.slice(2).replace(/-/g, '+').replace(/_/g, '/');
  while (b64.length % 4) b64 += '=';
  try {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    if (mode === 'z:' && typeof DecompressionStream === 'function') {
      const ds = new DecompressionStream('deflate-raw');
      const stream = new Blob([bytes]).stream().pipeThrough(ds);
      const ab = await new Response(stream).arrayBuffer();
      return decoder.decode(new Uint8Array(ab));
    }
    if (mode === 'p:') return decoder.decode(bytes);
  } catch (_) {}
  return null;
}

// =========================================================================
// Procedural 0-Byte Z-Buffer 3D Mesh & Splat Generators (Preview Stage)
// =========================================================================
function mat4Mul(a, b) {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      o[c * 4 + r] =
        a[r] * b[c * 4] +
        a[4 + r] * b[c * 4 + 1] +
        a[8 + r] * b[c * 4 + 2] +
        a[12 + r] * b[c * 4 + 3];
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
  const zl = Math.hypot(zx, zy, zz) || 1;
  zx /= zl; zy /= zl; zz /= zl;
  let xx = up[1] * zz - up[2] * zy;
  let xy = up[2] * zx - up[0] * zz;
  let xz = up[0] * zy - up[1] * zx;
  const xl = Math.hypot(xx, xy, xz) || 1;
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

function mat4RotYX(ry, rx) {
  const cy = Math.cos(ry), sy = Math.sin(ry);
  const cx = Math.cos(rx), sx = Math.sin(rx);
  return [
    cy, sy * sx, sy * cx,
    0, cx, -sx,
    -sy, cy * sx, cy * cx,
  ];
}

function buildSphereTris(segU = 18, segV = 12) {
  const tris = [];
  const pt = (u, v) => {
    const th = u * Math.PI * 2;
    const ph = v * Math.PI;
    const sp = Math.sin(ph);
    return [sp * Math.cos(th), Math.cos(ph), sp * Math.sin(th)];
  };
  for (let iv = 0; iv < segV; iv++) {
    const v0 = iv / segV, v1 = (iv + 1) / segV;
    for (let iu = 0; iu < segU; iu++) {
      const u0 = iu / segU, u1 = (iu + 1) / segU;
      const p00 = pt(u0, v0), p10 = pt(u1, v0), p11 = pt(u1, v1), p01 = pt(u0, v1);
      if (iv > 0) tris.push([p00, p00, p10, p10, p11, p11]);
      if (iv < segV - 1) tris.push([p00, p00, p11, p11, p01, p01]);
    }
  }
  return tris;
}

function buildTorusTris(R = 0.68, r = 0.26, segU = 24, segV = 12) {
  const tris = [];
  const evalPt = (u, v) => {
    const tu = u * Math.PI * 2;
    const tv = v * Math.PI * 2;
    const cu = Math.cos(tu), su = Math.sin(tu);
    const cv = Math.cos(tv), sv = Math.sin(tv);
    const rad = R + r * cv;
    return [
      [rad * cu, r * sv, rad * su],
      [cv * cu, sv, cv * su],
    ];
  };
  for (let iu = 0; iu < segU; iu++) {
    const u0 = iu / segU, u1 = (iu + 1) / segU;
    for (let iv = 0; iv < segV; iv++) {
      const v0 = iv / segV, v1 = (iv + 1) / segV;
      const [p00, n00] = evalPt(u0, v0);
      const [p10, n10] = evalPt(u1, v0);
      const [p11, n11] = evalPt(u1, v1);
      const [p01, n01] = evalPt(u0, v1);
      tris.push([p00, n00, p10, n10, p11, n11]);
      tris.push([p00, n00, p11, n11, p01, n01]);
    }
  }
  return tris;
}

function buildBoxTris(hx = 0.72, hy = 0.72, hz = 0.72) {
  const faces = [
    [[0, 0, 1], [-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
    [[0, 0, -1], [hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]],
    [[1, 0, 0], [hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]],
    [[-1, 0, 0], [-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]],
    [[0, 1, 0], [-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]],
    [[0, -1, 0], [-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [-hx, -hy, hz]],
  ];
  const tris = [];
  for (const [n, a, b, c, d] of faces) {
    tris.push([a, n, b, n, c, n]);
    tris.push([a, n, c, n, d, n]);
  }
  return tris;
}

function buildSuperquadricTris(e1 = 0.55, e2 = 0.55, segU = 18, segV = 12) {
  const spow = (x, p) => Math.sign(x) * Math.pow(Math.max(1e-6, Math.abs(x)), p);
  const pt = (u, v) => {
    const th = (u - 0.5) * Math.PI * 2;
    const ph = (v - 0.5) * Math.PI;
    const cp = Math.cos(ph), sp = Math.sin(ph);
    const ct = Math.cos(th), st = Math.sin(th);
    const x = spow(cp, e1) * spow(ct, e2) * 0.85;
    const y = spow(sp, e1) * 0.85;
    const z = spow(cp, e1) * spow(st, e2) * 0.85;
    const nx = spow(cp, 2 - e1) * spow(ct, 2 - e2);
    const ny = spow(sp, 2 - e1);
    const nz = spow(cp, 2 - e1) * spow(st, 2 - e2);
    const nl = Math.hypot(nx, ny, nz) || 1;
    return [[x, y, z], [nx / nl, ny / nl, nz / nl]];
  };
  const tris = [];
  for (let iv = 0; iv < segV; iv++) {
    const v0 = iv / segV, v1 = (iv + 1) / segV;
    for (let iu = 0; iu < segU; iu++) {
      const u0 = iu / segU, u1 = (iu + 1) / segU;
      const [p00, n00] = pt(u0, v0);
      const [p10, n10] = pt(u1, v0);
      const [p11, n11] = pt(u1, v1);
      const [p01, n01] = pt(u0, v1);
      tris.push([p00, n00, p10, n10, p11, n11]);
      tris.push([p00, n00, p11, n11, p01, n01]);
    }
  }
  return tris;
}

const MESH_SPHERE = buildSphereTris();
const MESH_TORUS = buildTorusTris();
const MESH_BOX = buildBoxTris();
const MESH_CAPSULE = buildSuperquadricTris(0.85, 0.95);
const MESH_SUPERQ = buildSuperquadricTris(0.45, 0.45);

function draw3DMeshInScreenRect(gl, mesh, cx, cy, halfW, halfH, col, ry, rx, timeSec, shaderKind = 4, wireForce = 0.0) {
  const rot = mat4RotYX(ry, rx);
  const rad = Math.max(8, Math.min(halfW, halfH));
  const sorted = [];
  for (let i = 0; i < mesh.length; i++) {
    const [a, na, b, nb, c, nc] = mesh[i];
    const tx = (p) => [
      rot[0] * p[0] + rot[3] * p[1] + rot[6] * p[2],
      rot[1] * p[0] + rot[4] * p[1] + rot[7] * p[2],
      rot[2] * p[0] + rot[5] * p[1] + rot[8] * p[2],
    ];
    const ra = tx(a), rb = tx(b), rc = tx(c);
    const rna = tx(na), rnb = tx(nb), rnc = tx(nc);
    // Backface cull in view space (view looks along -Z, front has z-cross > 0)
    const ex1 = rb[0] - ra[0], ey1 = rb[1] - ra[1];
    const ex2 = rc[0] - ra[0], ey2 = rc[1] - ra[1];
    if (ex1 * ey2 - ey1 * ex2 < -0.002 && wireForce < 0.5) continue;
    const cz = (ra[2] + rb[2] + rc[2]) / 3;
    sorted.push({ cz, ra, rb, rc, rna, rnb, rnc });
  }
  sorted.sort((u, v) => u.cz - v.cz);
  if (sorted.length === 0) return;

  const verts = sorted.length * 3;
  const buf = new Float32Array(verts * 15);
  let ptr = 0;
  for (let i = 0; i < sorted.length; i++) {
    const t = sorted[i];
    const pts = [
      [t.ra, t.rna, [1, 0, 0]],
      [t.rb, t.rnb, [0, 1, 0]],
      [t.rc, t.rnc, [0, 0, 1]],
    ];
    for (let k = 0; k < 3; k++) {
      const p = pts[k][0], n = pts[k][1], bary = pts[k][2];
      // Screen-space projected coordinates for ortho MVP
      const sx = cx + p[0] * rad;
      const sy = cy - p[1] * rad;
      const sz = p[2] * rad;
      buf[ptr++] = sx;
      buf[ptr++] = sy;
      buf[ptr++] = sz;
      buf[ptr++] = n[0];
      buf[ptr++] = n[1];
      buf[ptr++] = n[2];
      buf[ptr++] = col[0];
      buf[ptr++] = col[1];
      buf[ptr++] = col[2];
      buf[ptr++] = col[3];
      buf[ptr++] = bary[0];
      buf[ptr++] = bary[1];
      buf[ptr++] = bary[2];
      buf[ptr++] = shaderKind;
      buf[ptr++] = 1.0;
    }
  }
  const ortho = new Float32Array([
    2 / gl.cssW, 0, 0, 0,
    0, -2 / gl.cssH, 0, 0,
    0, 0, 0.001, 0,
    -1, 1, 0, 1,
  ]);
  gl.draw3DTris(buf, verts, ortho, [cx, cy, 420], timeSec, wireForce);
}

// Procedural anisotropic 2D Gaussian splat manifold for splat_view / data_splat entities
function buildEntitySplatCloud(seedHash, timeSec, count = 260) {
  let seed = 0x9e3779b9;
  for (let i = 0; i < seedHash.length; i++) {
    seed = (Math.imul(seed ^ seedHash.charCodeAt(i), 2654435761) >>> 0);
  }
  const rnd = () => {
    seed = (seed + 0x6d2b79f5) >>> 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const yaw = timeSec * 0.42;
  const pitch = 0.36;
  const cy = Math.cos(yaw), sy = Math.sin(yaw);
  const cp = Math.cos(pitch), sp = Math.sin(pitch);
  const plateW = 320;
  const plateH = 200;
  const items = [];
  for (let i = 0; i < count; i++) {
    const cluster = i % 3;
    const u = rnd() * Math.PI * 2;
    const v = (rnd() - 0.5) * 2.0;
    let x3, y3, z3, col;
    if (cluster === 0) {
      // Toroidal analytical density ribbon (cyan -> emerald)
      const rad = 0.82 + 0.24 * Math.cos(u * 2);
      x3 = rad * Math.cos(u);
      y3 = 0.34 * Math.sin(u * 3) + v * 0.14;
      z3 = rad * Math.sin(u);
      col = [0.20, 0.78, 0.96];
    } else if (cluster === 1) {
      // Inner Stiefel PCA cluster (emerald -> teal)
      const rr = 0.48 * Math.cbrt(rnd());
      x3 = rr * Math.cos(u) * Math.sqrt(1 - v * v * 0.6);
      y3 = rr * v * 0.85;
      z3 = rr * Math.sin(u) * Math.sqrt(1 - v * v * 0.6);
      col = [0.22, 0.86, 0.62];
    } else {
      // Orbital resonance peaks (amber -> rose)
      const rad = 1.05 + v * 0.12;
      x3 = rad * Math.cos(u + 0.8);
      y3 = -0.35 * Math.cos(u * 2);
      z3 = rad * Math.sin(u + 0.8);
      col = [0.96, 0.64, 0.12];
    }
    const rx = x3 * cy - z3 * sy;
    const rz0 = x3 * sy + z3 * cy;
    const ry = y3 * cp - rz0 * sp;
    const rz = y3 * sp + rz0 * cp;
    const persp = 2.4 / (2.9 - rz * 0.65);
    const px = plateW * 0.5 + rx * 86 * persp;
    const py = plateH * 0.5 - ry * 78 * persp;
    const sx = (4.2 + rnd() * 7.5) * persp;
    const syS = (2.1 + rnd() * 3.6) * persp;
    const th = u + yaw * 0.6;
    const a = Math.max(0.28, Math.min(0.88, 0.42 + (rz + 1.1) * 0.22));
    items.push({ rz, px, py, sx, syS, th, col, a });
  }
  items.sort((a, b) => a.rz - b.rz);
  const out = new Float32Array(items.length * 9);
  for (let i = 0; i < items.length; i++) {
    const s = items[i];
    const o = i * 9;
    out[o] = s.px;
    out[o + 1] = s.py;
    out[o + 2] = s.sx;
    out[o + 3] = s.syS;
    out[o + 4] = s.th;
    out[o + 5] = s.col[0];
    out[o + 6] = s.col[1];
    out[o + 7] = s.col[2];
    out[o + 8] = s.a;
  }
  return { buf: out, count: items.length, plateW, plateH };
}

// =========================================================================
// Multi-Hardware Projection Rasterizers (OLED 128x64 1-Bit & Braille 80x24)
// =========================================================================
function rasterizeEntitiesToOled128x64(entities, designW, designH) {
  const vram = new Uint8Array(16 * 64);
  const setPx = (x, y) => {
    const ix = x | 0, iy = y | 0;
    if (ix < 0 || ix >= 128 || iy < 0 || iy >= 64) return;
    vram[iy * 16 + (ix >> 3)] |= 1 << (7 - (ix & 7));
  };
  const strokeRect = (x0, y0, w, h) => {
    const x1 = Math.min(127, Math.round(x0 + w));
    const y1 = Math.min(63, Math.round(y0 + h));
    const xa = Math.max(0, Math.round(x0));
    const ya = Math.max(0, Math.round(y0));
    for (let x = xa; x <= x1; x++) { setPx(x, ya); setPx(x, y1); }
    for (let y = ya; y <= y1; y++) { setPx(xa, y); setPx(x1, y); }
  };
  const fillRect = (x0, y0, w, h) => {
    const x1 = Math.min(127, Math.round(x0 + w));
    const y1 = Math.min(63, Math.round(y0 + h));
    const xa = Math.max(0, Math.round(x0));
    const ya = Math.max(0, Math.round(y0));
    for (let y = ya; y <= y1; y++) {
      for (let x = xa; x <= x1; x++) setPx(x, y);
    }
  };
  const sx = 124 / Math.max(1, designW);
  const sy = 60 / Math.max(1, designH);
  strokeRect(0, 0, 127, 63);
  for (const e of entities) {
    const x = 2 + e.x * sx;
    const y = 2 + e.y * sy;
    const w = Math.max(3, e.w * sx);
    const h = Math.max(2, e.h * sy);
    if (e.kind === 'sphere' || e.kind === 'torus') {
      const cx = x + w * 0.5, cy = y + h * 0.5;
      const r = Math.max(2, Math.min(w, h) * 0.48);
      for (let a = 0; a < 36; a++) {
        const th = (a / 36) * Math.PI * 2;
        setPx(cx + Math.cos(th) * r, cy + Math.sin(th) * r);
        if (e.kind === 'torus') setPx(cx + Math.cos(th) * r * 0.5, cy + Math.sin(th) * r * 0.5);
      }
    } else if (e.kind === 'button' || e.kind === 'badge') {
      fillRect(x, y, w, h);
    } else if (e.kind === 'switch') {
      strokeRect(x, y, w, h);
      const kx = e.checked ? x + w - h + 1 : x + 1;
      fillRect(kx, y + 1, Math.max(2, h - 2), Math.max(2, h - 2));
    } else {
      strokeRect(x, y, w, h);
    }
  }
  return vram;
}

function rasterizeEntitiesToBrailleDots160x96(entities, designW, designH) {
  const W = 160, H = 96;
  const dots = new Uint8Array(W * H);
  const put = (x, y) => {
    const ix = x | 0, iy = y | 0;
    if (ix >= 0 && ix < W && iy >= 0 && iy < H) dots[iy * W + ix] = 1;
  };
  const sx = (W - 6) / Math.max(1, designW);
  const sy = (H - 6) / Math.max(1, designH);
  // Subtle outer terminal viewport frame
  for (let x = 1; x < W - 1; x += 2) { put(x, 1); put(x, H - 2); }
  for (let y = 1; y < H - 1; y += 2) { put(1, y); put(W - 2, y); }
  for (const e of entities) {
    const x0 = Math.round(3 + e.x * sx);
    const y0 = Math.round(3 + e.y * sy);
    const x1 = Math.min(W - 2, Math.round(x0 + Math.max(3, e.w * sx)));
    const y1 = Math.min(H - 2, Math.round(y0 + Math.max(3, e.h * sy)));
    if (e.kind === 'sphere' || e.kind === 'torus') {
      const cx = (x0 + x1) * 0.5, cy = (y0 + y1) * 0.5;
      const r = Math.max(2.5, Math.min(x1 - x0, y1 - y0) * 0.48);
      for (let a = 0; a < 48; a++) {
        const th = (a / 48) * Math.PI * 2;
        put(cx + Math.cos(th) * r, cy + Math.sin(th) * r);
        if (e.kind === 'torus') put(cx + Math.cos(th) * r * 0.52, cy + Math.sin(th) * r * 0.52);
      }
    } else if (e.kind === 'line') {
      const ym = Math.round((y0 + y1) * 0.5);
      for (let x = x0; x <= x1; x++) put(x, ym);
    } else {
      for (let x = x0; x <= x1; x++) { put(x, y0); put(x, y1); }
      for (let y = y0; y <= y1; y++) { put(x0, y); put(x1, y); }
      if (e.kind === 'button' || e.kind === 'badge' || (e.kind === 'switch' && e.checked)) {
        for (let y = y0 + 2; y < y1 - 1; y += 2) {
          for (let x = x0 + 2; x < x1 - 1; x += 2) put(x, y);
        }
      }
    }
  }
  return { W, H, dots };
}

// =========================================================================
// Main Pure-Vector WebGL2 Live DSL IDE Application Controller
// =========================================================================
class VectorUxDslIdeApp {
  constructor(opts) {
    this.canvas = opts.canvas;
    this.vuxBase = opts.vuxBase;
    this.wasmCandidates = opts.wasmCandidates;
    this.portalHomeHref = opts.portalHomeHref || '../';

    this.fontBank = null;
    this.gl = null;
    this.ex = null;
    this.wasmUrl = '';
    this.wasmImportsCount = 0;
    this.hasSnapshotAbi = false;

    this.glContextLost = false;
    this.contextRestoreCount = 0;
    this.animTime = 0;
    this.lastTs = performance.now();
    this.lastRenderMs = 0;
    this.frameCount = 0;
    this.caretResetTime = 0;
    this.lastUiTris = 0;

    // Theme & X-Ray State (Obsidian default, smooth animated interpolation)
    const qp = new URLSearchParams(window.location.search);
    let savedTheme = null;
    try { savedTheme = localStorage.getItem('vux_docs_theme'); } catch (_) {}
    const qTheme = qp.get('theme');
    this.theme = qTheme === 'light' || (!qTheme && savedTheme === 'light') ? 'light' : 'dark';
    this.lightMix = this.theme === 'light' ? 1.0 : 0.0;
    this.lightTarget = this.lightMix;

    const qx = qp.get('xray');
    const initPct = qx !== null && !Number.isNaN(Number(qx)) ? Math.max(0, Math.min(100, Number(qx))) : 0;
    this.xrayOn = initPct > 0;
    this.revealPct = initPct;
    this.revealTarget = initPct;
    this.lastNonZeroPct = initPct > 0 ? initPct : 50;

    // Layout & Pane State
    this.splitRatio = 0.52;
    this.drawerOpen = true;
    this.drawerHeight = 168;
    this.drawerTab = 0; // 0=Problems, 1=EquationVM, 2=Inspector, 3=Scopes&Events
    this.drawerScrollY = 0;
    this.drawerScrollTarget = 0;
    this.mobilePane = 0; // 0=Split, 1=Code, 2=Preview
    this.mobileMenuOpen = false;

    // Interactive Tool Popovers & Modes
    this.presetGalleryOpen = false;
    this.viewportMenuOpen = false;
    this.shareMenuOpen = false;
    this.viewportMode = 'design';
    this.inspectMode = false;
    this.inspectedEntityId = '';
    this.hoveredPreviewEntityId = '';
    this.orbitYaw = 0.38;
    this.orbitPitch = 0.28;

    // Editor Buffer State (Authoritative JS buffer synced to WASM)
    this.source = '';
    this.utf8Maps = buildUtf8Maps('');
    this.lines = [{ text: '', start: 0, end: 0, byteStart: 0, byteEnd: 0 }];
    this.cursor = 0;
    this.anchor = 0;
    this.goalCol = null;
    this.undoStack = [];
    this.redoStack = [];
    this.lastEditTs = 0;
    this.lastEditKind = '';
    this.clipboardFallback = '';
    this.tabstops = [];
    this.tabstopIdx = 0;

    // Editor Scroll State
    this.scrollY = 0;
    this.scrollYTarget = 0;
    this.scrollX = 0;
    this.scrollXTarget = 0;
    this.codeFontPx = 13.0;
    this.lineH = 20.0;
    this.charW = 7.8;

    // Autocomplete & Hover State (NEVER unsolicited!)
    this.acOpen = false;
    this.acSelected = 0;
    this.acLine = -1;
    this.hoverEditorByte = -1;
    this.hoverTimer = null;
    this.hoverPos = { x: 0, y: 0 };
    this.hoverDiag = null;
    this.hoverDoc = null;

    // Snapshot & Status State
    this.snapshot = null;
    this.legacyStatus = null;
    this.presetIndex = 0;
    this.revision = 1;
    this.renderMode = 0; // 0=Solid, 1=Wire, 2=X-Ray
    this.switchAnimMap = new Map(); // id -> animated 0..1 knob position
    this.toast = { text: '', until: 0, isErr: false };

    // Pointer & Drag State
    this.pointerX = -1000;
    this.pointerY = -1000;
    this.dragMode = null; // 'select' | 'split' | 'drawer' | 'curtain' | 'xraySlider' | 'edVScroll' | 'orbit'
    this.dragMeta = null;
    this.lastClickTs = 0;
    this.lastClickCount = 0;
    this.lastClickPos = { x: 0, y: 0 };
    this.topSliderTrack = { x: 0, y: 0, w: 66, h: 26 };

    // Per-frame hit registry & layout cache
    this.hits = [];
    this.layout = null;
    this.previewStage = { x: 0, y: 0, w: 640, h: 520, originX: 0, scale: 1, designW: 640, designH: 520 };

    // Opt-in + Zero-URL-Flag Lazy Discovery DIR-07 Browser Semantic Accessibility & IME Bridge v2
    this.compatA11y = isCompatA11yRequested();
    this.a11yBridge = null;
    this.enableCompatA11y = (opts = {}) => {
      if (this.a11yBridge) {
        if (opts.spatialBounds !== undefined) {
          this.a11yBridge.setSpatialBoundsEnabled(Boolean(opts.spatialBounds));
        }
        return this.a11yBridge.getStatus();
      }
      this.compatA11y = true;
      this.a11yBridge = new VuxBrowserA11yBridge({
        activationReason: opts.reason || 'lazy_trigger',
        spatialBounds: opts.spatialBounds ?? isSpatialBoundsRequested(),
        onAction: (id, actionKind, value) => {
          if (actionKind === 2 && id === 'ide-editor-input') {
            if (value) this.insertText(String(value), 'type');
            return;
          }
          const hit = this.hits.find((h) => String(h.id) === String(id));
          if (!hit) return;
          if (actionKind === 1 && typeof hit.onClick === 'function') {
            hit.onClick({ ctrlKey: false, metaKey: false, button: 0 }, hit.x + hit.w * 0.5, hit.y + hit.h * 0.5);
          }
        },
        onIme: ({ phase, text }) => {
          if (phase === 2 && text) {
            this.insertText(String(text), 'type');
          }
        },
      }).mount(document.body);
      return this.a11yBridge.getStatus();
    };
    if (this.compatA11y) {
      this.enableCompatA11y({ reason: 'url_compat', spatialBounds: isSpatialBoundsRequested() });
    }
    installLazyA11yTrigger(this.canvas, (info) => this.enableCompatA11y(info));
  }

  async init() {
    // Load Slug Font Bank and compile WASM32 asynchronously in parallel (zero sync stall!)
    const [fontBank, wasmLoaded] = await Promise.all([
      new VuxFontBank().load(`${this.vuxBase}vux-slug-fonts.vuxf`),
      this._loadWasmAsync(),
    ]);
    this.fontBank = fontBank;
    this.ex = wasmLoaded.instance.exports;
    this.wasmUrl = wasmLoaded.url;
    this.wasmImportsCount = wasmLoaded.importsCount;
    this.hasSnapshotAbi =
      typeof this.ex.wasm_dsl_ide_sync_snapshot === 'function' &&
      typeof this.ex.wasm_dsl_ide_snapshot_json_ptr === 'function' &&
      typeof this.ex.wasm_dsl_ide_snapshot_json_len === 'function';

    this.gl = new VuxWebGlEngine(this.canvas, this.fontBank);
    this.gl.lightMix = this.lightMix;
    this.gl.revealRatio = this.revealPct / 100.0;
    this.charW = Math.max(6.5, this.fontBank.measureWidth('M', FONT_MONO, this.codeFontPx));

    this.ex.wasm_dsl_ide_init(this.gl.depthBits, this.wasmImportsCount);

    // Determine initial preset or shared URL #src=
    const qp = new URLSearchParams(window.location.search);
    const qPreset = qp.get('preset');
    const hash = window.location.hash || '';
    let sharedSrc = null;
    if (hash.startsWith('#src=')) {
      sharedSrc = await decodeSharePayload(hash.slice(5));
    }

    if (sharedSrc) {
      this._setBufferInternal(sharedSrc, 0, 0, false);
      this._syncToWasm(false);
      this.showToast('Loaded shared .vuxdsl snapshot');
    } else if (qPreset !== null && !Number.isNaN(Number(qPreset))) {
      this.loadPreset(Number(qPreset));
    } else {
      const initSrc = this._readWasmSource();
      this._setBufferInternal(initSrc, 0, 0, false);
      this._syncToWasm(false);
    }

    this._bindEvents();
    this.drawFrame(0);
    this._exposeE2EApi();
    requestAnimationFrame((now) => this._rafLoop(now));
  }

  async _loadWasmAsync() {
    let lastErr = null;
    for (const url of this.wasmCandidates) {
      try {
        const resp = await fetch(url, { cache: 'no-store' });
        if (!resp.ok) {
          lastErr = new Error(`HTTP ${resp.status} for ${url}`);
          continue;
        }
        const bytes = await resp.arrayBuffer();
        const mod = await WebAssembly.compile(bytes);
        const imports = WebAssembly.Module.imports(mod);
        if (imports.length !== 0) {
          throw new Error(`DIR-02 violation: expected 0 WASM imports, got ${imports.length}`);
        }
        const instance = await WebAssembly.instantiate(mod, {});
        return { instance, url, importsCount: imports.length };
      } catch (e) {
        lastErr = e;
      }
    }
    throw lastErr || new Error('Failed to load vux_wasm_shim.wasm');
  }

  _readWasmStr(ptr, len) {
    if (!len) return '';
    return decoder.decode(new Uint8Array(this.ex.memory.buffer, ptr, len));
  }

  _readWasmSource() {
    const ptr = this.ex.wasm_dsl_ide_src_ptr();
    const len = this.ex.wasm_dsl_ide_src_len();
    return this._readWasmStr(ptr, len);
  }

  _rebuildLines() {
    this.utf8Maps = buildUtf8Maps(this.source);
    const lines = [];
    const src = this.source;
    let start = 0;
    for (let i = 0; i <= src.length; i++) {
      if (i === src.length || src.charCodeAt(i) === 10) {
        const rawEnd = i > start && src.charCodeAt(i - 1) === 13 ? i - 1 : i;
        lines.push({
          text: src.slice(start, rawEnd),
          start,
          end: rawEnd,
          byteStart: this.utf8Maps.jsToByte(start),
          byteEnd: this.utf8Maps.jsToByte(rawEnd),
        });
        start = i + 1;
      }
    }
    if (lines.length === 0) {
      lines.push({ text: '', start: 0, end: 0, byteStart: 0, byteEnd: 0 });
    }
    this.lines = lines;
  }

  _setBufferInternal(newText, cursor, anchor, pushUndo, editKind = 'edit') {
    const clean = String(newText).replace(/\r\n/g, '\n');
    if (pushUndo && clean !== this.source) {
      const now = performance.now();
      const canCoalesce =
        this.undoStack.length > 0 &&
        editKind === 'type' &&
        this.lastEditKind === 'type' &&
        now - this.lastEditTs < 380;
      if (!canCoalesce) {
        if (this.undoStack.length >= 128) this.undoStack.shift();
        this.undoStack.push({ text: this.source, cursor: this.cursor, anchor: this.anchor });
      }
      this.redoStack.length = 0;
      this.lastEditTs = now;
      this.lastEditKind = editKind;
    }
    this.source = clean;
    this.cursor = Math.max(0, Math.min(clean.length, cursor | 0));
    this.anchor = Math.max(0, Math.min(clean.length, anchor | 0));
    this._rebuildLines();
    this.caretResetTime = this.animTime;
  }

  _syncToWasm(forceAc = false, stageSrc = true) {
    const ex = this.ex;
    const cap = ex.wasm_dsl_ide_src_cap();
    const curByte = this.utf8Maps.jsToByte(this.cursor);
    if (stageSrc) {
      const encoded = truncateUtf8ToCap(this.source, cap);
      const srcPtr = ex.wasm_dsl_ide_src_ptr();
      new Uint8Array(ex.memory.buffer, srcPtr, encoded.length).set(encoded);
      // If source was truncated by 64 KiB cap, reflect exact truncated UTF-8 buffer back!
      if (encoded.length < this.utf8Maps.byteLen) {
        this.source = decoder.decode(encoded);
        this._rebuildLines();
        this.cursor = Math.min(this.cursor, this.source.length);
        this.anchor = Math.min(this.anchor, this.source.length);
      }
      const clampedCur = Math.min(this.utf8Maps.jsToByte(this.cursor), encoded.length);
      ex.wasm_dsl_ide_set_source(encoded.length, clampedCur);
    }

    if (this.hasSnapshotAbi) {
      const hoverArg = this.hoverEditorByte >= 0 ? this.hoverEditorByte : -1;
      const clampedCur = this.utf8Maps.jsToByte(this.cursor);
      ex.wasm_dsl_ide_sync_snapshot(clampedCur, hoverArg, forceAc ? 1 : 0);
      this._readSnapshotFromWasm();
    } else {
      if (forceAc) ex.wasm_dsl_ide_key_down(KEYS.CTRL_SPACE);
      ex.wasm_dsl_ide_render_frame(this.gl.cssW, this.gl.cssH, 0.016);
      this._readLegacyStatusFallback();
    }
    this.revision = this.snapshot?.revision || (this.revision + 1);
  }

  _readSnapshotFromWasm() {
    const ptr = this.ex.wasm_dsl_ide_snapshot_json_ptr();
    const len = this.ex.wasm_dsl_ide_snapshot_json_len();
    if (!len) return;
    try {
      const snap = JSON.parse(this._readWasmStr(ptr, len));
      this.snapshot = snap;
      this.presetIndex = snap.preset_index ?? this.presetIndex;
      this.revision = snap.revision ?? this.revision;
      if (snap.hover) this.hoverDoc = snap.hover;
      // Sync legacy status JSON if needed
      const sPtr = this.ex.wasm_dsl_ide_status_json_ptr();
      const sLen = this.ex.wasm_dsl_ide_status_json_len();
      if (sLen > 0) {
        try { this.legacyStatus = JSON.parse(this._readWasmStr(sPtr, sLen)); } catch (_) {}
      }
    } catch (_) {}
  }

  _readLegacyStatusFallback() {
    const sPtr = this.ex.wasm_dsl_ide_status_json_ptr();
    const sLen = this.ex.wasm_dsl_ide_status_json_len();
    if (sLen > 0) {
      try { this.legacyStatus = JSON.parse(this._readWasmStr(sPtr, sLen)); } catch (_) {}
    }
    const st = this.legacyStatus || {};
    this.snapshot = {
      ok: (st.error_count || 0) === 0,
      revision: st.revision || 1,
      preset_index: st.preset || 0,
      preset_count: DEFAULT_PRESETS.length,
      presets: DEFAULT_PRESETS,
      compile_ms_x10: 3,
      using_last_good: (st.error_count || 0) > 0,
      bundle_sha256: st.frame_sha256 || '000000000000',
      state_sha256: st.frame_sha256 || '000000000000',
      viewport_id: st.viewport_id || 'dashboard',
      active_route: '/' + (st.viewport_id || 'dashboard'),
      design_w: 640,
      design_h: 520,
      bg_rgba: [0.02, 0.04, 0.08, 1.0],
      highlights: [],
      diagnostics: (st.diagnostics || []).map((d, i) => ({
        idx: i,
        severity: d.severity || 'error',
        code: d.code || 'VUX',
        message: d.message || '',
        tip: d.tip || '',
        start: 0,
        end: 0,
        line: 1,
        col: 1,
        fix_title: d.has_fix ? 'Apply QuickFix' : null,
      })),
      entities: [],
      breadcrumbs: (st.breadcrumbs || ['Dashboard']).map((b, i, arr) => ({
        idx: i,
        label: b,
        route: '/' + b.toLowerCase(),
        active: i === arr.length - 1,
      })),
      completion: {
        open: !!st.completion_open,
        prefix: '',
        replace_start: this.utf8Maps.jsToByte(this.cursor),
        items: st.top_completion
          ? [{ label: st.top_completion, kind: 'UI', detail: '', insert_text: st.top_completion, doc: '', tip: '', matches: [] }]
          : [],
      },
      signature: st.signature_active ? { label: st.signature_label || '', active_param: 0, params: [], doc: '', tip: '' } : null,
      hover: null,
      context_menu: {
        open: !!st.context_menu_open,
        x: 200,
        y: 200,
        target: '',
        items: (st.context_menu_items || []).map((lbl, i) => ({ idx: i, label: lbl, tier: 'VP', shortcut: '' })),
      },
      vm: { ran: false, passed: 0, failed: 0, total: 0, suite_sha256: '', junit_xml: '', cases: [] },
      scopes: [],
      events: [],
      telemetry: {
        entity_count: st.entity_count || 0,
        error_count: st.error_count || 0,
        warning_count: st.warning_count || 0,
        fixable_count: (st.diagnostics || []).filter((d) => d.has_fix).length,
        blocking_stalls: 0,
        events_dispatched: 0,
        arena_bytes: st.arena_bytes || 0,
        depth_bits: this.gl.depthBits,
        wasm_imports: this.wasmImportsCount,
      },
    };
  }

  // =========================================================================
  // Buffer Utilities: Line/Col, Selection, Word Bounds, Bracket Match
  // =========================================================================
  offsetToLineCol(jsIdx) {
    const idx = Math.max(0, Math.min(this.source.length, jsIdx | 0));
    let lo = 0, hi = this.lines.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.lines[mid].start <= idx) lo = mid;
      else hi = mid - 1;
    }
    const ln = this.lines[lo];
    return { line: lo, col: Math.max(0, Math.min(ln.text.length, idx - ln.start)) };
  }

  lineColToOffset(lineIdx, col) {
    const l = Math.max(0, Math.min(this.lines.length - 1, lineIdx | 0));
    const ln = this.lines[l];
    return ln.start + Math.max(0, Math.min(ln.text.length, col | 0));
  }

  getSelection() {
    return this.anchor <= this.cursor
      ? { start: this.anchor, end: this.cursor, empty: this.anchor === this.cursor }
      : { start: this.cursor, end: this.anchor, empty: false };
  }

  getSelectedText() {
    const sel = this.getSelection();
    return sel.empty ? '' : this.source.slice(sel.start, sel.end);
  }

  _isWordChar(ch) {
    return /[A-Za-z0-9_$#-]/.test(ch);
  }

  _wordBoundsAt(jsIdx) {
    const s = this.source;
    let a = Math.max(0, Math.min(s.length, jsIdx));
    let b = a;
    if (a < s.length && this._isWordChar(s[a])) {
      while (a > 0 && this._isWordChar(s[a - 1])) a--;
      while (b < s.length && this._isWordChar(s[b])) b++;
    } else if (a > 0 && this._isWordChar(s[a - 1])) {
      while (a > 0 && this._isWordChar(s[a - 1])) a--;
    } else {
      while (b < s.length && !this._isWordChar(s[b]) && s[b] !== '\n') b++;
    }
    return [a, b];
  }

  _findMatchingBracket(pos) {
    const s = this.source;
    const pairs = { '{': '}', '(': ')', '[': ']', '}': '{', ')': '(', ']': '[' };
    const opens = { '{': true, '(': true, '[': true };
    let idx = -1;
    if (pos < s.length && pairs[s[pos]]) idx = pos;
    else if (pos > 0 && pairs[s[pos - 1]]) idx = pos - 1;
    if (idx < 0) return null;
    const ch = s[idx];
    const target = pairs[ch];
    const dir = opens[ch] ? 1 : -1;
    let depth = 0;
    for (let i = idx; i >= 0 && i < s.length; i += dir) {
      if (s[i] === ch) depth++;
      else if (s[i] === target) {
        depth--;
        if (depth === 0) return [idx, i];
      }
    }
    return null;
  }

  // =========================================================================
  // Editing Operations (Zero Unsolicited Autocomplete Traps!)
  // =========================================================================
  replaceRange(start, end, insert, editKind = 'edit', selectInserted = false) {
    const a = Math.max(0, Math.min(this.source.length, start));
    const b = Math.max(a, Math.min(this.source.length, end));
    const next = this.source.slice(0, a) + insert + this.source.slice(b);
    const nextCur = a + insert.length;
    const nextAnc = selectInserted ? a : nextCur;
    this._setBufferInternal(next, nextCur, nextAnc, true, editKind);
    this.goalCol = null;
    this.hoverDoc = null;
    this.hoverDiag = null;
    this.ensureCursorVisible();
  }

  insertText(str, editKind = 'type') {
    const sel = this.getSelection();
    this.replaceRange(sel.start, sel.end, str, editKind);
    const lc = this.offsetToLineCol(this.cursor);
    this._syncToWasm(false, true);
    // Non-intrusive trigger: only auto-open completion while actively typing a token/trigger on same line
    const lastCh = str.length === 1 ? str : '';
    const comp = this.snapshot?.completion;
    const shouldSuggest =
      editKind === 'type' &&
      comp &&
      comp.items &&
      comp.items.length > 0 &&
      ((lastCh === ':' || lastCh === '$' || lastCh === '.') ||
        (comp.prefix && comp.prefix.length >= 2 && /[A-Za-z0-9_$-]/.test(lastCh)));
    if (shouldSuggest) {
      this.acOpen = true;
      this.acSelected = 0;
      this.acLine = lc.line;
    } else if (lastCh === ' ' || lastCh === '\n' || lastCh === ';' || lastCh === '}' || lastCh === ')') {
      this.acOpen = false;
    } else if (this.acOpen && (!comp || !comp.items || comp.items.length === 0)) {
      this.acOpen = false;
    }
  }

  triggerAutocomplete() {
    this._syncToWasm(true, false);
    const comp = this.snapshot?.completion;
    if (comp && comp.items && comp.items.length > 0) {
      this.acOpen = true;
      this.acSelected = 0;
      this.acLine = this.offsetToLineCol(this.cursor).line;
    } else {
      this.acOpen = false;
    }
  }

  acceptCompletion(idxOverride = null) {
    const comp = this.snapshot?.completion;
    if (!comp || !comp.items || comp.items.length === 0) {
      this.acOpen = false;
      return false;
    }
    const idx = idxOverride !== null ? idxOverride : this.acSelected;
    const item = comp.items[Math.max(0, Math.min(comp.items.length - 1, idx))];
    if (!item) return false;

    const repStartJs = this.utf8Maps.byteToJs(comp.replace_start ?? this.utf8Maps.jsToByte(this.cursor));
    const repEndJs = Math.max(repStartJs, this.cursor);
    const expanded = expandSnippet(item.insert_text || item.label);
    const next = this.source.slice(0, repStartJs) + expanded.text + this.source.slice(repEndJs);
    this.tabstops = expanded.tabstops.map(([s, e]) => [repStartJs + s, repStartJs + e]);
    this.tabstopIdx = 0;
    let nextCur = repStartJs + expanded.text.length;
    let nextAnc = nextCur;
    if (this.tabstops.length > 0) {
      nextAnc = this.tabstops[0][0];
      nextCur = this.tabstops[0][1];
    }
    this.acOpen = false;
    this._setBufferInternal(next, nextCur, nextAnc, true, 'complete');
    this._syncToWasm(false, true);
    this.ensureCursorVisible();
    this.showToast(`Inserted ${item.label}`);
    return true;
  }

  undo() {
    if (this.undoStack.length === 0) return false;
    this.redoStack.push({ text: this.source, cursor: this.cursor, anchor: this.anchor });
    const prev = this.undoStack.pop();
    this.acOpen = false;
    this.tabstops = [];
    this._setBufferInternal(prev.text, prev.cursor, prev.anchor, false);
    this._syncToWasm(false, true);
    this.ensureCursorVisible();
    return true;
  }

  redo() {
    if (this.redoStack.length === 0) return false;
    this.undoStack.push({ text: this.source, cursor: this.cursor, anchor: this.anchor });
    const next = this.redoStack.pop();
    this.acOpen = false;
    this.tabstops = [];
    this._setBufferInternal(next.text, next.cursor, next.anchor, false);
    this._syncToWasm(false, true);
    this.ensureCursorVisible();
    return true;
  }

  formatSource() {
    this.acOpen = false;
    let formatted = null;
    if (this.hasSnapshotAbi && typeof this.ex.wasm_dsl_ide_exec_action === 'function') {
      this._syncToWasm(false, true);
      this.ex.wasm_dsl_ide_exec_action(ACT_FORMAT_SOURCE, 0);
      formatted = this._readWasmSource();
      this._readSnapshotFromWasm();
    } else {
      formatted = formatDslFallback(this.source);
    }
    if (formatted && formatted !== this.source) {
      this._setBufferInternal(formatted, Math.min(this.cursor, formatted.length), Math.min(this.cursor, formatted.length), true, 'format');
      this._syncToWasm(false, true);
      this.showToast('Formatted VUX-DSL source');
    } else {
      this.showToast('Source already formatted');
    }
  }

  execWasmAction(action, arg = 0) {
    if (this.hasSnapshotAbi && typeof this.ex.wasm_dsl_ide_exec_action === 'function') {
      const prevSrc = this.source;
      this.ex.wasm_dsl_ide_exec_action(action, arg >>> 0);
      const afterSrc = this._readWasmSource();
      if (afterSrc !== prevSrc) {
        this._setBufferInternal(afterSrc, Math.min(this.cursor, afterSrc.length), Math.min(this.cursor, afterSrc.length), true, 'fix');
        // Refresh full snapshot so highlights/entities match immediately
        this._syncToWasm(false, false);
      } else {
        this._readSnapshotFromWasm();
      }
      return true;
    }
    if (action === ACT_APPLY_FIX || action === ACT_APPLY_ALL_FIXES) {
      this.ex.wasm_dsl_ide_key_down(KEYS.CTRL_DOT);
      const afterSrc = this._readWasmSource();
      this._setBufferInternal(afterSrc, Math.min(this.cursor, afterSrc.length), Math.min(this.cursor, afterSrc.length), true, 'fix');
      this._syncToWasm(false, false);
      return true;
    }
    return false;
  }

  loadPreset(idx) {
    const count =
      typeof this.ex.wasm_dsl_ide_get_preset_count === 'function'
        ? this.ex.wasm_dsl_ide_get_preset_count()
        : DEFAULT_PRESETS.length;
    const pIdx = ((idx | 0) % Math.max(1, count) + Math.max(1, count)) % Math.max(1, count);
    this.ex.wasm_dsl_ide_load_preset(pIdx);
    const freshSrc = this._readWasmSource();
    this.presetIndex = pIdx;
    this.undoStack.length = 0;
    this.redoStack.length = 0;
    this.acOpen = false;
    this.presetGalleryOpen = false;
    this.inspectedEntityId = '';
    this.hoveredPreviewEntityId = '';
    this.hoverDoc = null;
    this.hoverDiag = null;
    this.scrollY = 0;
    this.scrollYTarget = 0;
    this.scrollX = 0;
    this.scrollXTarget = 0;
    this.switchAnimMap.clear();
    this._setBufferInternal(freshSrc, 0, 0, false);
    this._syncToWasm(false, false);
    const presetName = this.snapshot?.presets?.[pIdx]?.name || DEFAULT_PRESETS[pIdx]?.name || `Preset ${pIdx}`;
    this.showToast(`Loaded ${presetName}`);
    this.drawFrame(0);
  }

  moveCursor(nextCursor, extendSel = false) {
    const prevLine = this.offsetToLineCol(this.cursor).line;
    this.cursor = Math.max(0, Math.min(this.source.length, nextCursor | 0));
    if (!extendSel) this.anchor = this.cursor;
    const nextLine = this.offsetToLineCol(this.cursor).line;
    // CRITICAL FIX: plain navigation NEVER spawns autocomplete; leaving line closes any open popup!
    if (nextLine !== prevLine || !extendSel) {
      this.acOpen = false;
    }
    this.caretResetTime = this.animTime;
    this.ensureCursorVisible();
    this._syncToWasm(false, false);
  }

  ensureCursorVisible() {
    const lay = this.layout;
    if (!lay || !lay.showEditor) return;
    const lc = this.offsetToLineCol(this.cursor);
    const viewH = Math.max(40, lay.editor.h - 36);
    const viewW = Math.max(80, lay.editor.w - lay.gutterW - 22);
    const curY = lc.line * this.lineH;
    if (curY < this.scrollYTarget) {
      this.scrollYTarget = curY;
    } else if (curY + this.lineH > this.scrollYTarget + viewH) {
      this.scrollYTarget = curY + this.lineH - viewH;
    }
    const curX = lc.col * this.charW;
    if (curX < this.scrollXTarget) {
      this.scrollXTarget = Math.max(0, curX - 24);
    } else if (curX + 16 > this.scrollXTarget + viewW) {
      this.scrollXTarget = curX + 24 - viewW;
    }
    this._clampScroll();
  }

  _clampScroll() {
    const lay = this.layout;
    const viewH = lay ? Math.max(40, lay.editor.h - 36) : 400;
    const maxY = Math.max(0, this.lines.length * this.lineH + 40 - viewH);
    this.scrollYTarget = Math.max(0, Math.min(maxY, this.scrollYTarget));
    this.scrollY = Math.max(0, Math.min(maxY, this.scrollY));
    let maxLineChars = 40;
    for (let i = 0; i < this.lines.length; i++) {
      if (this.lines[i].text.length > maxLineChars) maxLineChars = this.lines[i].text.length;
    }
    const viewW = lay ? Math.max(80, lay.editor.w - lay.gutterW - 22) : 400;
    const maxX = Math.max(0, maxLineChars * this.charW + 40 - viewW);
    this.scrollXTarget = Math.max(0, Math.min(maxX, this.scrollXTarget));
    this.scrollX = Math.max(0, Math.min(maxX, this.scrollX));
  }

  jumpToSpan(startByte, endByte, selectSpan = true) {
    const a = this.utf8Maps.byteToJs(startByte);
    const b = selectSpan ? this.utf8Maps.byteToJs(Math.max(startByte, endByte)) : a;
    this.acOpen = false;
    this.anchor = a;
    this.cursor = b;
    this.caretResetTime = this.animTime;
    const lc = this.offsetToLineCol(a);
    const viewH = this.layout ? Math.max(60, this.layout.editor.h - 36) : 360;
    this.scrollYTarget = Math.max(0, lc.line * this.lineH - viewH * 0.35);
    this.scrollY = this.scrollYTarget;
    this._clampScroll();
    this._syncToWasm(false, false);
  }

  // =========================================================================
  // Theme, X-Ray, Toast & Clipboard Helpers
  // =========================================================================
  setTheme(mode) {
    const isLight = mode === true || mode === 'light' || mode === 'porcelain';
    this.theme = isLight ? 'light' : 'dark';
    this.lightTarget = isLight ? 1.0 : 0.0;
    this.lightMix = this.lightTarget;
    this.gl.lightMix = this.lightMix;
    try { localStorage.setItem('vux_docs_theme', this.theme); } catch (_) {}
  }

  toggleTheme() {
    this.theme = this.theme === 'light' ? 'dark' : 'light';
    this.lightTarget = this.theme === 'light' ? 1.0 : 0.0;
    try { localStorage.setItem('vux_docs_theme', this.theme); } catch (_) {}
  }

  setXray(on, pct = null, instant = true) {
    if (!on) {
      this.xrayOn = false;
      this.revealTarget = 0;
      if (instant) this.revealPct = 0;
      this.renderMode = 0;
    } else {
      const target = pct !== null ? Math.max(0, Math.min(100, Number(pct) || 0)) : Math.max(15, this.lastNonZeroPct || 50);
      this.xrayOn = target > 0.5;
      this.revealTarget = target;
      if (instant) this.revealPct = target;
      if (target >= 5) this.lastNonZeroPct = target;
      this.renderMode = target >= 99 ? 2 : target > 0.5 ? 1 : 0;
    }
    this.gl.revealRatio = this.revealPct / 100.0;
  }

  toggleXray() {
    if (this.xrayOn && this.revealTarget > 0.5) {
      this.lastNonZeroPct = Math.max(15, this.revealTarget);
      this.setXray(false, 0, false);
    } else {
      this.setXray(true, Math.max(15, this.lastNonZeroPct || 50), false);
    }
  }

  showToast(text, isErr = false) {
    this.toast = { text: String(text), until: performance.now() + 2100, isErr };
  }

  async copyToClipboard(text, toastLabel = 'Copied to clipboard') {
    this.clipboardFallback = text;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(text);
      }
    } catch (_) {}
    if (toastLabel) this.showToast(toastLabel);
  }

  async pasteFromClipboard() {
    this._lastPasteTs = performance.now();
    let txt = '';
    try {
      if (navigator.clipboard && navigator.clipboard.readText) {
        txt = await navigator.clipboard.readText();
      }
    } catch (_) {}
    if (!txt && this.clipboardFallback) txt = this.clipboardFallback;
    if (txt) {
      this.insertText(txt.replace(/\r\n/g, '\n'), 'paste');
      this.drawFrame(0);
    }
  }

  downloadSource() {
    const presetName = (this.snapshot?.presets?.[this.presetIndex]?.name || 'vectorux_scene')
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '_');
    const blob = new Blob([this.source], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${presetName}.vuxdsl`;
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    this.showToast(`Downloaded ${presetName}.vuxdsl`);
  }

  async copyShareUrl() {
    const tok = await encodeSharePayload(this.source);
    const url = `${window.location.origin}${window.location.pathname}#src=${tok}`;
    try { history.replaceState(null, '', `#src=${tok}`); } catch (_) {}
    await this.copyToClipboard(url, 'Share link copied to clipboard');
  }

  // =========================================================================
  // Responsive Layout Calculation (Desktop >= 768px & Mobile < 768px)
  // =========================================================================
  computeLayout() {
    const W = this.gl.cssW;
    const H = this.gl.cssH;
    const mobile = W < 768;

    if (mobile) {
      const topH = 48;
      const subH = 34;
      const statusH = 22;
      const bodyY = topH + subH + 4;
      const bodyH = Math.max(120, H - bodyY - statusH - 4);
      const pad = 6;
      const paneW = Math.max(200, W - pad * 2);
      const pane = this.mobilePane % 3;

      let showEditor = true, showPreview = true;
      let ed = { x: pad, y: bodyY, w: paneW, h: bodyH };
      let pv = { x: pad, y: bodyY, w: paneW, h: bodyH };
      let dr = { x: pad, y: H - statusH, w: paneW, h: 0, visible: false };

      if (bodyH < 240) {
        if (pane === 2) {
          showEditor = false;
        } else {
          showPreview = false;
        }
      } else if (pane === 1) {
        showPreview = false;
        const dh = Math.min(116, Math.max(82, Math.round(bodyH * 0.28)));
        ed = { x: pad, y: bodyY, w: paneW, h: bodyH - dh - 6 };
        dr = { x: pad, y: ed.y + ed.h + 6, w: paneW, h: dh, visible: true };
      } else if (pane === 2) {
        showEditor = false;
      } else {
        const pvH = Math.round(Math.max(170, Math.min(310, bodyH * 0.44)));
        pv = { x: pad, y: bodyY, w: paneW, h: pvH };
        const remH = Math.max(110, bodyH - pvH - 6);
        const dh = remH >= 200 ? 96 : 0;
        ed = { x: pad, y: bodyY + pvH + 6, w: paneW, h: dh > 0 ? remH - dh - 6 : remH };
        if (dh > 0) dr = { x: pad, y: ed.y + ed.h + 6, w: paneW, h: dh, visible: true };
      }

      this.codeFontPx = 11.5;
      this.lineH = 18.0;
      this.charW = Math.max(6.2, this.fontBank.measureWidth('M', FONT_MONO, this.codeFontPx));

      return {
        W, H, mobile: true,
        topH, crumbH: subH, statusH,
        showEditor, showPreview,
        gutterW: 36,
        editor: ed,
        preview: pv,
        drawer: dr,
        splitX: 0,
      };
    }

    // Desktop >= 768px
    const topH = 54;
    const crumbH = 30;
    const statusH = 24;
    const mainY = topH + crumbH;
    const maxDrawerH = Math.max(96, Math.round((H - mainY - statusH) * 0.45));
    const effDrawerH = this.drawerOpen
      ? Math.max(112, Math.min(maxDrawerH, this.drawerHeight))
      : 30;
    const mainH = Math.max(160, H - mainY - effDrawerH - statusH);
    const pad = 8;
    const splitMin = Math.max(280, Math.round(W * 0.28));
    const splitMax = Math.min(W - 280, Math.round(W * 0.74));
    const splitX = Math.max(splitMin, Math.min(splitMax, Math.round(W * this.splitRatio)));

    this.codeFontPx = W >= 1180 ? 13.0 : 12.0;
    this.lineH = W >= 1180 ? 20.0 : 18.5;
    this.charW = Math.max(6.6, this.fontBank.measureWidth('M', FONT_MONO, this.codeFontPx));

    return {
      W, H, mobile: false,
      topH, crumbH, statusH,
      showEditor: true,
      showPreview: true,
      gutterW: 48,
      splitX,
      editor: { x: pad, y: mainY + 6, w: splitX - pad - 4, h: mainH - 12 },
      preview: { x: splitX + 4, y: mainY + 6, w: W - splitX - pad - 4, h: mainH - 12 },
      drawer: { x: pad, y: mainY + mainH, w: W - pad * 2, h: effDrawerH - 4, visible: true },
    };
  }

  // =========================================================================
  // Hit Registration (Guaranteed Clamped Inside [0, W] x [0, H])
  // =========================================================================
  registerHit(z) {
    const W = this.gl.cssW;
    const H = this.gl.cssH;
    const x0 = Math.max(0, Math.min(W, z.x));
    const y0 = Math.max(0, Math.min(H, z.y));
    const x1 = Math.max(x0, Math.min(W, z.x + z.w));
    const y1 = Math.max(y0, Math.min(H, z.y + z.h));
    if (x1 - x0 < 1 || y1 - y0 < 1) return;
    this.hits.push({
      ...z,
      id: z.id !== undefined ? z.id : HIT_DYNAMIC_BASE + this.hits.length,
      kind: z.kind !== undefined ? z.kind : 1,
      x: x0,
      y: y0,
      w: x1 - x0,
      h: y1 - y0,
      label: z.label || `hit_${this.hits.length}`,
    });
  }

  // =========================================================================
  // Master WebGL2 Render Frame (0-Byte Z-Buffer, GPU Slug Typography)
  // =========================================================================
  drawFrame(dtSec = 0) {
    if (this.glContextLost || !this.gl || this.gl.gl.isContextLost()) return;
    const t0 = performance.now();
    this.animTime += dtSec;

    // Smooth animations
    const lSpeed = Math.min(1, dtSec * 12);
    if (dtSec > 0) {
      this.lightMix += (this.lightTarget - this.lightMix) * lSpeed;
      if (Math.abs(this.lightTarget - this.lightMix) < 0.002) this.lightMix = this.lightTarget;
      this.revealPct += (this.revealTarget - this.revealPct) * Math.min(1, dtSec * 14);
      if (Math.abs(this.revealTarget - this.revealPct) < 0.08) this.revealPct = this.revealTarget;
      this.scrollY += (this.scrollYTarget - this.scrollY) * Math.min(1, dtSec * 20);
      if (Math.abs(this.scrollYTarget - this.scrollY) < 0.4) this.scrollY = this.scrollYTarget;
      this.scrollX += (this.scrollXTarget - this.scrollX) * Math.min(1, dtSec * 20);
      if (Math.abs(this.scrollXTarget - this.scrollX) < 0.4) this.scrollX = this.scrollXTarget;
      this.drawerScrollY += (this.drawerScrollTarget - this.drawerScrollY) * Math.min(1, dtSec * 20);
      if (Math.abs(this.drawerScrollTarget - this.drawerScrollY) < 0.4) this.drawerScrollY = this.drawerScrollTarget;
    }

    this.gl.lightMix = this.lightMix;
    this.gl.revealRatio = this.revealPct / 100.0;
    this.gl.noXrayOverlay = false;

    this.gl.beginFrame(this.animTime, 0.0, true, 1.0);
    this.hits.length = 0;
    this.layout = this.computeLayout();
    this._clampScroll();

    const pal = getPalette(this.lightMix);
    const lay = this.layout;

    // 1. Main Split Panes (subject to X-Ray reveal curtain!)
    if (lay.showEditor) this._drawEditorPane(lay, pal);
    if (lay.showPreview) this._drawPreviewPane(lay, pal);

    // Resizable vertical split sash (desktop)
    if (!lay.mobile) {
      const sx = lay.splitX - 3;
      const sy = lay.editor.y;
      const sh = lay.editor.h;
      const activeSash = this.dragMode === 'split' || (this.pointerX >= sx - 2 && this.pointerX <= sx + 8 && this.pointerY >= sy && this.pointerY <= sy + sh);
      this.gl.pushBox(lay.splitX - 1, sy + 12, 2, sh - 24, activeSash ? pal.cyan : pal.hairline, { radius: 1 });
      this.registerHit({
        id: HIT_DYNAMIC_BASE + 1,
        label: 'split_sash',
        x: sx - 1,
        y: sy,
        w: 8,
        h: sh,
        cursor: 'ew-resize',
        actionKind: 'splitSash',
      });
    }

    // 2. Bottom Collapsible Inspector Drawer
    if (lay.drawer.visible) this._drawInspectorDrawer(lay, pal);

    // 3. Top Command Bar & NavFSM Sub-Bar (kept sharp over X-Ray)
    this.gl.flush();
    this.gl.noXrayOverlay = true;
    this._drawTopBar(lay, pal);
    this._drawBreadcrumbBar(lay, pal);
    this._drawStatusBar(lay, pal);

    // 4. Floating Overlays (strictly flushed between layers so earlier glyphs NEVER bleed over popovers!)
    this.gl.flush();
    this._drawSignatureHelp(lay, pal);
    this.gl.flush();
    this._drawAutocompletePopup(lay, pal);
    this.gl.flush();
    this._drawHoverCard(lay, pal);
    this.gl.flush();
    this._drawContextMenu(lay, pal);
    this.gl.flush();
    this._drawPresetGalleryPopover(lay, pal);
    this._drawViewportMenuPopover(lay, pal);
    this._drawShareMenuPopover(lay, pal);
    if (lay.mobile && this.mobileMenuOpen) this._drawMobileMenuDrawer(lay, pal);

    // 5. X-Ray Split-Curtain Handle & Telemetry HUD
    this.gl.flush();
    if (this.revealPct > 0.2) this._drawXrayCurtain(lay, pal);

    // 6. Toast Banner (flushed cleanly on top below breadcrumb bar!)
    this.gl.flush();
    if (this.toast.until > performance.now()) {
      const tw = this.fontBank.measureWidth(this.toast.text, FONT_MONO_BOLD, 10.6) + 22;
      const tx = Math.max(12, lay.W - tw - 16);
      const ty = lay.topH + lay.crumbH + 10;
      const col = this.toast.isErr ? pal.rose : pal.emerald;
      this.gl.pushBox(tx, ty, tw, 26, [pal.bg[0], pal.bg[1], pal.bg[2], 0.96], {
        radius: 5, borderW: 1.2, border: col, glow: 8,
      });
      this.gl.pushText(this.toast.text, tx + 11, ty + 16.5, 10.6, FONT_MONO_BOLD, col);
    }

    this.gl.endFrame();
    this.gl.noXrayOverlay = false;

    if (this.a11yBridge) {
      const descs = [];
      for (const h of this.hits) {
        if (!h || !h.label) continue;
        if (h.id === HIT_EDITOR_AREA || h.id === HIT_PREVIEW_AREA) continue;
        descs.push({
          id: h.id,
          role: 'button',
          name: String(h.label),
          pressed: h.active !== undefined ? Boolean(h.active) : undefined,
        });
      }
      descs.push({
        id: 'ide-editor-input',
        role: 'textbox',
        name: 'VUX-DSL Code Editor',
      });
      this.a11yBridge.syncNodes(descs);
      const snap = this.snapshot || {};
      const tel = snap.telemetry || {};
      this.a11yBridge.announce(
        `VUX-DSL IDE Preset ${this.presetIndex}, ${this.themeName} theme, ${tel.entity_count ?? 0} entities, ${tel.error_count ?? 0} errors`
      );
      if (this.layout?.editor) {
        this.a11yBridge.positionImeCaret(this.layout.editor.x + 12, this.layout.editor.y + 12);
      }
    }

    this.frameCount++;
    this.lastUiTris = this.gl.stats.vecTris + this.gl.stats.glyphCount * 2;
    this.lastRenderMs = performance.now() - t0;
  }

  // =========================================================================
  // 1. Top Command Bar (54px Portal-Matched Flagship Chrome)
  // =========================================================================
  _drawTopBar(lay, pal) {
    const gl = this.gl;
    const W = lay.W;
    const H = lay.topH;
    gl.pushBox(0, 0, W, H, pal.scrimStrong, { borderW: 1, flags: 1, border: pal.hairline, layer: 1 });

    const padX = W < 440 ? 8 : 14;
    if (lay.mobile) {
      // Compact mobile topbar (zero overflow at 390px or 400px!)
      const homeLbl = '← VUX';
      const hw = this.fontBank.measureWidth(homeLbl, FONT_MONO_BOLD, 11, 0.4) + 12;
      gl.pushBox(padX, 8, hw, 32, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.10], {
        radius: 4, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.38],
      });
      gl.pushText(homeLbl, padX + 6, 28, 11, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.4 });
      this.registerHit({
        label: 'portal_home', x: padX, y: 8, w: hw, h: 32, cursor: 'pointer',
        onClick: () => { window.location.href = this.portalHomeHref; },
      });

      const presets = this.snapshot?.presets || DEFAULT_PRESETS;
      const curPreset = presets[this.presetIndex] || DEFAULT_PRESETS[0];
      const menuW = 68;
      const menuX = W - padX - menuW;
      const rxBtnW = 50;
      const rxBtnX = menuX - rxBtnW - 6;

      // Preset selector pill
      const px = padX + hw + 6;
      const pw = Math.max(72, rxBtnX - px - 6);
      const pLbl = this._clipText(`${curPreset.name} ▾`, FONT_MONO_BOLD, 10.5, pw - 14);
      gl.pushBox(px, 8, pw, 32, pal.bgElev, { radius: 4, borderW: 1, border: pal.hairBright });
      gl.pushText(pLbl, px + 7, 28, 10.5, FONT_MONO_BOLD, pal.ink);
      this.registerHit({
        label: 'preset_gallery_btn', x: px, y: 8, w: pw, h: 32, cursor: 'pointer',
        onClick: () => { this._closeMenusExcept('preset'); this.presetGalleryOpen = !this.presetGalleryOpen; },
      });

      // Run VM button
      gl.pushBox(rxBtnX, 8, rxBtnW, 32, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14], {
        radius: 4, borderW: 1, border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.55],
      });
      gl.pushText('▶ VM', rxBtnX + 10, 28, 10.2, FONT_MONO_BOLD, pal.emerald);
      this.registerHit({
        id: HIT_RUN_VM, label: 'run_headless_vm', x: rxBtnX, y: 8, w: rxBtnW, h: 32, cursor: 'pointer',
        onClick: () => { this.execWasmAction(ACT_RUN_VM, 0); this.drawerTab = 1; this.showToast('Executed Headless Equation VM'); },
      });

      // Menu drawer toggle
      gl.pushBox(menuX, 8, menuW, 32, this.mobileMenuOpen ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.18] : pal.bgElev, {
        radius: 4, borderW: 1, border: this.mobileMenuOpen ? pal.cyan : pal.hairline,
      });
      gl.pushText(this.mobileMenuOpen ? 'CLOSE' : 'MENU ☰', menuX + 10, 28, 10.2, FONT_MONO_BOLD, pal.ink);
      this.registerHit({
        label: 'mobile_menu_btn', x: menuX, y: 8, w: menuW, h: 32, cursor: 'pointer',
        onClick: () => { this._closeMenusExcept('mobile'); this.mobileMenuOpen = !this.mobileMenuOpen; },
      });
      return;
    }

    // Desktop 54px Top Command Bar
    const compact = W < 1200;
    let lx = padX;

    // 1. Portal Home link + DSL IDE badge
    const brandTxt = compact ? '← VUX' : '← VECTORUX';
    const bw = this.fontBank.measureWidth(brandTxt, FONT_MONO_BOLD, 12, 0.8);
    gl.pushText(brandTxt, lx, 32, 12, FONT_MONO_BOLD, pal.ink, { letterSpacing: 0.8 });
    this.registerHit({
      label: 'portal_home', x: lx - 4, y: 10, w: bw + 8, h: 34, cursor: 'pointer',
      onClick: () => { window.location.href = this.portalHomeHref; },
    });
    lx += bw + 10;

    const ideTag = 'DSL IDE';
    const ideW = this.fontBank.measureWidth(ideTag, FONT_MONO_BOLD, 10, 0.6) + 12;
    gl.pushBox(lx, 15, ideW, 24, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.12], {
      radius: 4, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.45],
    });
    gl.pushText(ideTag, lx + 6, 30.5, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.6 });
    lx += ideW + 10;

    // 2. Curated Preset Selector Pill (opens 6-preset visual gallery)
    const presets = this.snapshot?.presets || DEFAULT_PRESETS;
    const curPreset = presets[this.presetIndex] || DEFAULT_PRESETS[0];
    const pText = `${curPreset.badge || 'DSL'} · ${curPreset.name} ▾`;
    const pBtnW = Math.min(compact ? 170 : 216, this.fontBank.measureWidth(pText, FONT_MONO_BOLD, 10.5, 0.3) + 20);
    gl.pushBox(lx, 12, pBtnW, 30, this.presetGalleryOpen ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16] : pal.bgElev, {
      radius: 5, borderW: 1, border: this.presetGalleryOpen ? pal.cyan : pal.hairBright,
    });
    gl.pushText(this._clipText(pText, FONT_MONO_BOLD, 10.5, pBtnW - 14), lx + 9, 30.5, 10.5, FONT_MONO_BOLD, pal.ink, { letterSpacing: 0.3 });
    this.registerHit({
      label: 'preset_gallery_btn', x: lx, y: 12, w: pBtnW, h: 30, cursor: 'pointer',
      onClick: () => { this._closeMenusExcept('preset'); this.presetGalleryOpen = !this.presetGalleryOpen; },
    });
    lx += pBtnW + 8;

    const drawLeftBtn = (id, label, text, onClick, opts = null) => {
      const fsz = 10.2;
      const w = this.fontBank.measureWidth(text, FONT_MONO_BOLD, fsz, 0.35) + 16;
      const active = !!opts?.active;
      const bg = opts?.bg || (active ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16] : [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.08]);
      const br = opts?.border || (active ? pal.cyan : pal.hairline);
      const col = opts?.col || (active ? pal.cyan : pal.ink);
      gl.pushBox(lx, 12, w, 30, bg, { radius: 4, borderW: 1, border: br });
      gl.pushText(text, lx + 8, 30.5, fsz, FONT_MONO_BOLD, col, { letterSpacing: 0.35 });
      this.registerHit({ id, label, x: lx, y: 12, w, h: 30, cursor: 'pointer', onClick });
      lx += w + 6;
    };

    // 3. Format & Run Equation VM
    drawLeftBtn(undefined, 'format_btn', compact ? 'FMT' : 'FORMAT', () => this.formatSource());
    drawLeftBtn(
      HIT_RUN_VM,
      'run_headless_vm',
      compact ? '▶ VM' : '▶ RUN VM',
      () => {
        this.execWasmAction(ACT_RUN_VM, 0);
        this.drawerOpen = true;
        this.drawerTab = 1;
        this.showToast('Equation VM suite verified');
      },
      {
        bg: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14],
        border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.50],
        col: pal.emerald,
      },
    );

    // Right-to-left HUD controls (guaranteed zero overlap with left controls!)
    let rx = W - padX;
    const drawRightBtn = (id, label, text, onClick, opts = null) => {
      const fsz = 10.0;
      const w = this.fontBank.measureWidth(text, FONT_MONO_BOLD, fsz, 0.35) + (opts?.padX ?? 14);
      if (rx - w < lx + 6) return false;
      rx -= w;
      const active = !!opts?.active;
      const bg = opts?.bg || (active ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.16] : [0, 0, 0, 0]);
      const br = opts?.border || (active ? pal.amber : pal.hairline);
      const col = opts?.col || (active ? pal.amber : pal.muted);
      gl.pushBox(rx, 12, w, 30, bg, { radius: 4, borderW: 1, border: br });
      gl.pushText(text, rx + (opts?.padX ?? 14) * 0.5, 30.5, fsz, FONT_MONO_BOLD, col, { letterSpacing: 0.35 });
      this.registerHit({ id, label, x: rx, y: 12, w, h: 30, cursor: 'pointer', onClick });
      rx -= 6;
      return true;
    };

    // Theme button (Porcelain / Obsidian)
    drawRightBtn(undefined, 'theme_btn', this.theme === 'dark' ? 'PORCELAIN' : 'OBSIDIAN', () => this.toggleTheme());

    // Continuous X-Ray Reveal Slider (0..100%)
    const pctInt = Math.round(this.revealPct);
    const slW = W >= 1340 ? 64 : 48;
    const pillW = slW + 38;
    if (rx - pillW >= lx + 6) {
      rx -= pillW;
      const sx = rx;
      const sy = 12;
      const sh = 30;
      const pillBg = this.xrayOn ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.12] : [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.08];
      const pillBr = this.xrayOn ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.55] : pal.hairline;
      gl.pushBox(sx, sy, pillW, sh, pillBg, { radius: 4, borderW: 1, border: pillBr });
      const trackX = sx + 8;
      const trackY = sy + 13;
      this.topSliderTrack = { x: trackX, y: sy, w: slW, h: sh };
      gl.pushBox(trackX, trackY, slW, 4, [pal.muted[0], pal.muted[1], pal.muted[2], 0.35], { radius: 2 });
      const fillW = (this.revealPct / 100) * slW;
      if (fillW > 0.5) gl.pushBox(trackX, trackY, fillW, 4, pal.cyan, { radius: 2, fillB: pal.amber, gradMode: 1 });
      gl.pushCircle(trackX + fillW, trackY + 2, 5.5, this.xrayOn ? pal.amber : pal.cyan, {
        borderW: 1.4, border: pal.bg, glow: this.xrayOn ? 6 : 0,
      });
      gl.pushText(`${String(pctInt).padStart(2, ' ')}%`, trackX + slW + 6, sy + 18.5, 9.6, FONT_MONO_BOLD, this.xrayOn ? pal.amber : pal.muted);
      this.registerHit({
        id: HIT_MODE_XRAY, label: 'xray_slider', actionKind: 'xraySlider',
        x: sx, y: sy, w: pillW, h: sh, cursor: 'ew-resize',
      });
      rx -= 6;
    }

    // Vectors X-Ray Toggle
    drawRightBtn(
      HIT_MODE_WIRE,
      'xray_toggle_btn',
      this.xrayOn ? 'VECTORS: ON' : 'VECTORS: OFF',
      () => this.toggleXray(),
      {
        active: this.xrayOn,
        padX: 10,
        bg: this.xrayOn ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.18] : [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.08],
        border: this.xrayOn ? pal.amber : [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.38],
        col: this.xrayOn ? pal.amber : pal.cyan,
      },
    );

    // Share / Download button
    drawRightBtn(
      undefined,
      'share_btn',
      compact ? 'EXPORT' : 'SHARE ▾',
      () => { this._closeMenusExcept('share'); this.shareMenuOpen = !this.shareMenuOpen; },
      { active: this.shareMenuOpen, col: this.shareMenuOpen ? pal.cyan : pal.ink, border: this.shareMenuOpen ? pal.cyan : pal.hairline },
    );

    // Bidirectional Inspect Toggle (Alt+I)
    drawRightBtn(
      undefined,
      'inspect_btn',
      this.inspectMode ? 'INSPECT: ON' : 'INSPECT',
      () => {
        this.inspectMode = !this.inspectMode;
        this.showToast(this.inspectMode ? 'Inspect ON: click preview to jump to DSL' : 'Inspect OFF: interactive preview active');
      },
      {
        active: this.inspectMode,
        bg: this.inspectMode ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.20] : [0, 0, 0, 0],
        border: this.inspectMode ? pal.cyan : pal.hairline,
        col: this.inspectMode ? pal.cyan : pal.muted,
      },
    );

    // Multi-Hardware Viewport Switcher
    const curVp = VIEWPORT_MODES.find((m) => m.id === this.viewportMode) || VIEWPORT_MODES[0];
    drawRightBtn(
      undefined,
      'viewport_btn',
      `${curVp.label} ▾`,
      () => { this._closeMenusExcept('viewport'); this.viewportMenuOpen = !this.viewportMenuOpen; },
      {
        active: this.viewportMenuOpen || this.viewportMode !== 'design',
        bg: this.viewportMode !== 'design' ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.12] : [0, 0, 0, 0],
        border: this.viewportMode !== 'design' ? pal.emerald : pal.hairline,
        col: this.viewportMode !== 'design' ? pal.emerald : pal.ink,
      },
    );
  }

  // =========================================================================
  // 2. NavFSM Breadcrumb & Sub-Bar (30px Desktop / 34px Mobile Segmented Bar)
  // =========================================================================
  _drawBreadcrumbBar(lay, pal) {
    const gl = this.gl;
    const y = lay.topH;
    const h = lay.crumbH;
    gl.pushBox(0, y, lay.W, h, pal.bgElev, { borderW: 1, flags: 1, border: pal.hairline });

    if (lay.mobile) {
      // Mobile segmented switcher: SPLIT | CODE | PREVIEW + live compile pill
      const tabs = [
        [HIT_MOBILE_SPLIT, 'pane_split', 'SPLIT', 0],
        [HIT_MOBILE_CODE, 'pane_code', 'CODE', 1],
        [HIT_MOBILE_PREVIEW, 'pane_view', 'PREVIEW', 2],
      ];
      let x = 8;
      for (const [id, slug, lbl, val] of tabs) {
        const bw = this.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10, 0.3) + 14;
        const act = (this.mobilePane % 3) === val;
        gl.pushBox(x, y + 4, bw, 26, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.18] : [0, 0, 0, 0], {
          radius: 4, borderW: 1, border: act ? pal.cyan : pal.hairline,
        });
        gl.pushText(lbl, x + 7, y + 20.5, 10, FONT_MONO_BOLD, act ? pal.cyan : pal.muted);
        this.registerHit({
          id, label: slug, x, y: y + 4, w: bw, h: 26, cursor: 'pointer',
          onClick: () => { this.mobilePane = val; },
        });
        x += bw + 5;
      }
      const errCnt = this.snapshot?.telemetry?.error_count || 0;
      const stCol = errCnt === 0 ? pal.emerald : pal.rose;
      const stTxt = errCnt === 0 ? `OK · R${this.revision}` : `${errCnt} ERR`;
      const sw = this.fontBank.measureWidth(stTxt, FONT_MONO_BOLD, 9.8) + 14;
      const sx = Math.max(x + 4, lay.W - sw - 8);
      if (sx + sw <= lay.W - 4) {
        gl.pushBox(sx, y + 5, sw, 24, [stCol[0], stCol[1], stCol[2], 0.12], { radius: 4, borderW: 1, border: stCol });
        gl.pushText(stTxt, sx + 7, y + 20, 9.8, FONT_MONO_BOLD, stCol);
      }
      return;
    }

    // Desktop NavFSM Breadcrumbs
    let cx = 14;
    gl.pushText('NAV FSM', cx, y + 19, 9.5, FONT_MONO_BOLD, pal.dim, { letterSpacing: 0.7 });
    cx += 58;

    const crumbs = this.snapshot?.breadcrumbs || [{ idx: 0, label: 'Dashboard', route: '/dashboard', active: true }];
    for (let i = 0; i < Math.min(8, crumbs.length); i++) {
      const c = crumbs[i];
      if (i > 0) {
        gl.pushText('›', cx, y + 19.5, 12, FONT_MONO_BOLD, pal.dim);
        cx += 13;
      }
      const bw = this.fontBank.measureWidth(c.label, FONT_MONO_BOLD, 10.2) + 16;
      const act = !!c.active || i === crumbs.length - 1;
      gl.pushBox(cx, y + 3, bw, 24, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16] : [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.08], {
        radius: 4, borderW: 1, border: act ? pal.cyan : pal.hairline,
      });
      gl.pushText(c.label, cx + 8, y + 18.5, 10.2, act ? FONT_MONO_BOLD : FONT_MONO, act ? pal.cyan : pal.ink);
      this.registerHit({
        id: HIT_BREADCRUMB_BASE + i,
        label: `breadcrumb_${i}`,
        x: cx, y: y + 3, w: bw, h: 24,
        cursor: 'pointer',
        onClick: () => {
          this.execWasmAction(ACT_NAV_BREADCRUMB, i);
        },
      });
      cx += bw + 6;
    }

    const routeStr = this.snapshot?.active_route || `/${this.snapshot?.viewport_id || 'dashboard'}`;
    if (cx + 120 < lay.W - 300) {
      gl.pushText(routeStr, cx + 8, y + 19, 10, FONT_MONO, pal.muted);
    }

    // Live Compile Proof Pill on right
    const tel = this.snapshot?.telemetry || {};
    const errs = tel.error_count || 0;
    const warns = tel.warning_count || 0;
    const compileMs = ((this.snapshot?.compile_ms_x10 || 3) / 10).toFixed(1);
    const pillCol = errs > 0 ? pal.rose : warns > 0 ? pal.amber : pal.emerald;
    const errSuffix = this.snapshot?.using_last_good ? 'LAST GOOD PREVIEW' : 'PARTIAL PREVIEW';
    const pillTxt =
      errs > 0
        ? `${errs} ERR · ${warns} WARN · ${errSuffix}`
        : `LIVE OK · R${this.revision} · ${compileMs}ms · ${tel.entity_count || 0} ENT`;
    const pw = this.fontBank.measureWidth(pillTxt, FONT_MONO_BOLD, 9.8, 0.3) + 22;
    const px = Math.max(cx + 12, lay.W - pw - 12);
    gl.pushBox(px, y + 4, pw, 22, [pillCol[0], pillCol[1], pillCol[2], 0.12], {
      radius: 11, borderW: 1, border: [pillCol[0], pillCol[1], pillCol[2], 0.50],
    });
    gl.pushCircle(px + 9, y + 15, 3, pillCol, { glow: 5 });
    gl.pushText(pillTxt, px + 17, y + 18.5, 9.8, FONT_MONO_BOLD, pillCol, { letterSpacing: 0.3 });
  }

  // =========================================================================
  // 3. Left Pane: Pure-Vector GPU Slug Code Editor (FiraCode + Scissor Clip)
  // =========================================================================
  _drawEditorPane(lay, pal) {
    const gl = this.gl;
    const ed = lay.editor;
    const hdrH = 28;
    const codeTop = ed.y + hdrH;
    const codeH = Math.max(20, ed.h - hdrH);
    const gutterW = lay.gutterW;
    const codeX = ed.x + gutterW + 10;
    const codeW = Math.max(40, ed.w - gutterW - 18);

    // Editor Container & Code Well
    gl.pushBox(ed.x, ed.y, ed.w, ed.h, pal.codeBg, {
      radius: 6, borderW: 1, border: pal.hairline,
    });

    // Editor Header Strip
    gl.pushBox(ed.x, ed.y, ed.w, hdrH, pal.bgElev, {
      radius: 6, borderW: 1, flags: 1, border: pal.hairline,
    });
    const curPreset = (this.snapshot?.presets || DEFAULT_PRESETS)[this.presetIndex] || DEFAULT_PRESETS[0];
    const fileSlug = `${curPreset.name.toLowerCase().replace(/[^a-z0-9]+/g, '_')}.vuxdsl`;
    gl.pushCircle(ed.x + 12, ed.y + 14, 3.2, (this.snapshot?.ok !== false) ? pal.emerald : pal.rose);
    gl.pushText(fileSlug, ed.x + 22, ed.y + 18, 10.5, FONT_MONO_BOLD, pal.ink);

    // Header right inline action chips: [CTRL+SPACE SUGGEST] & [FIX ALL]
    let rx = ed.x + ed.w - 8;
    const fixable = this.snapshot?.telemetry?.fixable_count || 0;
    if (fixable > 0 && ed.w > 280) {
      const fLbl = `★ FIX ALL (${fixable})`;
      const fw = this.fontBank.measureWidth(fLbl, FONT_MONO_BOLD, 9.5) + 14;
      rx -= fw;
      gl.pushBox(rx, ed.y + 3, fw, 22, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.16], {
        radius: 4, borderW: 1, border: pal.emerald,
      });
      gl.pushText(fLbl, rx + 7, ed.y + 17.5, 9.5, FONT_MONO_BOLD, pal.emerald);
      this.registerHit({
        label: 'fix_all_header_btn', x: rx, y: ed.y + 3, w: fw, h: 22, cursor: 'pointer',
        onClick: () => { this.execWasmAction(ACT_APPLY_ALL_FIXES, 0); this.showToast('Applied all QuickFixes'); },
      });
      rx -= 6;
    }
    if (ed.w > 240) {
      const sLbl = lay.mobile ? 'AC' : 'SUGGEST [CTRL+SPACE]';
      const sw = this.fontBank.measureWidth(sLbl, FONT_MONO_BOLD, 9.5) + 14;
      rx -= sw;
      gl.pushBox(rx, ed.y + 3, sw, 22, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.10], {
        radius: 4, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.42],
      });
      gl.pushText(sLbl, rx + 7, ed.y + 17.5, 9.5, FONT_MONO_BOLD, pal.cyan);
      this.registerHit({
        id: HIT_OPEN_AC, label: 'trigger_autocomplete', x: rx, y: ed.y + 3, w: sw, h: 22, cursor: 'pointer',
        onClick: () => this.triggerAutocomplete(),
      });
    }

    // Register main editor hit zone
    this.registerHit({
      id: HIT_EDITOR_AREA,
      kind: 0,
      label: 'dsl_editor_area',
      x: ed.x,
      y: codeTop,
      w: ed.w - 10,
      h: codeH,
      cursor: 'text',
      actionKind: 'editor',
    });

    // Scissor-clipped scrollable code surface (ZERO bleed across pane divider!)
    gl.pushClip(ed.x + 1, codeTop, ed.w - 2, codeH - 1);

    // Gutter background & divider
    gl.pushBox(ed.x + 1, codeTop, gutterW, codeH, [pal.bg[0], pal.bg[1], pal.bg[2], 0.45]);
    gl.pushBox(ed.x + gutterW, codeTop, 1, codeH, pal.hairline);

    const curLC = this.offsetToLineCol(this.cursor);
    const sel = this.getSelection();
    const selStartLC = sel.empty ? null : this.offsetToLineCol(sel.start);
    const selEndLC = sel.empty ? null : this.offsetToLineCol(sel.end);
    const matchBrackets = this._findMatchingBracket(this.cursor);

    // Index highlights & diagnostics per line for O(visible lines) rendering
    const diags = this.snapshot?.diagnostics || [];
    const diagByLine = new Map();
    for (const d of diags) {
      const ln = Math.max(0, (d.line || 1) - 1);
      if (!diagByLine.has(ln)) diagByLine.set(ln, []);
      diagByLine.get(ln).push(d);
    }
    const highlights = this.snapshot?.highlights || [];

    const firstRow = Math.max(0, Math.floor(this.scrollY / this.lineH));
    const visibleCount = Math.ceil(codeH / this.lineH) + 2;
    const lastRow = Math.min(this.lines.length, firstRow + visibleCount);

    // Binary search first highlight overlapping firstRow
    const firstByte = this.lines[firstRow]?.byteStart || 0;
    let hlCursor = 0;
    {
      let lo = 0, hi = highlights.length;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (highlights[mid][1] <= firstByte) lo = mid + 1;
        else hi = mid;
      }
      hlCursor = lo;
    }

    const selBg = [pal.cyan[0], pal.cyan[1], pal.cyan[2], this.lightMix > 0.5 ? 0.22 : 0.26];
    const activeLineBg = [pal.cyan[0], pal.cyan[1], pal.cyan[2], this.lightMix > 0.5 ? 0.08 : 0.09];
    const indentGuideCol = [pal.muted[0], pal.muted[1], pal.muted[2], 0.16];

    // PASS A: Gutter & line backgrounds (clipped to gutter + code separately)
    for (let li = firstRow; li < lastRow; li++) {
      const ry = codeTop + 4 + li * this.lineH - this.scrollY;
      const isCur = li === curLC.line;

      if (isCur) {
        gl.pushBox(ed.x + gutterW + 1, ry, ed.w - gutterW - 2, this.lineH, activeLineBg);
        gl.pushBox(ed.x + 1, ry, 2.5, this.lineH, pal.cyan);
      }

      // Line number (right-aligned inside gutter)
      const numStr = String(li + 1);
      const nw = this.fontBank.measureWidth(numStr, FONT_MONO, this.codeFontPx - 1.5);
      gl.pushText(
        numStr,
        ed.x + gutterW - 14 - nw,
        ry + this.lineH * 0.72,
        this.codeFontPx - 1.5,
        isCur ? FONT_MONO_BOLD : FONT_MONO,
        isCur ? pal.ink : pal.dim,
      );

      // Gutter diagnostic dot
      const lineDiags = diagByLine.get(li);
      if (lineDiags && lineDiags.length > 0) {
        const hasErr = lineDiags.some((d) => d.severity === 'error');
        const dotCol = hasErr ? pal.rose : pal.amber;
        gl.pushCircle(ed.x + gutterW - 7, ry + this.lineH * 0.5, 3.2, dotCol, { glow: 5 });
      }
    }

    // PASS B: Code text, selection, indent guides, matching brackets, squiggles, caret (clipped strictly right of gutter!)
    gl.pushClip(ed.x + gutterW + 2, codeTop, ed.w - gutterW - 12, codeH - 2);
    const drawBaseX = codeX - this.scrollX;

    for (let li = firstRow; li < lastRow; li++) {
      const ln = this.lines[li];
      const ry = codeTop + 4 + li * this.lineH - this.scrollY;
      const baseline = ry + this.lineH * 0.73;

      // Subtle vertical indent guides (4-space stops)
      let leadSpaces = 0;
      while (leadSpaces < ln.text.length && ln.text[leadSpaces] === ' ') leadSpaces++;
      for (let sp = 4; sp <= leadSpaces; sp += 4) {
        const gx = drawBaseX + (sp - 4) * this.charW + 2;
        if (gx >= ed.x + gutterW) gl.pushBox(gx, ry, 1, this.lineH, indentGuideCol);
      }

      // Selection highlight rectangle
      if (selStartLC && selEndLC && li >= selStartLC.line && li <= selEndLC.line) {
        const c0 = li === selStartLC.line ? selStartLC.col : 0;
        const c1 = li === selEndLC.line ? selEndLC.col : ln.text.length + 0.6;
        const sx = drawBaseX + c0 * this.charW;
        const sw = Math.max(4, (c1 - c0) * this.charW);
        gl.pushBox(sx, ry + 1, sw, this.lineH - 2, selBg, { radius: 2 });
      }

      // Matching bracket highlights
      if (matchBrackets) {
        for (const bIdx of matchBrackets) {
          if (bIdx >= ln.start && bIdx < ln.end) {
            const bCol = bIdx - ln.start;
            gl.pushBox(drawBaseX + bCol * this.charW - 1, ry + 1, this.charW + 2, this.lineH - 2, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16], {
              radius: 2, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.55],
            });
          }
        }
      }

      // Syntax-highlighted FiraCode runs
      while (hlCursor < highlights.length && highlights[hlCursor][1] <= ln.byteStart) hlCursor++;
      let scan = hlCursor;
      let drawnJs = ln.start;
      const plainCol = syntaxColor(0, this.lightMix);

      while (scan < highlights.length && highlights[scan][0] < ln.byteEnd) {
        const [hb0, hb1, kind] = highlights[scan];
        const sJs = Math.max(ln.start, this.utf8Maps.byteToJs(hb0));
        const eJs = Math.min(ln.end, this.utf8Maps.byteToJs(hb1));
        if (sJs > drawnJs) {
          const seg = this.source.slice(drawnJs, sJs);
          gl.pushText(seg, drawBaseX + (drawnJs - ln.start) * this.charW, baseline, this.codeFontPx, FONT_MONO, plainCol);
        }
        if (eJs > sJs) {
          const seg = this.source.slice(sJs, eJs);
          const fontId = kind === 1 || kind === 10 ? FONT_MONO_BOLD : FONT_MONO;
          gl.pushText(seg, drawBaseX + (sJs - ln.start) * this.charW, baseline, this.codeFontPx, fontId, syntaxColor(kind, this.lightMix));
          drawnJs = eJs;
        }
        if (hb1 > ln.byteEnd) break;
        scan++;
      }
      if (drawnJs < ln.end) {
        const tail = this.source.slice(drawnJs, ln.end);
        gl.pushText(tail, drawBaseX + (drawnJs - ln.start) * this.charW, baseline, this.codeFontPx, FONT_MONO, plainCol);
      }

      // Analytical zigzag error/warning squiggles
      const lineDiags = diagByLine.get(li);
      if (lineDiags) {
        for (const d of lineDiags) {
          const sJs = Math.max(ln.start, this.utf8Maps.byteToJs(d.start || ln.byteStart));
          const eJs = Math.min(ln.end, this.utf8Maps.byteToJs(d.end || d.start || ln.byteStart));
          const c0 = Math.max(0, sJs - ln.start);
          const c1 = Math.max(c0 + 2, eJs - ln.start);
          const x0 = drawBaseX + c0 * this.charW;
          const x1 = drawBaseX + c1 * this.charW;
          const sqY = ry + this.lineH - 2.5;
          const sqCol = d.severity === 'error' ? pal.rose : pal.amber;
          const pts = [];
          let up = true;
          for (let zx = x0; zx <= x1; zx += 3.5) {
            pts.push([Math.min(zx, x1), up ? sqY : sqY - 2.6]);
            up = !up;
          }
          if (pts.length >= 2) gl.pushPolyline2D(pts, 1.35, sqCol, false, false);
        }
      }

      // Blinking Analytical Caret + Inline Ghost Hint
      if (li === curLC.line) {
        const caretX = drawBaseX + curLC.col * this.charW;
        const blinkOn = Math.floor((this.animTime - this.caretResetTime) * 1.9) % 2 === 0;
        if (blinkOn) {
          gl.pushBox(caretX - 0.5, ry + 2, 2.0, this.lineH - 4, pal.cyan, { radius: 1, glow: 5 });
        }
        // Subtle inline ghost completion suffix when autocomplete is open
        if (this.acOpen && this.snapshot?.completion?.items?.length) {
          const top = this.snapshot.completion.items[this.acSelected] || this.snapshot.completion.items[0];
          const pref = this.snapshot.completion.prefix || '';
          if (top && pref && top.label.toLowerCase().startsWith(pref.toLowerCase()) && top.label.length > pref.length) {
            const ghost = top.label.slice(pref.length);
            gl.pushText(ghost, caretX + 2, baseline, this.codeFontPx, FONT_MONO, [pal.muted[0], pal.muted[1], pal.muted[2], 0.55]);
          }
        }
      }
    }

    gl.popClip(); // code text clip

    // Vertical Editor Scrollbar (draggable)
    const contentH = this.lines.length * this.lineH + 40;
    if (contentH > codeH) {
      const sbTrackX = ed.x + ed.w - 9;
      const sbTrackY = codeTop + 4;
      const sbTrackH = Math.max(20, codeH - 8);
      const thumbH = Math.max(28, (codeH / contentH) * sbTrackH);
      const frac = this.scrollY / Math.max(1, contentH - codeH);
      const thumbY = sbTrackY + frac * (sbTrackH - thumbH);
      gl.pushBox(sbTrackX, sbTrackY, 5, sbTrackH, [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.14], { radius: 2.5 });
      gl.pushBox(sbTrackX, thumbY, 5, thumbH, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.52], { radius: 2.5 });
      this.registerHit({
        label: 'editor_vscroll',
        actionKind: 'edVScroll',
        x: sbTrackX - 4,
        y: sbTrackY,
        w: 12,
        h: sbTrackH,
        thumbY,
        thumbH,
        cursor: 'pointer',
      });
    }

    gl.popClip(); // editor outer clip
  }

  // =========================================================================
  // 4. Right Pane: Flagship Interactive Live Pure-Vector Preview Stage
  // =========================================================================
  _drawPreviewPane(lay, pal) {
    const gl = this.gl;
    const pv = lay.preview;
    const hdrH = 30;
    const footH = 56;
    const snap = this.snapshot || {};
    const entities = snap.entities || [];

    // Preview Outer Card
    const hasErr = (snap.telemetry?.error_count || 0) > 0;
    gl.pushBox(pv.x, pv.y, pv.w, pv.h, pal.bgElev, {
      radius: 6,
      borderW: hasErr ? 1.3 : 1,
      border: hasErr ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.65] : pal.hairline,
    });

    // Register exact IDE_HIT_PREVIEW_AREA (1041) matching verify_dsl_ide_e2e.py!
    this.registerHit({
      id: HIT_PREVIEW_AREA,
      kind: 0,
      label: 'live_preview_canvas',
      x: pv.x,
      y: pv.y,
      w: pv.w,
      h: pv.h,
      cursor: this.inspectMode ? 'crosshair' : this.viewportMode === 'orbit3d' ? 'grab' : 'default',
      actionKind: 'preview',
    });

    // Preview Header Strip (30px)
    gl.pushBox(pv.x, pv.y, pv.w, hdrH, pal.scrimStrong, {
      radius: 6, borderW: 1, flags: 1, border: pal.hairline,
    });
    const curVp = VIEWPORT_MODES.find((m) => m.id === this.viewportMode) || VIEWPORT_MODES[0];
    const vpTitle = `LIVE PREVIEW · ${(snap.viewport_id || 'dashboard').toUpperCase()} · ${curVp.short}`;
    gl.pushText(this._clipText(vpTitle, FONT_MONO_BOLD, 10, pv.w - 130), pv.x + 10, pv.y + 19, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.4 });

    const hintTxt = this.inspectMode ? 'INSPECT: CLICK → CODE' : this.viewportMode === 'orbit3d' ? 'DRAG TO ORBIT 3D' : 'CLICK / R-CLICK MENU';
    const hw = this.fontBank.measureWidth(hintTxt, FONT_MONO, 9.2);
    if (pv.w > 340) {
      gl.pushText(hintTxt, pv.x + pv.w - hw - 10, pv.y + 19, 9.2, FONT_MONO, this.inspectMode ? pal.amber : pal.dim);
    }

    // Stage geometry (matches verify_dsl_ide_e2e.py formula EXACTLY: pv.x+10, pv.y+30, pv.w-20, pv.h-86!)
    const stageX = pv.x + 10;
    const stageY = pv.y + hdrH;
    const stageW = Math.max(120, pv.w - 20);
    const stageH = Math.max(100, pv.h - hdrH - footH);
    const designW = Math.max(120, snap.design_w || 640);
    const designH = Math.max(100, snap.design_h || 520);
    const scale = Math.min(2.0, Math.max(0.2, Math.min(stageW / designW, stageH / designH)));
    const originX = lay.mobile ? stageX + Math.max(0, (stageW - designW * scale) * 0.5) : stageX;

    this.previewStage = {
      x: stageX,
      y: stageY,
      w: stageW,
      h: stageH,
      originX,
      originY: stageY,
      scale,
      designW,
      designH,
    };

    gl.pushClip(pv.x + 2, stageY, pv.w - 4, stageH);

    // Dispatch by Multi-Hardware Target Projection Mode
    if (this.viewportMode === 'oled') {
      this._drawPreviewOled1Bit(entities, designW, designH, stageX, stageY, stageW, stageH, pal);
    } else if (this.viewportMode === 'braille') {
      this._drawPreviewBrailleTty(entities, designW, designH, stageX, stageY, stageW, stageH, pal);
    } else if (this.viewportMode === 'orbit3d') {
      this._drawPreviewOrbit3D(entities, designW, designH, stageX, stageY, stageW, stageH, pal);
    } else {
      this._drawPreview2DAnalytical(entities, snap, pal);
    }

    gl.popClip();

    // Preview Bottom Telemetry Bar (56px)
    const fy = pv.y + pv.h - footH;
    gl.pushBox(pv.x + 8, fy + 6, pv.w - 16, footH - 12, pal.scrimStrong, {
      radius: 5, borderW: 1, border: pal.hairline,
    });
    const activeEnt = this._findEntityAtCursor() || entities.find((e) => e.id === this.inspectedEntityId);
    const line1 = activeEnt
      ? `ACTIVE #${activeEnt.id} (${activeEnt.kind}) · ${Math.round(activeEnt.w)}×${Math.round(activeEnt.h)} · WCAG ${(activeEnt.wcag_ratio || 0).toFixed(1)}:1 · ${activeEnt.oklch || ''}`
      : (this.legacyStatus?.status_banner || `LIVE VECTOR STAGE · ${entities.length} ENTITIES · 0 B Z-BUFFER`);
    const shaShort = String(snap.bundle_sha256 || '000000000000').slice(0, 12);
    const vmPass = snap.vm?.ran ? `VM ${snap.vm.passed}/${snap.vm.total}` : 'VM READY';
    const line2 = `BUNDLE SHA ${shaShort}  ·  ${vmPass}  ·  STALLS: ${snap.telemetry?.blocking_stalls || 0}  ·  TARGET: ${curVp.label}`;
    gl.pushText(this._clipText(line1, FONT_MONO_BOLD, 9.8, pv.w - 34), pv.x + 16, fy + 22, 9.8, FONT_MONO_BOLD, activeEnt ? pal.cyan : pal.ink);
    gl.pushText(this._clipText(line2, FONT_MONO, 9.2, pv.w - 34), pv.x + 16, fy + 39, 9.2, FONT_MONO, pal.muted);
  }

  _drawPreview2DAnalytical(entities, snap, pal) {
    const gl = this.gl;
    const st = this.previewStage;
    const canvasW = st.designW * st.scale;
    const canvasH = st.designH * st.scale;

    // Optional Desktop/Mobile device frame chrome
    const bgArr = Array.isArray(snap.bg_rgba) && snap.bg_rgba.length >= 4 ? snap.bg_rgba : [0.025, 0.045, 0.085, 1.0];
    const isMobFrame = this.viewportMode === 'mobile';
    const frameX = isMobFrame ? st.x + Math.max(0, (st.w - Math.min(st.w - 16, st.h * 0.48)) * 0.5) : st.originX;
    const frameW = isMobFrame ? Math.min(st.w - 16, st.h * 0.48) : canvasW;
    const frameH = isMobFrame ? st.h - 10 : canvasH;
    const effScale = isMobFrame ? Math.min((frameW - 12) / st.designW, (frameH - 28) / st.designH) : st.scale;
    const ox = isMobFrame ? frameX + (frameW - st.designW * effScale) * 0.5 : st.originX;
    const oy = isMobFrame ? st.y + 18 : st.originY;

    gl.pushBox(frameX, st.y + 2, frameW, frameH - 4, bgArr, {
      radius: isMobFrame ? 18 : 6,
      borderW: isMobFrame ? 2.5 : 1,
      border: isMobFrame ? pal.hairBright : pal.hairline,
    });
    if (isMobFrame) {
      gl.pushBox(frameX + frameW * 0.5 - 28, st.y + 7, 56, 5, pal.hairline, { radius: 2.5 });
    }

    // Painter-sort entities back-to-front by Z (0-byte hardware Z-buffer!)
    const ordered = entities.map((e, idx) => ({ e, idx }));
    ordered.sort((a, b) => (a.e.z || 0) - (b.e.z || 0) || a.idx - b.idx);

    const cursorEnt = this._findEntityAtCursor();

    const bgLum = 0.2126 * bgArr[0] + 0.7152 * bgArr[1] + 0.0722 * bgArr[2];
    const surfaceInk = bgLum < 0.45 ? [0.945, 0.961, 0.976, 1.0] : [0.059, 0.090, 0.165, 1.0];
    const stageRightX = ox + st.designW * effScale;

    for (const { e } of ordered) {
      const sx = ox + e.x * effScale;
      const sy = oy + e.y * effScale;
      const sw = Math.max(4, e.w * effScale);
      const sh = Math.max(4, e.h * effScale);
      const fill = Array.isArray(e.fill) && e.fill.length >= 4 ? e.fill : [0.16, 0.22, 0.34, 1.0];
      const stroke = Array.isArray(e.stroke) && e.stroke.length >= 4 && e.stroke[3] > 0.01 ? e.stroke : null;
      const textCol = Array.isArray(e.text_color) && e.text_color.length >= 4 ? e.text_color : pal.ink;
      const rad = Math.min(Math.min(sw, sh) * 0.5, (e.radius || 0) * effScale);
      const isHov = e.id === this.hoveredPreviewEntityId;
      const isElongatedCapsule = e.kind === 'capsule' && Math.max(sw / Math.max(1, sh), sh / Math.max(1, sw)) > 1.5;

      if (isElongatedCapsule) {
        gl.pushBox(sx, sy, sw, sh, fill, {
          radius: Math.min(sw, sh) * 0.5,
          borderW: 1.2,
          border: stroke || [1, 1, 1, 0.26],
          glow: 6,
        });
      } else if (e.kind === 'sphere' || e.kind === 'torus' || e.kind === 'box3d' || e.kind === 'capsule' || e.kind === 'superquadric') {
        const mesh =
          e.kind === 'sphere' ? MESH_SPHERE :
          e.kind === 'torus' ? MESH_TORUS :
          e.kind === 'box3d' ? MESH_BOX :
          e.kind === 'capsule' ? MESH_CAPSULE : MESH_SUPERQ;
        const rotY = this.animTime * 0.65 + (e.x * 0.01);
        const rotX = e.kind === 'torus' ? 0.58 : 0.28;
        draw3DMeshInScreenRect(gl, mesh, sx + sw * 0.5, sy + sh * 0.5, sw * 0.48, sh * 0.48, fill, rotY, rotX, this.animTime, 4, 0.0);
      } else if (e.kind === 'splat_view' || e.kind === 'data_splat') {
        gl.pushBox(sx, sy, sw, sh, [0.012, 0.022, 0.045, 0.96], {
          radius: Math.max(4, rad), borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.45],
        });
        const cloud = buildEntitySplatCloud(`${e.id}:${snap.bundle_sha256 || ''}`, this.animTime, 240);
        gl.drawCustomSplats2D(cloud.buf, cloud.count, sx + 2, sy + 2, sw - 4, sh - 4, cloud.plateW, cloud.plateH, 0.0);
        gl.pushText('2DGS SPLAT VIEWPORT · 0 B Z-BUF', sx + 8, sy + sh - 8, Math.max(8, 9 * effScale), FONT_MONO_BOLD, pal.cyan);
      } else if (e.kind === 'switch') {
        // Real animated toggle switch with track + circular thumb knob!
        const target = e.checked ? 1.0 : 0.0;
        const prev = this.switchAnimMap.has(e.id) ? this.switchAnimMap.get(e.id) : target;
        const t = prev + (target - prev) * 0.28;
        this.switchAnimMap.set(e.id, Math.abs(target - t) < 0.01 ? target : t);

        const trackH = Math.min(sh * 0.72, 24 * effScale);
        const trackW = Math.max(trackH * 1.9, 44 * effScale);
        const ty = sy + (sh - trackH) * 0.5;
        const trackOff = [0.22, 0.27, 0.36, 1.0];
        const trackOn = [0.10, 0.68, 0.48, 1.0];
        const trackCol = lerpCol(trackOff, trackOn, t);
        gl.pushBox(sx, ty, trackW, trackH, trackCol, {
          radius: trackH * 0.5,
          borderW: 1.2,
          border: e.checked ? pal.emerald : pal.hairBright,
          glow: e.checked ? 7 : 0,
        });
        const knobR = trackH * 0.39;
        const knobX = sx + trackH * 0.5 + t * (trackW - trackH);
        gl.pushCircle(knobX, ty + trackH * 0.5, knobR, [0.97, 0.98, 1.0, 1.0], {
          borderW: 1, border: [0.05, 0.10, 0.18, 0.35], glow: 4,
        });
        const stateLbl = e.text ? `${e.text} (${e.checked ? 'ON' : 'OFF'})` : (e.checked ? 'ON' : 'OFF');
        const fsz = Math.max(8.5, Math.min(13.0, 11.8 * effScale));
        const availLblW = Math.max(24, Math.min(stageRightX - (sx + trackW + 14), Math.max(sw - trackW - 6, 140 * effScale)));
        gl.pushText(this._clipText(stateLbl, FONT_SANS_BOLD, fsz, availLblW), sx + trackW + 8, sy + sh * 0.5 + fsz * 0.35, fsz, FONT_SANS_BOLD, surfaceInk);
      } else if (e.kind === 'checkbox' || e.kind === 'radio') {
        const boxSz = Math.min(sh * 0.75, 18 * effScale);
        const by = sy + (sh - boxSz) * 0.5;
        const isRadio = e.kind === 'radio';
        gl.pushBox(sx, by, boxSz, boxSz, e.checked ? pal.cyan : [0.08, 0.12, 0.20, 0.95], {
          radius: isRadio ? boxSz * 0.5 : 3,
          borderW: 1.4,
          border: e.checked ? pal.cyan : pal.hairBright,
        });
        if (e.checked) {
          if (isRadio) gl.pushCircle(sx + boxSz * 0.5, by + boxSz * 0.5, boxSz * 0.24, pal.bg);
          else gl.pushText('✓', sx + boxSz * 0.18, by + boxSz * 0.82, boxSz * 0.85, FONT_SANS_BOLD, pal.bg);
        }
        if (e.text) {
          let fsz = Math.max(8.5, Math.min(12.2, 11.4 * effScale));
          const lblX = sx + boxSz + 6;
          // Expand label width cleanly up to the next sibling on the same row (or stage right edge)
          let rightLimit = stageRightX - 14;
          for (const sib of entities) {
            if (sib.id === e.id || sib.kind === 'panel' || sib.kind === 'row' || sib.kind === 'col' || sib.kind === 'card') continue;
            const yOverlap = sib.y < e.y + e.h - 2 && sib.y + sib.h > e.y + 2;
            if (yOverlap && sib.x > e.x + 8) {
              const sibLeftPx = ox + sib.x * effScale - 6;
              if (sibLeftPx > lblX + 20 && sibLeftPx < rightLimit) rightLimit = sibLeftPx;
            }
          }
          const availCbW = Math.max(24, Math.max(sw - boxSz - 6, rightLimit - lblX));
          const natW = this.fontBank.measureWidth(e.text, FONT_SANS, fsz);
          if (natW > availCbW && natW > 1) {
            fsz = Math.max(8.5, fsz * (availCbW / natW));
          }
          gl.pushText(this._clipText(e.text, FONT_SANS, fsz, availCbW), lblX, sy + sh * 0.5 + fsz * 0.35, fsz, FONT_SANS, surfaceInk);
        }
      } else if (e.kind === 'slider') {
        const val = Math.max(0, Math.min(1, Number(e.value ?? 0.5)));
        const trH = Math.max(4, 6 * effScale);
        const ty = sy + (sh - trH) * 0.5;
        gl.pushBox(sx, ty, sw, trH, [0.18, 0.24, 0.34, 0.9], { radius: trH * 0.5 });
        gl.pushBox(sx, ty, Math.max(trH, sw * val), trH, pal.cyan, { radius: trH * 0.5, fillB: pal.emerald, gradMode: 1 });
        gl.pushCircle(sx + sw * val, ty + trH * 0.5, Math.max(6, 8 * effScale), [0.96, 0.98, 1.0, 1.0], {
          borderW: 1.5, border: pal.cyan, glow: 6,
        });
      } else if (e.kind === 'progress' || e.kind === 'meter') {
        const val = Math.max(0, Math.min(1, Number(e.value ?? 0.68)));
        gl.pushBox(sx, sy, sw, sh, [0.12, 0.18, 0.28, 0.9], { radius: sh * 0.5, borderW: 1, border: pal.hairline });
        gl.pushBox(sx + 1, sy + 1, Math.max(sh - 2, (sw - 2) * val), sh - 2, pal.cyan, {
          radius: (sh - 2) * 0.5, fillB: pal.emerald, gradMode: 1,
        });
      } else if (e.kind === 'line') {
        gl.pushLine2D(sx, sy + sh * 0.5, sx + sw, sy + sh * 0.5, Math.max(1.2, 1.8 * effScale), stroke || fill);
      } else {
        // panel / card / header / button / input / badge / text
        const isTextOnly = e.kind === 'text' && fill[3] < 0.05;
        if (!isTextOnly && fill[3] > 0.02) {
          const isBtn = e.kind === 'button';
          const isInput = e.kind === 'input';
          gl.pushBox(sx, sy, sw, sh, fill, {
            radius: Math.max(isBtn ? 6 * effScale : 0, rad),
            borderW: isHov ? 1.6 : stroke ? 1.1 : isBtn || isInput ? 1.0 : 0.75,
            border: isHov ? pal.cyan : stroke || (isInput ? pal.hairBright : [1, 1, 1, 0.12]),
            glow: isHov && isBtn ? 9 : 0,
          });
        }
        if (e.text) {
          const isCentered = e.kind === 'button' || e.kind === 'badge' || e.kind === 'chip';
          const baseSz = e.kind === 'header' ? 15.5 : e.kind === 'badge' ? 10.5 : 13.0;
          const fsz = Math.max(7.5, Math.min(20, baseSz * effScale));
          const fid = isCentered || e.kind === 'header' ? FONT_SANS_BOLD : FONT_SANS;
          let maxClipW = Math.max(16, sw - 14);
          if (isTextOnly) {
            // Standalone text inside a wider container panel/header uses the enclosing container's width
            let parentRight = stageRightX - 18;
            let bestArea = Infinity;
            for (const cand of entities) {
              if (cand.id === e.id || cand.kind === 'text') continue;
              if (e.x >= cand.x - 2 && e.y >= cand.y - 2 && e.x <= cand.x + cand.w && e.y <= cand.y + cand.h) {
                const area = cand.w * cand.h;
                if (area < bestArea) {
                  bestArea = area;
                  parentRight = ox + (cand.x + cand.w) * effScale - 10;
                }
              }
            }
            maxClipW = Math.max(maxClipW, parentRight - sx - 10 * effScale);
          }
          const clipped = this._clipText(e.text, fid, fsz, maxClipW);
          const tw = this.fontBank.measureWidth(clipped, fid, fsz);
          const tx = isCentered ? sx + Math.max(6, (sw - tw) * 0.5) : sx + 10 * effScale;
          const ty =
            isCentered || e.kind === 'input' || e.kind === 'header' || sh < 44
              ? sy + sh * 0.5 + fsz * 0.35
              : sy + 10 * effScale + fsz * 0.85;
          gl.pushText(clipped, tx, ty, fsz, fid, textCol);
        }
      }

      // Code -> Preview subtle highlight when cursor is inside this entity's DSL span!
      const isCursorMatch = cursorEnt && cursorEnt.id === e.id;
      const isInspected = this.inspectedEntityId === e.id;
      if (isCursorMatch || isInspected || (this.inspectMode && isHov)) {
        const hiCol = this.inspectMode && isHov ? pal.amber : pal.cyan;
        gl.pushDashedRoundedRect(sx - 2, sy - 2, sw + 4, sh + 4, Math.max(4, rad + 2), 1.6, hiCol, [6, 4]);
      }
    }

    // Figma-Dev-Mode Analytical Inspect HUD Callout
    if (this.inspectMode && this.hoveredPreviewEntityId) {
      const he = entities.find((x) => x.id === this.hoveredPreviewEntityId);
      if (he) {
        const sx = ox + he.x * effScale;
        const sy = oy + he.y * effScale;
        const hudTxt = `#${he.id} · ${he.kind} · ${Math.round(he.w)}×${Math.round(he.h)} · WCAG ${(he.wcag_ratio || 0).toFixed(1)}:1 · L${he.span?.[2] || 1}`;
        const hw = this.fontBank.measureWidth(hudTxt, FONT_MONO_BOLD, 9.8) + 16;
        const hx = Math.max(st.x + 4, Math.min(st.x + st.w - hw - 4, sx));
        const hy = sy > st.y + 30 ? sy - 26 : sy + he.h * effScale + 6;
        gl.pushBox(hx, hy, hw, 22, [0.02, 0.04, 0.09, 0.95], { radius: 4, borderW: 1.2, border: pal.amber });
        gl.pushText(hudTxt, hx + 8, hy + 14.5, 9.8, FONT_MONO_BOLD, pal.amber);
      }
    }
  }

  _drawPreviewOrbit3D(entities, designW, designH, sx, sy, sw, sh, pal) {
    const gl = this.gl;
    gl.pushBox(sx, sy + 2, sw, sh - 4, [0.014, 0.024, 0.052, 0.96], {
      radius: 6, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.35],
    });
    const eyeR = 5.4;
    const yaw = this.orbitYaw + this.animTime * 0.14;
    const pitch = this.orbitPitch;
    const eye = [
      eyeR * Math.cos(pitch) * Math.sin(yaw),
      eyeR * Math.sin(pitch),
      eyeR * Math.cos(pitch) * Math.cos(yaw),
    ];
    const proj = mat4Persp(0.75, Math.max(0.5, sw / Math.max(1, sh)), 0.1, 40.0);
    const view = mat4LookAt(eye, [0, 0, 0], [0, 1, 0]);
    const vp = mat4Mul(proj, view);
    // Map world [-2.2..2.2] to screen rect inside (sx, sy, sw, sh)
    const aspectX = sw / gl.cssW;
    const aspectY = sh / gl.cssH;
    const offX = ((sx + sw * 0.5) / gl.cssW) * 2 - 1;
    const offY = 1 - ((sy + sh * 0.5) / gl.cssH) * 2;
    const subMvp = mat4Mul(
      new Float32Array([
        aspectX, 0, 0, 0,
        0, aspectY, 0, 0,
        0, 0, 1, 0,
        offX, offY, 0, 1,
      ]),
      vp,
    );

    // Exploded BSP 3D Layer Stack (back-to-front painter sorted!)
    const tris = [];
    const scaleX = 3.2 / Math.max(1, designW);
    const scaleY = 2.6 / Math.max(1, designH);
    const pushQuad3D = (x0, y0, x1, y1, z, col, kind = 4) => {
      const n = [0, 0, 1];
      const d = (x0 + x1) * 0.5 * eye[0] + (y0 + y1) * 0.5 * eye[1] + z * eye[2];
      tris.push({ d, a: [x0, y0, z], b: [x1, y0, z], c: [x1, y1, z], n, col, kind });
      tris.push({ d, a: [x0, y0, z], b: [x1, y1, z], c: [x0, y1, z], n, col, kind });
    };
    pushQuad3D(-1.75, -1.4, 1.75, 1.4, -0.35, [0.06, 0.12, 0.22, 0.65], 2);

    entities.forEach((e, idx) => {
      const wx0 = (e.x - designW * 0.5) * scaleX;
      const wx1 = (e.x + e.w - designW * 0.5) * scaleX;
      const wy1 = (designH * 0.5 - e.y) * scaleY;
      const wy0 = (designH * 0.5 - (e.y + e.h)) * scaleY;
      const zLayer = (e.z || 0) * 0.08 + idx * 0.045;
      const col = Array.isArray(e.fill) && e.fill.length >= 4 && e.fill[3] > 0.05 ? e.fill : [0.22, 0.74, 0.97, 0.88];
      const kind = e.kind === 'sphere' || e.kind === 'torus' ? 1 : 4;
      pushQuad3D(wx0, wy0, wx1, wy1, zLayer, col, kind);
    });

    tris.sort((u, v) => u.d - v.d);
    const buf = new Float32Array(tris.length * 3 * 15);
    let ptr = 0;
    for (const t of tris) {
      const vs = [[t.a, [1, 0, 0]], [t.b, [0, 1, 0]], [t.c, [0, 0, 1]]];
      for (const [p, bary] of vs) {
        buf[ptr++] = p[0]; buf[ptr++] = p[1]; buf[ptr++] = p[2];
        buf[ptr++] = t.n[0]; buf[ptr++] = t.n[1]; buf[ptr++] = t.n[2];
        buf[ptr++] = t.col[0]; buf[ptr++] = t.col[1]; buf[ptr++] = t.col[2]; buf[ptr++] = t.col[3];
        buf[ptr++] = bary[0]; buf[ptr++] = bary[1]; buf[ptr++] = bary[2];
        buf[ptr++] = t.kind; buf[ptr++] = 1.0;
      }
    }
    gl.draw3DTris(buf, tris.length * 3, subMvp, eye, this.animTime, 0.0);
    gl.pushText('EXPLODED 3D BSP STACK · 0 B HARDWARE Z-BUFFER · DRAG TO ORBIT', sx + 12, sy + 20, 9.8, FONT_MONO_BOLD, pal.cyan);
  }

  _drawPreviewOled1Bit(entities, designW, designH, sx, sy, sw, sh, pal) {
    const gl = this.gl;
    const vram = rasterizeEntitiesToOled128x64(entities, designW, designH);
    const lcdW = Math.min(sw - 36, (sh - 74) * 2.0);
    const lcdH = lcdW * 0.5;
    const lx = sx + (sw - lcdW) * 0.5;
    const ly = sy + (sh - lcdH) * 0.5 - 6;
    gl.pushBox(lx - 14, ly - 24, lcdW + 28, lcdH + 54, [0.04, 0.05, 0.08, 0.96], {
      radius: 12, borderW: 1.8, border: pal.amber, glow: 10,
    });
    gl.pushText('CLASS 1A · 128×64 1-BIT MONO OLED (1,024 B VRAM · Q16.16)', lx, ly - 8, 9.5, FONT_MONO_BOLD, pal.amber);
    gl.drawFlipperLcd(vram, lx, ly, lcdW, lcdH);
    gl.pushText('STATELESS PROJECTION FROM SAME VUX-DSL EQUATION-SoR', lx, ly + lcdH + 18, 9.2, FONT_MONO, pal.muted);
  }

  _drawPreviewBrailleTty(entities, designW, designH, sx, sy, sw, sh, pal) {
    const gl = this.gl;
    const { W, H, dots } = rasterizeEntitiesToBrailleDots160x96(entities, designW, designH);
    const padX = 12;
    const hdrH = 26;
    const footH = 22;
    gl.pushBox(sx, sy + 2, sw, sh - 4, [0.014, 0.030, 0.024, 0.98], {
      radius: 6, borderW: 1.2, border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.55],
    });
    gl.pushText(
      this._clipText('CLASS 0 · 80×24 BRAILLE TTY (160×96 DOTS · <= 8 KiB · ZERO GPU)', FONT_MONO_BOLD, 9.6, sw - 24),
      sx + padX, sy + 19, 9.6, FONT_MONO_BOLD, pal.emerald,
    );

    const innerX = sx + padX;
    const innerY = sy + hdrH;
    const innerW = Math.max(80, sw - padX * 2);
    const innerH = Math.max(48, sh - hdrH - footH - 4);
    gl.pushBox(innerX, innerY, innerW, innerH, [0.008, 0.020, 0.016, 1.0], {
      radius: 4, borderW: 1, border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.25],
    });

    // Strict scissor clip + aspect-preserved 80x24 tactile Braille cell matrix (2x4 analytical SDF dots/cell!)
    gl.pushClip(innerX + 2, innerY + 2, innerW - 4, innerH - 4);
    const cellAspect = 0.58; // standard 2x4 Braille cell width:height ratio
    const cellW = Math.min((innerW - 12) / 80, ((innerH - 12) / 24) * cellAspect);
    const cellH = cellW / cellAspect;
    const gridW = cellW * 80;
    const gridH = cellH * 24;
    const ox = innerX + (innerW - gridW) * 0.5;
    const oy = innerY + (innerH - gridH) * 0.5;
    const dotR = Math.max(0.85, Math.min(1.85, cellW * 0.165));

    let litDots = 0;
    for (let cy = 0; cy < 24; cy++) {
      const cellY0 = oy + cy * cellH;
      for (let cx = 0; cx < 80; cx++) {
        const cellX0 = ox + cx * cellW;
        for (let dy = 0; dy < 4; dy++) {
          const rowOff = (cy * 4 + dy) * W + cx * 2;
          const py = cellY0 + (0.14 + dy * 0.24) * cellH;
          if (dots[rowOff]) {
            gl.pushCircle(cellX0 + 0.28 * cellW, py, dotR, pal.emerald);
            litDots++;
          }
          if (dots[rowOff + 1]) {
            gl.pushCircle(cellX0 + 0.72 * cellW, py, dotR, pal.emerald);
            litDots++;
          }
        }
      }
    }
    gl.popClip();

    const footTxt = `80×24 CELLS · ${litDots} ANALYTICAL SDF BRAILLE DOTS · 0 FALLBACK GLYPHS`;
    gl.pushText(this._clipText(footTxt, FONT_MONO, 9.0, sw - 24), sx + padX, sy + sh - 9, 9.0, FONT_MONO, pal.muted);
  }

  // =========================================================================
  // 5. Collapsible Bottom Inspector Drawer (4 Scrollable Tabs)
  // =========================================================================
  _drawInspectorDrawer(lay, pal) {
    const gl = this.gl;
    const dr = lay.drawer;
    const hdrH = 30;

    // Resizable top sash (desktop)
    if (!lay.mobile) {
      this.registerHit({
        label: 'drawer_sash',
        actionKind: 'drawerSash',
        x: dr.x,
        y: dr.y - 4,
        w: dr.w,
        h: 8,
        cursor: 'ns-resize',
      });
    }

    gl.pushBox(dr.x, dr.y, dr.w, dr.h, pal.bgElev, { radius: 6, borderW: 1, border: pal.hairline });
    gl.pushBox(dr.x, dr.y, dr.w, hdrH, pal.scrimStrong, {
      radius: 6, borderW: 1, flags: 1, border: pal.hairline,
    });

    const snap = this.snapshot || {};
    const tel = snap.telemetry || {};
    const vm = snap.vm || {};
    const badges = [
      `${tel.error_count || 0}/${tel.warning_count || 0}`,
      vm.ran ? `${vm.passed}/${vm.total}` : 'RUN',
      `${(snap.entities || []).length}`,
      `${(snap.events || []).length}`,
    ];

    let tx = dr.x + 8;
    for (const tab of DRAWER_TABS) {
      const active = this.drawerTab === tab.idx;
      const lbl = `${tab.label} [${badges[tab.idx]}]`;
      const tw = this.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.8, 0.3) + 16;
      if (tx + tw > dr.x + dr.w - 60) break;
      gl.pushBox(tx, dr.y + 3, tw, 24, active ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.14] : [0, 0, 0, 0], {
        radius: 4, borderW: active ? 1 : 0, border: active ? pal.cyan : [0, 0, 0, 0],
      });
      if (active) gl.pushBox(tx + 2, dr.y + hdrH - 2, tw - 4, 2, pal.cyan);
      const col =
        tab.idx === 0 && (tel.error_count || 0) > 0 ? pal.rose :
        tab.idx === 1 && vm.ran ? (vm.failed === 0 ? pal.emerald : pal.rose) :
        active ? pal.cyan : pal.muted;
      gl.pushText(lbl, tx + 8, dr.y + 18.5, 9.8, FONT_MONO_BOLD, col, { letterSpacing: 0.3 });
      this.registerHit({
        label: `drawer_tab_${tab.idx}`, x: tx, y: dr.y + 3, w: tw, h: 24, cursor: 'pointer',
        onClick: () => {
          if (this.drawerTab === tab.idx && !this.drawerOpen) this.drawerOpen = true;
          this.drawerTab = tab.idx;
          this.drawerOpen = true;
          this.drawerScrollY = 0;
          this.drawerScrollTarget = 0;
        },
      });
      tx += tw + 6;
    }

    // Drawer right controls: Collapse chevron + contextual action
    let rx = dr.x + dr.w - 8;
    if (!lay.mobile) {
      rx -= 28;
      gl.pushBox(rx, dr.y + 3, 28, 24, [0, 0, 0, 0], { radius: 4, borderW: 1, border: pal.hairline });
      gl.pushText(this.drawerOpen ? '▼' : '▲', rx + 8, dr.y + 18.5, 10, FONT_MONO_BOLD, pal.muted);
      this.registerHit({
        label: 'drawer_toggle', x: rx, y: dr.y + 3, w: 28, h: 24, cursor: 'pointer',
        onClick: () => { this.drawerOpen = !this.drawerOpen; },
      });
      rx -= 6;
    }

    if (this.drawerOpen && this.drawerTab === 1 && vm.junit_xml) {
      const jLbl = 'COPY JUNIT';
      const jw = this.fontBank.measureWidth(jLbl, FONT_MONO_BOLD, 9.4) + 14;
      rx -= jw;
      gl.pushBox(rx, dr.y + 4, jw, 22, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.10], { radius: 4, borderW: 1, border: pal.cyan });
      gl.pushText(jLbl, rx + 7, dr.y + 18, 9.4, FONT_MONO_BOLD, pal.cyan);
      this.registerHit({
        label: 'copy_junit_btn', x: rx, y: dr.y + 4, w: jw, h: 22, cursor: 'pointer',
        onClick: () => this.copyToClipboard(vm.junit_xml, 'Copied JUnit XML receipt'),
      });
    } else if (this.drawerOpen && this.drawerTab === 0 && (tel.fixable_count || 0) > 0) {
      const fLbl = `APPLY ALL (${tel.fixable_count})`;
      const fw = this.fontBank.measureWidth(fLbl, FONT_MONO_BOLD, 9.4) + 14;
      rx -= fw;
      gl.pushBox(rx, dr.y + 4, fw, 22, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14], { radius: 4, borderW: 1, border: pal.emerald });
      gl.pushText(fLbl, rx + 7, dr.y + 18, 9.4, FONT_MONO_BOLD, pal.emerald);
      this.registerHit({
        label: 'fix_all_btn', x: rx, y: dr.y + 4, w: fw, h: 22, cursor: 'pointer',
        onClick: () => { this.execWasmAction(ACT_APPLY_ALL_FIXES, 0); this.showToast('All QuickFixes applied'); },
      });
    }

    if (!this.drawerOpen || dr.h <= hdrH + 10) return;

    // Clipped Drawer Body
    const bodyY = dr.y + hdrH + 4;
    const bodyH = dr.h - hdrH - 8;
    gl.pushClip(dr.x + 6, bodyY, dr.w - 12, bodyH);

    let totalContentH = bodyH;
    if (this.drawerTab === 0) totalContentH = this._drawDrawerProblems(dr.x + 8, bodyY, dr.w - 16, bodyH, pal);
    else if (this.drawerTab === 1) totalContentH = this._drawDrawerEquationVm(dr.x + 8, bodyY, dr.w - 16, bodyH, pal);
    else if (this.drawerTab === 2) totalContentH = this._drawDrawerInspector(dr.x + 8, bodyY, dr.w - 16, bodyH, pal);
    else totalContentH = this._drawDrawerScopesEvents(dr.x + 8, bodyY, dr.w - 16, bodyH, pal);

    const maxDS = Math.max(0, totalContentH - bodyH);
    this.drawerScrollTarget = Math.max(0, Math.min(maxDS, this.drawerScrollTarget));
    this.drawerScrollY = Math.max(0, Math.min(maxDS, this.drawerScrollY));

    gl.popClip();
  }

  _drawDrawerProblems(x, y, w, h, pal) {
    const gl = this.gl;
    const diags = this.snapshot?.diagnostics || [];
    if (diags.length === 0) {
      const okMsg = '✓ 0 SYNTAX OR EQUATION DIAGNOSTICS — ALL ANALYTICAL & WCAG INVARIANTS VERIFIED';
      gl.pushText(this._clipText(okMsg, FONT_MONO_BOLD, 10.6, w - 12), x + 6, y + 22, 10.6, FONT_MONO_BOLD, pal.emerald);
      const vm = this.snapshot?.vm;
      if (vm && vm.ran) {
        const msg = `EQUATION VM: ${vm.passed}/${vm.total} CASES PASS  ·  SUITE SHA ${String(vm.suite_sha256 || '').slice(0, 16)}`;
        gl.pushText(this._clipText(msg, FONT_MONO, 10.0, w - 12), x + 6, y + 44, 10.0, FONT_MONO, vm.failed === 0 ? pal.cyan : pal.rose);
      }
      return 64;
    }

    const rowH = 44;
    let cy = y - this.drawerScrollY;
    for (let i = 0; i < diags.length; i++) {
      const d = diags[i];
      if (cy + rowH >= y && cy <= y + h) {
        const sevCol = d.severity === 'error' ? pal.rose : d.severity === 'warning' ? pal.amber : pal.cyan;
        gl.pushBox(x, cy, w, rowH - 4, pal.codeBg, { radius: 4, borderW: 1, border: [sevCol[0], sevCol[1], sevCol[2], 0.45] });
        gl.pushBox(x, cy, 3, rowH - 4, sevCol);

        const fixReserve = d.fix_title ? 102 : 14;
        const msg = `L${d.line}:C${d.col} [${d.code}] ${d.message}`;
        gl.pushText(this._clipText(msg, FONT_MONO_BOLD, 10.4, w - fixReserve - 16), x + 10, cy + 15.5, 10.4, FONT_MONO_BOLD, sevCol);
        gl.pushText(this._clipText(`TIP: ${d.tip}`, FONT_SANS, 10.2, w - fixReserve - 16), x + 10, cy + 32, 10.2, FONT_SANS, pal.muted);

        this.registerHit({
          label: `diag_row_${i}`, x, y: Math.max(y, cy), w: w - fixReserve, h: rowH - 4, cursor: 'pointer',
          onClick: () => this.jumpToSpan(d.start || 0, d.end || d.start || 0, true),
        });

        if (d.fix_title) {
          const fx = x + w - 92;
          const fy = cy + 8;
          gl.pushBox(fx, fy, 84, 24, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.16], {
            radius: 4, borderW: 1, border: pal.emerald,
          });
          gl.pushText('APPLY FIX', fx + 10, fy + 15.5, 9.6, FONT_MONO_BOLD, pal.emerald);
          this.registerHit({
            id: HIT_QUICKFIX_BASE + i,
            label: `apply_fix_${i}`,
            x: fx, y: Math.max(y, fy), w: 84, h: 24, cursor: 'pointer',
            onClick: () => {
              this.execWasmAction(ACT_APPLY_FIX, d.idx !== undefined ? d.idx : i);
              this.showToast(`Applied: ${d.fix_title}`);
            },
          });
        }
      }
      cy += rowH;
    }
    return diags.length * rowH + 8;
  }

  _drawDrawerEquationVm(x, y, w, h, pal) {
    const gl = this.gl;
    const vm = this.snapshot?.vm;
    if (!vm || !vm.cases || vm.cases.length === 0) {
      this._drawWrappedSimple(
        'No `journey` or `test` blocks declared in this file. Add a `journey "..." { assert_wcag_contrast(...) }` block and click RUN VM.',
        x + 6, y + 20, w - 14, 10.8, FONT_SANS, pal.muted, 3,
      );
      return 48;
    }
    let cy = y - this.drawerScrollY;
    for (const c of vm.cases) {
      const hdrH = 24;
      if (cy + hdrH >= y && cy <= y + h) {
        const col = c.passed ? pal.emerald : pal.rose;
        gl.pushBox(x, cy, w, hdrH, pal.codeBg, { radius: 4, borderW: 1, border: [col[0], col[1], col[2], 0.45] });
        gl.pushText(`${c.passed ? '✓ PASS' : '✕ FAIL'}  ${c.name}  (${c.steps.length} equations)`, x + 10, cy + 16, 10.4, FONT_MONO_BOLD, col);
      }
      cy += hdrH + 4;
      for (const st of c.steps || []) {
        const sh = 20;
        if (cy + sh >= y && cy <= y + h) {
          const sc = st.passed ? pal.emerald : pal.rose;
          gl.pushText(st.passed ? '✓' : '✕', x + 12, cy + 14, 10.5, FONT_MONO_BOLD, sc);
          gl.pushText(this._clipText(`${st.verb}  ${st.equation}`, FONT_MONO, 10.2, w * 0.56), x + 28, cy + 14, 10.2, FONT_MONO, pal.ink);
          gl.pushText(this._clipText(st.detail || '', FONT_SANS, 10.0, w * 0.36), x + Math.round(w * 0.60), cy + 14, 10.0, FONT_SANS, pal.muted);
        }
        cy += sh;
      }
      cy += 6;
    }
    return cy - (y - this.drawerScrollY) + 8;
  }

  _drawDrawerInspector(x, y, w, h, pal) {
    const gl = this.gl;
    const entities = this.snapshot?.entities || [];
    if (entities.length === 0) {
      gl.pushText('No compiled entities on active screen.', x + 6, y + 22, 11, FONT_SANS, pal.muted);
      return 40;
    }
    const rowH = 26;
    let cy = y - this.drawerScrollY;
    for (let i = 0; i < entities.length; i++) {
      const e = entities[i];
      if (cy + rowH >= y && cy <= y + h) {
        const isSel = e.id === this.inspectedEntityId;
        gl.pushBox(x, cy, w, rowH - 2, isSel ? pal.rowSel : i % 2 === 1 ? pal.rowAlt : [0, 0, 0, 0], { radius: 3 });
        if (isSel) gl.pushBox(x, cy, 2.5, rowH - 2, pal.cyan);
        const c1 = Math.round(w * 0.22);
        const c2 = Math.round(w * 0.36);
        const c3 = Math.round(w * 0.54);
        const c4 = Math.round(w * 0.74);
        gl.pushText(this._clipText(`#${e.id}`, FONT_MONO_BOLD, 10.2, c1 - 12), x + 8, cy + 16.5, 10.2, FONT_MONO_BOLD, pal.cyan);
        gl.pushText(this._clipText(e.kind, FONT_MONO, 10, c2 - c1 - 8), x + c1, cy + 16.5, 10, FONT_MONO, pal.amber);
        gl.pushText(`${Math.round(e.x)},${Math.round(e.y)} ${Math.round(e.w)}×${Math.round(e.h)}`, x + c2, cy + 16.5, 9.8, FONT_MONO, pal.ink);
        const wcagCol = (e.wcag_ratio || 0) >= 4.5 ? pal.emerald : pal.rose;
        gl.pushText(`WCAG ${(e.wcag_ratio || 0).toFixed(1)}:1`, x + c3, cy + 16.5, 9.8, FONT_MONO_BOLD, wcagCol);
        gl.pushText(this._clipText(`${e.oklch || ''} · L${e.span?.[2] || 1}`, FONT_MONO, 9.5, w - c4 - 8), x + c4, cy + 16.5, 9.5, FONT_MONO, pal.muted);

        this.registerHit({
          label: `entity_row_${e.id}`, x, y: Math.max(y, cy), w, h: rowH - 2, cursor: 'pointer',
          onClick: () => {
            this.inspectedEntityId = e.id;
            if (e.span && e.span.length >= 2) this.jumpToSpan(e.span[0], e.span[1], true);
          },
        });
      }
      cy += rowH;
    }
    return entities.length * rowH + 8;
  }

  _drawDrawerScopesEvents(x, y, w, h, pal) {
    const gl = this.gl;
    const scopes = this.snapshot?.scopes || [];
    const events = this.snapshot?.events || [];
    const halfW = Math.floor(w * 0.48);

    gl.pushText(this._clipText(`5-TIER SCOPE STORE (${scopes.length})`, FONT_MONO_BOLD, 9.8, halfW - 6), x + 4, y + 14, 9.8, FONT_MONO_BOLD, pal.cyan);
    let ly = y + 24 - this.drawerScrollY;
    for (const s of scopes) {
      if (ly + 18 >= y + 18 && ly <= y + h) {
        const sTxt = `[${(s.level || '').slice(0, 2).toUpperCase()}] ${s.key} = ${s.value}`;
        gl.pushText(this._clipText(sTxt, FONT_MONO, 9.8, halfW - 10), x + 6, ly + 12, 9.8, FONT_MONO, pal.ink);
      }
      ly += 18;
    }

    const rx = x + halfW + 12;
    gl.pushBox(x + halfW + 4, y + 4, 1, h - 8, pal.hairline);
    gl.pushText(this._clipText(`NON-BLOCKING EVENT LOG (${events.length} · 0 STALLS)`, FONT_MONO_BOLD, 9.8, w - halfW - 16), rx, y + 14, 9.8, FONT_MONO_BOLD, pal.emerald);
    let ry = y + 24 - this.drawerScrollY;
    for (const ev of events.slice(-16).reverse()) {
      if (ry + 18 >= y + 18 && ry <= y + h) {
        gl.pushText(this._clipText(`#${ev.seq} ${ev.kind} ${ev.target || ''} ${ev.detail || ''}`, FONT_MONO, 9.8, w - halfW - 18), rx, ry + 12, 9.8, FONT_MONO, pal.muted);
      }
      ry += 18;
    }
    return Math.max(scopes.length, events.length) * 18 + 34;
  }

  // =========================================================================
  // 6. Bottom Determinism & Telemetry Status Bar (24px)
  // =========================================================================
  _drawStatusBar(lay, pal) {
    const gl = this.gl;
    const y = lay.H - lay.statusH;
    gl.pushBox(0, y, lay.W, lay.statusH, pal.scrimStrong, { borderW: 1, flags: 3, border: pal.hairline });

    const lc = this.offsetToLineCol(this.cursor);
    const sel = this.getSelection();
    const selTxt = sel.empty ? '' : ` (Sel ${sel.end - sel.start})`;
    const leftTxt = lay.mobile
      ? `Ln ${lc.line + 1}, Col ${lc.col + 1}${selTxt}`
      : `Ln ${lc.line + 1}, Col ${lc.col + 1}${selTxt}  ·  UTF-8  ·  VUX-DSL  ·  Undo:${this.undoStack.length}`;
    gl.pushText(leftTxt, 10, y + 16, 9.6, FONT_MONO, pal.muted);

    const sha = String(this.snapshot?.bundle_sha256 || '000000000000').slice(0, 10);
    const st = gl.stats;
    const rightTxt = lay.mobile
      ? `Z:0B · DOM:0 · ${this.lastRenderMs.toFixed(1)}ms`
      : `SHA:${sha}  ·  Z-BUF:0 B  ·  DOM:0  ·  IMPORTS:${this.wasmImportsCount}  ·  TRIS:${this.lastUiTris}  ·  GLYPHS:${st.glyphCount}  ·  ${this.lastRenderMs.toFixed(1)}ms`;
    const rw = this.fontBank.measureWidth(rightTxt, FONT_MONO_BOLD, 9.5);
    if (lay.W - rw - 10 > 240 || lay.mobile) {
      gl.pushText(rightTxt, lay.W - rw - 10, y + 16, 9.5, FONT_MONO_BOLD, pal.cyan);
    }
  }

  // =========================================================================
  // 7. Floating Overlays (Autocomplete, SignatureHelp, Hover, ContextMenu, Popovers)
  // =========================================================================
  _caretScreenPos(lay) {
    const lc = this.offsetToLineCol(this.cursor);
    const x = lay.editor.x + lay.gutterW + 10 - this.scrollX + lc.col * this.charW;
    const y = lay.editor.y + 32 + lc.line * this.lineH - this.scrollY;
    return { x, y };
  }

  _drawSignatureHelp(lay, pal) {
    if (!lay.showEditor) return;
    const sig = this.snapshot?.signature;
    if (!sig || !sig.label) return;
    const gl = this.gl;
    const pos = this._caretScreenPos(lay);
    const w = Math.min(440, Math.max(220, lay.editor.w - 24));
    const h = 62;
    const sx = Math.max(lay.editor.x + 8, Math.min(lay.W - w - 12, pos.x));
    const sy = Math.max(lay.topH + lay.crumbH + 6, pos.y - h - 6);
    gl.pushBox(sx, sy, w, h, pal.bg, { radius: 6, borderW: 1.2, border: pal.cyan, glow: 12 });
    gl.pushText(this._clipText(sig.label, FONT_MONO_BOLD, 10.5, w - 20), sx + 10, sy + 18, 10.5, FONT_MONO_BOLD, pal.cyan);
    const paramText = (sig.params && sig.params[sig.active_param]) || sig.doc || '';
    gl.pushText(this._clipText(paramText, FONT_SANS, 10.5, w - 20), sx + 10, sy + 36, 10.5, FONT_SANS, pal.ink);
    if (sig.tip) gl.pushText(this._clipText(`TIP: ${sig.tip}`, FONT_SANS, 9.8, w - 20), sx + 10, sy + 52, 9.8, FONT_SANS, pal.emerald);
  }

  _drawAutocompletePopup(lay, pal) {
    if (!lay.showEditor || !this.acOpen) return;
    const comp = this.snapshot?.completion;
    if (!comp || !comp.items || comp.items.length === 0) return;
    const gl = this.gl;
    const pos = this._caretScreenPos(lay);
    const visN = Math.min(7, comp.items.length);
    const rowH = 26;
    const listW = Math.min(256, Math.max(180, lay.W - 24));
    const showDoc = lay.W >= 620;
    const docW = showDoc ? 268 : 0;
    const totalW = showDoc ? listW + docW + 4 : listW;
    const popH = Math.max(118, visN * rowH + 26);

    const px = Math.max(10, Math.min(lay.W - totalW - 10, pos.x));
    const py =
      pos.y + this.lineH + popH < lay.H - lay.statusH - 8
        ? pos.y + this.lineH + 4
        : Math.max(lay.topH + 8, pos.y - popH - 6);

    // Backdrop blocks clicks from falling through to editor
    this.registerHit({ label: 'ac_backdrop', x: px, y: py, w: totalW, h: popH, cursor: 'default', onClick: () => {} });

    gl.pushBox(px, py, listW, popH, pal.bg, { radius: 6, borderW: 1.2, border: pal.cyan, glow: 14 });
    gl.pushText('INTELLISENSE · TAB ACCEPT · ESC CLOSE', px + 10, py + 15, 8.8, FONT_MONO_BOLD, pal.dim);

    const selIdx = Math.max(0, Math.min(comp.items.length - 1, this.acSelected));
    this.acSelected = selIdx;
    const winStart = selIdx >= visN ? selIdx + 1 - visN : 0;

    for (let vi = 0; vi < visN; vi++) {
      const absIdx = winStart + vi;
      const item = comp.items[absIdx];
      if (!item) break;
      const ry = py + 22 + vi * rowH;
      const isSel = absIdx === selIdx;
      if (isSel) {
        gl.pushBox(px + 4, ry, listW - 8, rowH - 2, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.22], { radius: 4, borderW: 1, border: pal.cyan });
      }
      const badgeCol = item.kind === 'KW' ? pal.amber : item.kind === '3D' ? pal.emerald : pal.cyan;
      gl.pushBox(px + 8, ry + 4, 24, 16, [badgeCol[0], badgeCol[1], badgeCol[2], 0.20], { radius: 3 });
      gl.pushText(String(item.kind || 'UI').slice(0, 2), px + 12, ry + 15.5, 8.6, FONT_MONO_BOLD, badgeCol);
      gl.pushText(this._clipText(item.label, FONT_MONO_BOLD, 11, listW - 44), px + 38, ry + 16.5, 11, isSel ? FONT_MONO_BOLD : FONT_MONO, pal.ink);

      this.registerHit({
        id: HIT_AC_ITEM_BASE + absIdx,
        label: `ac_${item.label}`,
        x: px + 4, y: ry, w: listW - 8, h: rowH - 2, cursor: 'pointer',
        onClick: () => this.acceptCompletion(absIdx),
      });
    }

    if (showDoc && comp.items[selIdx]) {
      const sel = comp.items[selIdx];
      const dx = px + listW + 4;
      gl.pushBox(dx, py, docW, popH, pal.bg, { radius: 6, borderW: 1, border: pal.hairBright, glow: 10 });
      gl.pushText(this._clipText(sel.label, FONT_MONO_BOLD, 12, docW - 20), dx + 10, py + 20, 12, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(this._clipText(sel.detail || '', FONT_MONO, 9.6, docW - 20), dx + 10, py + 36, 9.6, FONT_MONO, pal.amber);
      this._drawWrappedSimple(sel.doc || '', dx + 10, py + 54, docW - 20, 10.6, FONT_SANS, pal.ink, 3);
      if (sel.tip) {
        this._drawWrappedSimple(`TIP: ${sel.tip}`, dx + 10, py + popH - 36, docW - 20, 9.6, FONT_SANS, pal.emerald, 2);
      }
    }
  }

  _drawHoverCard(lay, pal) {
    if (this.acOpen || (!this.hoverDiag && !this.hoverDoc)) return;
    const gl = this.gl;
    const w = Math.min(380, lay.W - 24);
    const h = this.hoverDiag ? 78 : 74;
    const hx = Math.max(10, Math.min(lay.W - w - 10, this.hoverPos.x + 8));
    const hy = Math.max(lay.topH + 8, this.hoverPos.y - h - 10);

    if (this.hoverDiag) {
      const d = this.hoverDiag;
      const col = d.severity === 'error' ? pal.rose : pal.amber;
      gl.pushBox(hx, hy, w, h, pal.bg, { radius: 6, borderW: 1.2, border: col, glow: 12 });
      gl.pushText(this._clipText(`[${d.code}] ${d.message}`, FONT_MONO_BOLD, 10.2, w - 20), hx + 10, hy + 18, 10.2, FONT_MONO_BOLD, col);
      gl.pushText(this._clipText(`TIP: ${d.tip}`, FONT_SANS, 10.2, w - 20), hx + 10, hy + 38, 10.2, FONT_SANS, pal.ink);
      if (d.fix_title) {
        gl.pushText(`QuickFix: ${d.fix_title} (Ctrl+.)`, hx + 10, hy + 60, 9.8, FONT_MONO_BOLD, pal.emerald);
      }
    } else if (this.hoverDoc) {
      const hd = this.hoverDoc;
      gl.pushBox(hx, hy, w, h, pal.bg, { radius: 6, borderW: 1.2, border: pal.hairBright, glow: 12 });
      gl.pushText(this._clipText(hd.title || '', FONT_MONO_BOLD, 11, w - 20), hx + 10, hy + 18, 11, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(this._clipText(hd.detail || '', FONT_MONO, 9.6, w - 20), hx + 10, hy + 34, 9.6, FONT_MONO, pal.amber);
      this._drawWrappedSimple(hd.doc || '', hx + 10, hy + 50, w - 20, 10.2, FONT_SANS, pal.ink, 2);
    }
  }

  _drawContextMenu(lay, pal) {
    const cm = this.snapshot?.context_menu;
    if (!cm || !cm.open || !cm.items || cm.items.length === 0) return;
    const gl = this.gl;
    const count = Math.min(8, cm.items.length);
    const mw = Math.min(276, lay.W - 24);
    const rowH = 28;
    const mh = count * rowH + 28;
    const mx = Math.max(10, Math.min(lay.W - mw - 10, cm.x || lay.W * 0.6));
    const my = Math.max(lay.topH + 8, Math.min(lay.H - mh - 10, cm.y || lay.H * 0.4));

    this.registerHit({ label: 'ctx_backdrop', x: mx, y: my, w: mw, h: mh, cursor: 'default', onClick: () => {} });
    gl.pushBox(mx, my, mw, mh, pal.bg, { radius: 6, borderW: 1.2, border: pal.cyan, glow: 16 });
    gl.pushText(`5-TIER SCOPED CONTEXT MENU ${cm.target ? `(${cm.target})` : ''}`, mx + 10, my + 16, 8.8, FONT_MONO_BOLD, pal.dim);

    for (let i = 0; i < count; i++) {
      const it = cm.items[i];
      const ry = my + 24 + i * rowH;
      const tierCol = it.tier === 'EL' ? pal.emerald : it.tier === 'VP' ? pal.cyan : pal.amber;
      gl.pushBox(mx + 4, ry, mw - 8, rowH - 3, pal.bgElev, { radius: 4 });
      gl.pushBox(mx + 8, ry + 5, 24, 16, [tierCol[0], tierCol[1], tierCol[2], 0.20], { radius: 3 });
      gl.pushText(String(it.tier || 'VP').slice(0, 2), mx + 12, ry + 16.5, 8.5, FONT_MONO_BOLD, tierCol);
      gl.pushText(this._clipText(it.label, FONT_SANS_BOLD, 10.8, mw - 78), mx + 38, ry + 17, 10.8, FONT_SANS_BOLD, pal.ink);
      if (it.shortcut) {
        const sw = this.fontBank.measureWidth(it.shortcut, FONT_MONO, 9.2);
        gl.pushText(it.shortcut, mx + mw - sw - 10, ry + 17, 9.2, FONT_MONO, pal.muted);
      }
      this.registerHit({
        id: HIT_CTX_ITEM_BASE + i,
        label: `ctx_${it.idx !== undefined ? it.idx : i}`,
        x: mx + 4, y: ry, w: mw - 8, h: rowH - 3, cursor: 'pointer',
        onClick: () => {
          this.execWasmAction(ACT_CTX_ITEM, it.idx !== undefined ? it.idx : i);
          this.showToast(`Action: ${it.label}`);
        },
      });
    }
  }

  _drawPresetGalleryPopover(lay, pal) {
    if (!this.presetGalleryOpen) return;
    const gl = this.gl;
    const presets = this.snapshot?.presets || DEFAULT_PRESETS;
    const cols = lay.W < 620 ? 1 : 2;
    const cardW = lay.W < 620 ? Math.min(340, lay.W - 36) : 258;
    const cardH = 66;
    const gap = 10;
    const rows = Math.ceil(presets.length / cols);
    const mw = cols * cardW + (cols + 1) * gap;
    const mh = rows * (cardH + gap) + 46;
    const mx = Math.max(10, Math.min(lay.W - mw - 10, lay.mobile ? (lay.W - mw) * 0.5 : 140));
    const my = lay.topH + 6;

    this.registerHit({ label: 'preset_gallery_backdrop', x: mx, y: my, w: mw, h: mh, cursor: 'default', onClick: () => {} });
    gl.pushBox(mx, my, mw, mh, pal.bg, { radius: 8, borderW: 1.2, border: pal.cyan, glow: 16 });
    gl.pushText('CURATED VECTORUX DSL SHOWCASE PRESETS (6 DOMAINS)', mx + 12, my + 22, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.5 });

    for (let i = 0; i < presets.length; i++) {
      const p = presets[i];
      const c = i % cols;
      const r = Math.floor(i / cols);
      const cx = mx + gap + c * (cardW + gap);
      const cy = my + 34 + r * (cardH + gap);
      const act = i === this.presetIndex;
      gl.pushBox(cx, cy, cardW, cardH, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16] : pal.bgElev, {
        radius: 6, borderW: 1.2, border: act ? pal.cyan : pal.hairline,
      });
      const bdg = p.badge || 'DSL';
      gl.pushBox(cx + 10, cy + 10, 34, 18, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.18], { radius: 4 });
      gl.pushText(bdg, cx + 15, cy + 22.5, 9.2, FONT_MONO_BOLD, pal.emerald);
      gl.pushText(this._clipText(p.name, FONT_SANS_BOLD, 12, cardW - 58), cx + 52, cy + 23, 12, FONT_SANS_BOLD, pal.ink);
      const desc = DEFAULT_PRESETS[i]?.desc || 'Pure-vector live interactive DSL showcase';
      this._drawWrappedSimple(desc, cx + 10, cy + 40, cardW - 20, 9.8, FONT_SANS, pal.muted, 2);

      this.registerHit({
        id: HIT_PRESET_BASE + i,
        label: `preset_${i}`,
        x: cx, y: cy, w: cardW, h: cardH, cursor: 'pointer',
        onClick: () => this.loadPreset(i),
      });
    }
  }

  _drawViewportMenuPopover(lay, pal) {
    if (!this.viewportMenuOpen) return;
    const gl = this.gl;
    const mw = 216;
    const rowH = 30;
    const mh = VIEWPORT_MODES.length * rowH + 30;
    const mx = Math.max(10, Math.min(lay.W - mw - 14, lay.W - 440));
    const my = lay.topH + 6;
    this.registerHit({ label: 'vp_menu_backdrop', x: mx, y: my, w: mw, h: mh, cursor: 'default', onClick: () => {} });
    gl.pushBox(mx, my, mw, mh, pal.bg, { radius: 6, borderW: 1.2, border: pal.emerald, glow: 14 });
    gl.pushText('MULTI-HARDWARE TARGET', mx + 10, my + 18, 9.2, FONT_MONO_BOLD, pal.emerald);
    VIEWPORT_MODES.forEach((m, i) => {
      const ry = my + 26 + i * rowH;
      const act = m.id === this.viewportMode;
      gl.pushBox(mx + 6, ry, mw - 12, rowH - 3, act ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.18] : pal.bgElev, {
        radius: 4, borderW: act ? 1 : 0, border: pal.emerald,
      });
      gl.pushText(m.label, mx + 14, ry + 18, 10.2, FONT_MONO_BOLD, act ? pal.emerald : pal.ink);
      const sw = this.fontBank.measureWidth(m.short, FONT_MONO, 9.4);
      gl.pushText(m.short, mx + mw - sw - 14, ry + 18, 9.4, FONT_MONO, pal.muted);
      this.registerHit({
        label: `vp_mode_${m.id}`, x: mx + 6, y: ry, w: mw - 12, h: rowH - 3, cursor: 'pointer',
        onClick: () => { this.viewportMode = m.id; this.viewportMenuOpen = false; this.showToast(`Viewport: ${m.label} (${m.short})`); },
      });
    });
  }

  _drawShareMenuPopover(lay, pal) {
    if (!this.shareMenuOpen) return;
    const gl = this.gl;
    const actions = [
      ['share_copy_url', 'Copy Permalink (#src=...)', () => this.copyShareUrl()],
      ['share_copy_src', 'Copy .vuxdsl Source', () => this.copyToClipboard(this.source, 'Copied .vuxdsl source')],
      ['share_download', 'Download .vuxdsl File', () => this.downloadSource()],
      ['share_reset', 'Reset Preview State', () => { this.execWasmAction(ACT_RESET_PREVIEW, 0); this.showToast('Preview state reset'); }],
    ];
    const mw = 228;
    const rowH = 30;
    const mh = actions.length * rowH + 28;
    const mx = Math.max(10, Math.min(lay.W - mw - 14, lay.W - 310));
    const my = lay.topH + 6;
    this.registerHit({ label: 'share_menu_backdrop', x: mx, y: my, w: mw, h: mh, cursor: 'default', onClick: () => {} });
    gl.pushBox(mx, my, mw, mh, pal.bg, { radius: 6, borderW: 1.2, border: pal.cyan, glow: 14 });
    gl.pushText('SHARE & EXPORT .VUXDSL', mx + 10, my + 18, 9.2, FONT_MONO_BOLD, pal.cyan);
    actions.forEach(([slug, lbl, fn], i) => {
      const ry = my + 24 + i * rowH;
      gl.pushBox(mx + 6, ry, mw - 12, rowH - 3, pal.bgElev, { radius: 4 });
      gl.pushText(lbl, mx + 14, ry + 18, 10.5, FONT_SANS_BOLD, pal.ink);
      this.registerHit({
        label: slug, x: mx + 6, y: ry, w: mw - 12, h: rowH - 3, cursor: 'pointer',
        onClick: () => { this.shareMenuOpen = false; fn(); },
      });
    });
  }

  _drawMobileMenuDrawer(lay, pal) {
    const gl = this.gl;
    const W = lay.W;
    const my = lay.topH;
    const mh = Math.min(lay.H - my - 8, 310);
    gl.pushBox(0, my, W, mh, pal.bg, { borderW: 1.2, flags: 1, border: pal.cyan });
    let y = my + 14;
    const pad = 12;
    const bw = (W - pad * 3) * 0.5;
    const btns = [
      ['mob_format', 'FORMAT SOURCE', () => this.formatSource()],
      ['mob_inspect', this.inspectMode ? 'INSPECT: ON' : 'INSPECT: OFF', () => { this.inspectMode = !this.inspectMode; }],
      ['mob_xray', this.xrayOn ? 'VECTORS: ON' : 'VECTORS: OFF', () => this.toggleXray()],
      ['mob_theme', this.theme === 'dark' ? 'THEME: PORCELAIN' : 'THEME: OBSIDIAN', () => this.toggleTheme()],
      ['mob_share', 'COPY SHARE LINK', () => this.copyShareUrl()],
      ['mob_dl', 'DOWNLOAD .VUXDSL', () => this.downloadSource()],
    ];
    for (let i = 0; i < btns.length; i++) {
      const [slug, lbl, fn] = btns[i];
      const col = i % 2;
      const row = Math.floor(i / 2);
      const bx = pad + col * (bw + pad);
      const by = y + row * 44;
      gl.pushBox(bx, by, bw, 36, pal.bgElev, { radius: 5, borderW: 1, border: pal.hairBright });
      gl.pushText(this._clipText(lbl, FONT_MONO_BOLD, 10.2, bw - 14), bx + 10, by + 22, 10.2, FONT_MONO_BOLD, pal.ink);
      this.registerHit({
        label: slug, x: bx, y: by, w: bw, h: 36, cursor: 'pointer',
        onClick: () => { this.mobileMenuOpen = false; fn(); },
      });
    }
    // Viewport pills row
    const vy = y + 142;
    gl.pushText('HARDWARE PROJECTION TARGET:', pad, vy, 9.6, FONT_MONO_BOLD, pal.cyan);
    let vx = pad;
    for (const m of VIEWPORT_MODES.slice(0, 4)) {
      const vw = (W - pad * 2 - 18) / 4;
      const act = this.viewportMode === m.id;
      gl.pushBox(vx, vy + 8, vw, 34, act ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.18] : pal.bgElev, {
        radius: 4, borderW: 1, border: act ? pal.emerald : pal.hairline,
      });
      gl.pushText(this._clipText(m.label, FONT_MONO_BOLD, 9.2, vw - 6), vx + 5, vy + 29, 9.2, FONT_MONO_BOLD, act ? pal.emerald : pal.ink);
      this.registerHit({
        label: `mob_vp_${m.id}`, x: vx, y: vy + 8, w: vw, h: 34, cursor: 'pointer',
        onClick: () => { this.viewportMode = m.id; this.mobileMenuOpen = false; },
      });
      vx += vw + 6;
    }
  }

  _drawXrayCurtain(lay, pal) {
    const gl = this.gl;
    const splitX = (this.revealPct / 100) * lay.W;
    const topY = lay.topH + lay.crumbH;
    const botY = lay.H - lay.statusH;

    gl.pushBox(splitX - 1, topY, 2, botY - topY, pal.amber, { fillB: pal.cyan, gradMode: 2, glow: 12 });
    const hx = Math.max(20, Math.min(lay.W - 20, splitX));
    const hy = topY + (botY - topY) * 0.5;
    gl.pushCircle(hx, hy, 18, [0.03, 0.05, 0.095, 0.94], { borderW: 1.8, border: pal.amber, glow: 12 });
    gl.pushText('◄►', hx - 10, hy + 4.5, 11, FONT_MONO_BOLD, pal.amber);
    this.registerHit({
      label: 'xray_curtain', actionKind: 'curtain',
      x: hx - 20, y: topY, w: 40, h: botY - topY, cursor: 'ew-resize',
    });

    if (splitX > 200) {
      const lbl = `VECTORS + SLUG BEZIER X-RAY (${Math.round(this.revealPct)}%)`;
      const lw = this.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.6) + 16;
      gl.pushBox(14, botY - 32, lw, 24, [0.025, 0.045, 0.09, 0.94], { radius: 4, borderW: 1, border: pal.amber });
      gl.pushText(lbl, 22, botY - 16.5, 9.6, FONT_MONO_BOLD, pal.amber);
    }
  }

  // =========================================================================
  // Text Clipping & Wrapping Helpers
  // =========================================================================
  _clipText(text, fontId, sizePx, maxW) {
    const s = String(text || '');
    if (maxW <= 8 || !s) return '';
    if (this.fontBank.measureWidth(s, fontId, sizePx) <= maxW) return s;
    const ellW = this.fontBank.measureWidth('…', fontId, sizePx);
    let lo = 0, hi = s.length;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.fontBank.measureWidth(s.slice(0, mid), fontId, sizePx) + ellW <= maxW) lo = mid;
      else hi = mid - 1;
    }
    return lo > 0 ? s.slice(0, lo) + '…' : '';
  }

  _drawWrappedSimple(text, x, y, maxW, sizePx, fontId, col, maxLines = 3) {
    const words = String(text || '').split(/\s+/);
    let line = '';
    let row = 0;
    for (const w of words) {
      const cand = line ? `${line} ${w}` : w;
      if (this.fontBank.measureWidth(cand, fontId, sizePx) > maxW && line) {
        this.gl.pushText(line, x, y + row * (sizePx * 1.38), sizePx, fontId, col);
        row++;
        if (row >= maxLines) return;
        line = w;
      } else {
        line = cand;
      }
    }
    if (line && row < maxLines) {
      this.gl.pushText(this._clipText(line, fontId, sizePx, maxW), x, y + row * (sizePx * 1.38), sizePx, fontId, col);
    }
  }

  _closeMenusExcept(keep = '') {
    if (keep !== 'preset') this.presetGalleryOpen = false;
    if (keep !== 'viewport') this.viewportMenuOpen = false;
    if (keep !== 'share') this.shareMenuOpen = false;
    if (keep !== 'mobile') this.mobileMenuOpen = false;
  }

  _findEntityAtCursor() {
    const entities = this.snapshot?.entities || [];
    const curByte = this.utf8Maps.jsToByte(this.cursor);
    let best = null;
    let bestLen = Infinity;
    for (const e of entities) {
      if (!e.span || e.span.length < 2) continue;
      const [s, en] = e.span;
      if (curByte >= s && curByte <= Math.max(s, en)) {
        const spanLen = Math.max(1, en - s);
        if (spanLen <= bestLen) {
          best = e;
          bestLen = spanLen;
        }
      }
    }
    return best;
  }

  _hitTestPreviewEntity(mx, my) {
    const st = this.previewStage;
    const entities = this.snapshot?.entities || [];
    const vx = (mx - st.originX) / st.scale;
    const vy = (my - st.originY) / st.scale;
    // Reverse Z order (topmost wins!)
    const ordered = entities.map((e, idx) => ({ e, idx }));
    ordered.sort((a, b) => (b.e.z || 0) - (a.e.z || 0) || b.idx - a.idx);
    for (const { e } of ordered) {
      if (vx >= e.x && vx <= e.x + e.w && vy >= e.y && vy <= e.y + e.h) {
        return { entity: e, vx, vy };
      }
    }
    return { entity: null, vx, vy };
  }

  _editorPointToOffset(mx, my) {
    const ed = this.layout.editor;
    const codeTop = ed.y + 32;
    const codeX = ed.x + this.layout.gutterW + 10;
    const lineIdx = Math.max(0, Math.min(this.lines.length - 1, Math.floor((my - codeTop + this.scrollY) / this.lineH)));
    const col = Math.max(0, Math.round((mx - codeX + this.scrollX) / this.charW));
    return this.lineColToOffset(lineIdx, col);
  }

  // =========================================================================
  // Pointer, Wheel, Keyboard, Clipboard, Drag-Drop & Context-Loss Events
  // =========================================================================
  _mapPointer(e) {
    const r = this.canvas.getBoundingClientRect();
    const sx = r.width > 0 ? this.gl.cssW / r.width : 1.0;
    const sy = r.height > 0 ? this.gl.cssH / r.height : 1.0;
    return [(e.clientX - r.left) * sx, (e.clientY - r.top) * sy];
  }

  _handlePointerDown(mx, my, isRight, shiftKey = false, altKey = false) {
    this.pointerX = mx;
    this.pointerY = my;
    this.hoverDoc = null;
    this.hoverDiag = null;

    // Reverse scan topmost hit zone
    for (let i = this.hits.length - 1; i >= 0; i--) {
      const h = this.hits[i];
      if (mx >= h.x && mx <= h.x + h.w && my >= h.y && my <= h.y + h.h) {
        if (h.actionKind === 'curtain') {
          this.dragMode = 'curtain';
          this.setXray(true, (mx / Math.max(1, this.gl.cssW)) * 100, true);
          return;
        }
        if (h.actionKind === 'xraySlider') {
          this.dragMode = 'xraySlider';
          const tr = this.topSliderTrack;
          const pct = Math.round(Math.max(0, Math.min(1, (mx - tr.x) / Math.max(1, tr.w))) * 100);
          this.setXray(pct > 0, pct, true);
          return;
        }
        if (h.actionKind === 'splitSash') {
          const now = performance.now();
          if (now - this.lastClickTs < 300) {
            this.splitRatio = 0.52;
          } else {
            this.dragMode = 'split';
          }
          this.lastClickTs = now;
          return;
        }
        if (h.actionKind === 'drawerSash') {
          this.dragMode = 'drawer';
          return;
        }
        if (h.actionKind === 'edVScroll') {
          this.dragMode = 'edVScroll';
          this._applyEditorScrollbarY(my, h);
          return;
        }
        if (h.onClick && !isRight) {
          // Dismiss context menu if clicking outside it
          if (!h.label.startsWith('ctx_')) this.execWasmAction(ACT_CLOSE_CTX, 0);
          h.onClick();
          return;
        }
        if (h.actionKind === 'editor') {
          this._closeMenusExcept('');
          this.acOpen = false;
          this.execWasmAction(ACT_CLOSE_CTX, 0);
          if (isRight) return;
          const off = this._editorPointToOffset(mx, my);
          const now = performance.now();
          const near = Math.hypot(mx - this.lastClickPos.x, my - this.lastClickPos.y) < 8;
          if (now - this.lastClickTs < 380 && near) this.lastClickCount = (this.lastClickCount % 3) + 1;
          else this.lastClickCount = 1;
          this.lastClickTs = now;
          this.lastClickPos = { x: mx, y: my };

          if (this.lastClickCount === 2) {
            const [wa, wb] = this._wordBoundsAt(off);
            this.anchor = wa;
            this.cursor = wb;
          } else if (this.lastClickCount === 3) {
            const lc = this.offsetToLineCol(off);
            const ln = this.lines[lc.line];
            this.anchor = ln.start;
            this.cursor = Math.min(this.source.length, ln.end + 1);
          } else {
            this.cursor = off;
            if (!shiftKey) this.anchor = off;
            this.dragMode = 'select';
          }
          this.goalCol = null;
          this.caretResetTime = this.animTime;
          this._syncToWasm(false, false);
          return;
        }
        if (h.actionKind === 'preview') {
          this._closeMenusExcept('');
          this.acOpen = false;
          if (this.viewportMode === 'orbit3d' && !isRight && !this.inspectMode) {
            this.dragMode = 'orbit';
            this.dragMeta = { mx, my };
            return;
          }
          const hit = this._hitTestPreviewEntity(mx, my);
          if (!isRight && (this.inspectMode || altKey)) {
            if (hit.entity) {
              this.inspectedEntityId = hit.entity.id;
              this.drawerOpen = true;
              this.drawerTab = 2;
              if (hit.entity.span && hit.entity.span.length >= 2) {
                this.jumpToSpan(hit.entity.span[0], hit.entity.span[1], true);
              }
              this.showToast(`Inspecting #${hit.entity.id} (L${hit.entity.span?.[2] || 1})`);
            }
            return;
          }
          if (hit.entity) this.inspectedEntityId = hit.entity.id;
          if (typeof this.ex.wasm_dsl_ide_preview_pointer === 'function') {
            this.ex.wasm_dsl_ide_preview_pointer(hit.vx, hit.vy, mx, my, isRight ? 1 : 0);
            this._readSnapshotFromWasm();
          } else {
            this.ex.wasm_dsl_ide_pointer_down(this.gl.cssW, this.gl.cssH, mx, my, isRight ? 1 : 0);
            this._readLegacyStatusFallback();
          }
          return;
        }
      }
    }
    this._closeMenusExcept('');
    this.acOpen = false;
    this.execWasmAction(ACT_CLOSE_CTX, 0);
  }

  _applyEditorScrollbarY(my, h) {
    const contentH = this.lines.length * this.lineH + 40;
    const codeH = Math.max(40, this.layout.editor.h - 28);
    const maxS = Math.max(0, contentH - codeH);
    const frac = Math.max(0, Math.min(1, (my - h.y) / Math.max(1, h.h)));
    this.scrollYTarget = frac * maxS;
    this.scrollY = this.scrollYTarget;
  }

  _applyNextQuickFix() {
    const diags = this.snapshot?.diagnostics || [];
    const fixable = diags.find((d) => Boolean(d.fix_title));
    const idx = fixable ? (fixable.idx !== undefined ? fixable.idx : diags.indexOf(fixable)) : 0;
    return this.execWasmAction(ACT_APPLY_FIX, idx);
  }

  _handleKeyDown(e) {
    if (this.hoverTimer) { clearTimeout(this.hoverTimer); this.hoverTimer = null; }
    this.hoverDoc = null;
    this.hoverDiag = null;
    // CRITICAL FIX: Windows AltGr sends ctrlKey=true && altKey=true for printable chars like { } [ ] @ # \
    const isAltGr = e.ctrlKey && e.altKey;
    const isCtrl = (e.ctrlKey || e.metaKey) && !e.altKey;

    if (isCtrl && !e.shiftKey) {
      const k = e.key.toLowerCase();
      if (e.code === 'Space') {
        e.preventDefault();
        this.triggerAutocomplete();
        this.drawFrame(0);
        return;
      }
      if (e.key === '.') {
        e.preventDefault();
        this._applyNextQuickFix();
        this.drawFrame(0);
        return;
      }
      if (k === 'z') {
        e.preventDefault();
        this.undo();
        this.drawFrame(0);
        return;
      }
      if (k === 'y') {
        e.preventDefault();
        this.redo();
        this.drawFrame(0);
        return;
      }
      if (k === 'a') {
        e.preventDefault();
        this.anchor = 0;
        this.cursor = this.source.length;
        this.acOpen = false;
        this.drawFrame(0);
        return;
      }
      if (k === 'd') {
        e.preventDefault();
        const [a, b] = this._wordBoundsAt(this.cursor);
        this.anchor = a;
        this.cursor = b;
        this.acOpen = false;
        this.drawFrame(0);
        return;
      }
      if (k === 'c') {
        e.preventDefault();
        const txt = this.getSelectedText() || (this.lines[this.offsetToLineCol(this.cursor).line]?.text + '\n');
        this.copyToClipboard(txt, 'Copied selection');
        return;
      }
      if (k === 'x') {
        e.preventDefault();
        const sel = this.getSelection();
        if (!sel.empty) {
          this.copyToClipboard(this.source.slice(sel.start, sel.end), 'Cut selection');
          this.replaceRange(sel.start, sel.end, '', 'cut');
          this._syncToWasm(false, true);
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          const ln = this.lines[lc.line];
          const endDel = Math.min(this.source.length, ln.end + 1);
          this.copyToClipboard(this.source.slice(ln.start, endDel), 'Cut line');
          this.replaceRange(ln.start, endDel, '', 'cut');
          this._syncToWasm(false, true);
        }
        this.drawFrame(0);
        return;
      }
      if (k === 'v') {
        e.preventDefault();
        this.pasteFromClipboard();
        return;
      }
      if (k === 's') {
        e.preventDefault();
        this.formatSource();
        this.drawFrame(0);
        return;
      }
    }

    if (isCtrl && e.shiftKey && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      this.redo();
      this.drawFrame(0);
      return;
    }

    if (e.altKey && e.shiftKey && !e.ctrlKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      this.formatSource();
      this.drawFrame(0);
      return;
    }

    if (e.altKey && !e.ctrlKey && !e.metaKey) {
      const k = e.key.toLowerCase();
      if (k === 'i') { e.preventDefault(); this.inspectMode = !this.inspectMode; this.drawFrame(0); return; }
      if (k === 'x') { e.preventDefault(); this.toggleXray(); this.drawFrame(0); return; }
      if (k === 't') { e.preventDefault(); this.toggleTheme(); this.drawFrame(0); return; }
    }

    if (e.key === 'F5') {
      e.preventDefault();
      this.execWasmAction(ACT_RUN_VM, 0);
      this.drawerOpen = true;
      this.drawerTab = 1;
      this.drawFrame(0);
      return;
    }

    // Navigation & Editing Keys
    const sh = !!e.shiftKey;
    switch (e.key) {
      case 'Escape':
        e.preventDefault();
        this.acOpen = false;
        this.tabstops = [];
        this._closeMenusExcept('');
        this.execWasmAction(ACT_CLOSE_CTX, 0);
        this.drawFrame(0);
        return;
      case 'Tab': {
        e.preventDefault();
        if (this.acOpen && !sh) {
          this.acceptCompletion();
        } else if (!sh && this.tabstopIdx + 1 < this.tabstops.length) {
          this.tabstopIdx++;
          const [s, en] = this.tabstops[this.tabstopIdx];
          this.anchor = Math.min(s, this.source.length);
          this.cursor = Math.min(en, this.source.length);
        } else if (sh) {
          // Shift+Tab dedent current line
          const lc = this.offsetToLineCol(this.cursor);
          const ln = this.lines[lc.line];
          let rm = 0;
          while (rm < 4 && rm < ln.text.length && ln.text[rm] === ' ') rm++;
          if (rm > 0) {
            this.replaceRange(ln.start, ln.start + rm, '', 'dedent');
            this._syncToWasm(false, true);
          }
        } else {
          this.insertText('    ', 'indent');
        }
        this.drawFrame(0);
        return;
      }
      case 'Enter': {
        e.preventDefault();
        if (this.acOpen) {
          this.acceptCompletion();
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          const curText = this.lines[lc.line].text.slice(0, lc.col);
          const indentMatch = curText.match(/^(\s*)/);
          const baseIndent = indentMatch ? indentMatch[1] : '';
          const extra = curText.trimEnd().endsWith('{') ? '    ' : '';
          this.insertText(`\n${baseIndent}${extra}`, 'newline');
        }
        this.drawFrame(0);
        return;
      }
      case 'Backspace': {
        e.preventDefault();
        const sel = this.getSelection();
        if (!sel.empty) {
          this.replaceRange(sel.start, sel.end, '', 'delete');
        } else if (this.cursor > 0) {
          const delStart = isCtrl ? this._wordBoundsAt(Math.max(0, this.cursor - 1))[0] : this.cursor - 1;
          this.replaceRange(delStart, this.cursor, '', 'delete');
        }
        this._syncToWasm(false, true);
        if (this.acOpen && (!this.snapshot?.completion?.items?.length)) this.acOpen = false;
        this.drawFrame(0);
        return;
      }
      case 'Delete': {
        e.preventDefault();
        const sel = this.getSelection();
        if (!sel.empty) {
          this.replaceRange(sel.start, sel.end, '', 'delete');
        } else if (this.cursor < this.source.length) {
          const delEnd = isCtrl ? this._wordBoundsAt(this.cursor)[1] : this.cursor + 1;
          this.replaceRange(this.cursor, delEnd, '', 'delete');
        }
        this._syncToWasm(false, true);
        this.drawFrame(0);
        return;
      }
      case 'ArrowLeft': {
        e.preventDefault();
        const sel = this.getSelection();
        let next = this.cursor;
        if (!sh && !sel.empty) next = sel.start;
        else if (isCtrl) next = this._wordBoundsAt(Math.max(0, this.cursor - 1))[0];
        else next = Math.max(0, this.cursor - 1);
        this.goalCol = null;
        this.moveCursor(next, sh);
        this.drawFrame(0);
        return;
      }
      case 'ArrowRight': {
        e.preventDefault();
        const sel = this.getSelection();
        let next = this.cursor;
        if (!sh && !sel.empty) next = sel.end;
        else if (isCtrl) next = this._wordBoundsAt(Math.min(this.source.length, this.cursor + 1))[1];
        else next = Math.min(this.source.length, this.cursor + 1);
        this.goalCol = null;
        this.moveCursor(next, sh);
        this.drawFrame(0);
        return;
      }
      case 'ArrowUp': {
        e.preventDefault();
        if (this.acOpen && this.snapshot?.completion?.items?.length) {
          const n = this.snapshot.completion.items.length;
          this.acSelected = (this.acSelected - 1 + n) % n;
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          if (this.goalCol === null) this.goalCol = lc.col;
          const nextOff = lc.line > 0 ? this.lineColToOffset(lc.line - 1, this.goalCol) : 0;
          this.moveCursor(nextOff, sh);
        }
        this.drawFrame(0);
        return;
      }
      case 'ArrowDown': {
        e.preventDefault();
        if (this.acOpen && this.snapshot?.completion?.items?.length) {
          const n = this.snapshot.completion.items.length;
          this.acSelected = (this.acSelected + 1) % n;
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          if (this.goalCol === null) this.goalCol = lc.col;
          const nextOff =
            lc.line + 1 < this.lines.length
              ? this.lineColToOffset(lc.line + 1, this.goalCol)
              : this.source.length;
          this.moveCursor(nextOff, sh);
        }
        this.drawFrame(0);
        return;
      }
      case 'Home': {
        e.preventDefault();
        if (isCtrl) {
          this.moveCursor(0, sh);
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          const ln = this.lines[lc.line];
          const firstNonWs = ln.text.search(/\S/);
          const targetCol = firstNonWs >= 0 && lc.col !== firstNonWs ? firstNonWs : 0;
          this.moveCursor(ln.start + targetCol, sh);
        }
        this.goalCol = null;
        this.drawFrame(0);
        return;
      }
      case 'End': {
        e.preventDefault();
        if (isCtrl) {
          this.moveCursor(this.source.length, sh);
        } else {
          const lc = this.offsetToLineCol(this.cursor);
          this.moveCursor(this.lines[lc.line].end, sh);
        }
        this.goalCol = null;
        this.drawFrame(0);
        return;
      }
      case 'PageUp':
      case 'PageDown': {
        e.preventDefault();
        const viewRows = this.layout ? Math.max(4, Math.floor((this.layout.editor.h - 34) / this.lineH) - 2) : 16;
        const delta = e.key === 'PageDown' ? viewRows : -viewRows;
        const lc = this.offsetToLineCol(this.cursor);
        const targetLine = Math.max(0, Math.min(this.lines.length - 1, lc.line + delta));
        this.scrollYTarget += delta * this.lineH;
        this.scrollY = this.scrollYTarget;
        this.moveCursor(this.lineColToOffset(targetLine, lc.col), sh);
        this.drawFrame(0);
        return;
      }
      default: {
        // Printable ASCII & UTF-8 characters (INCLUDING AltGr sequences on Windows!)
        if ((!isCtrl && !e.altKey) || isAltGr) {
          if (e.key.length === 1) {
            e.preventDefault();
            this.insertText(e.key, 'type');
            this.drawFrame(0);
          }
        }
      }
    }
  }

  _sendKeyCode(code) {
    if (code === KEYS.CTRL_SPACE) { this.triggerAutocomplete(); return; }
    if (code === KEYS.CTRL_DOT) { this._applyNextQuickFix(); return; }
    if (code === KEYS.CTRL_Z) { this.undo(); return; }
    if (code === KEYS.CTRL_Y) { this.redo(); return; }
    const keyMap = {
      [KEYS.BACKSPACE]: 'Backspace',
      [KEYS.TAB]: 'Tab',
      [KEYS.ENTER]: 'Enter',
      [KEYS.ESCAPE]: 'Escape',
      [KEYS.LEFT]: 'ArrowLeft',
      [KEYS.RIGHT]: 'ArrowRight',
      [KEYS.UP]: 'ArrowUp',
      [KEYS.DOWN]: 'ArrowDown',
      [KEYS.DELETE]: 'Delete',
      [KEYS.HOME]: 'Home',
      [KEYS.END]: 'End',
      [KEYS.PAGE_UP]: 'PageUp',
      [KEYS.PAGE_DOWN]: 'PageDown',
    };
    const key = keyMap[code] || (code >= 32 && code <= 126 ? String.fromCharCode(code) : null);
    if (!key) return;
    this._handleKeyDown({ key, code: '', ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, preventDefault() {} });
  }

  _bindEvents() {
    const c = this.canvas;

    c.addEventListener('webglcontextlost', (e) => {
      e.preventDefault();
      this.glContextLost = true;
    });

    c.addEventListener('webglcontextrestored', () => {
      this.glContextLost = false;
      this.contextRestoreCount++;
      this.gl = new VuxWebGlEngine(this.canvas, this.fontBank);
      this.gl.lightMix = this.lightMix;
      this.gl.revealRatio = this.revealPct / 100.0;
      this.drawFrame(0);
    });

    window.addEventListener('resize', () => {
      if (this.gl) this.gl.resize();
      this.drawFrame(0);
    });

    c.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const [mx, my] = this._mapPointer(e);
      this._handlePointerDown(mx, my, true, e.shiftKey, e.altKey);
      this.drawFrame(0);
    });

    c.addEventListener('pointerdown', (e) => {
      c.focus();
      if (e.button === 2) return;
      const [mx, my] = this._mapPointer(e);
      this._handlePointerDown(mx, my, false, e.shiftKey, e.altKey);
      this.drawFrame(0);
    });

    window.addEventListener('pointermove', (e) => {
      const [mx, my] = this._mapPointer(e);
      this.pointerX = mx;
      this.pointerY = my;

      if (this.dragMode === 'curtain') {
        this.setXray(true, (mx / Math.max(1, this.gl.cssW)) * 100, true);
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'xraySlider') {
        const tr = this.topSliderTrack;
        const pct = Math.round(Math.max(0, Math.min(1, (mx - tr.x) / Math.max(1, tr.w))) * 100);
        this.setXray(pct > 0, pct, true);
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'split') {
        this.splitRatio = Math.max(0.28, Math.min(0.74, mx / Math.max(1, this.gl.cssW)));
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'drawer') {
        const lay = this.layout;
        if (lay) {
          this.drawerOpen = true;
          this.drawerHeight = Math.max(112, Math.min(Math.round(lay.H * 0.45), lay.H - lay.statusH - my));
        }
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'edVScroll') {
        const sb = this.hits.find((h) => h.actionKind === 'edVScroll');
        if (sb) this._applyEditorScrollbarY(my, sb);
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'select' && this.layout?.showEditor) {
        this.cursor = this._editorPointToOffset(mx, my);
        this.ensureCursorVisible();
        this.drawFrame(0);
        return;
      }
      if (this.dragMode === 'orbit' && this.dragMeta) {
        this.orbitYaw += (mx - this.dragMeta.mx) * 0.008;
        this.orbitPitch = Math.max(-1.1, Math.min(1.1, this.orbitPitch + (my - this.dragMeta.my) * 0.008));
        this.dragMeta = { mx, my };
        this.drawFrame(0);
        return;
      }

      // Update cursor style & preview hover entity
      let cur = 'default';
      for (let i = this.hits.length - 1; i >= 0; i--) {
        const h = this.hits[i];
        if (mx >= h.x && mx <= h.x + h.w && my >= h.y && my <= h.y + h.h) {
          cur = h.cursor || 'default';
          break;
        }
      }
      c.style.cursor = cur;

      // Preview entity hover tracking
      const pv = this.layout?.preview;
      if (this.layout?.showPreview && pv && mx >= pv.x && mx <= pv.x + pv.w && my >= pv.y && my <= pv.y + pv.h) {
        const hit = this._hitTestPreviewEntity(mx, my);
        this.hoveredPreviewEntityId = hit.entity ? hit.entity.id : '';
      } else {
        this.hoveredPreviewEntityId = '';
      }

      // Editor hover dwell (280ms -> hover_at + diagnostic tooltip)
      if (this.hoverTimer) { clearTimeout(this.hoverTimer); this.hoverTimer = null; }
      this.hoverDoc = null;
      this.hoverDiag = null;
      const ed = this.layout?.editor;
      if (this.layout?.showEditor && ed && mx >= ed.x + this.layout.gutterW && mx <= ed.x + ed.w - 10 && my >= ed.y + 28 && my <= ed.y + ed.h) {
        this.hoverPos = { x: mx, y: my };
        this.hoverTimer = setTimeout(() => {
          const jsOff = this._editorPointToOffset(mx, my);
          const bOff = this.utf8Maps.jsToByte(jsOff);
          const diags = this.snapshot?.diagnostics || [];
          const dMatch = diags.find((d) => bOff >= (d.start || 0) && bOff <= Math.max((d.start || 0) + 2, d.end || 0));
          if (dMatch) {
            this.hoverDiag = dMatch;
          } else {
            this.hoverEditorByte = bOff;
            this._syncToWasm(false, false);
            this.hoverEditorByte = -1;
            this.hoverDoc = this.snapshot?.hover || null;
          }
          this.drawFrame(0);
        }, 280);
      }
    });

    window.addEventListener('pointerup', () => {
      this.dragMode = null;
      this.dragMeta = null;
    });

    c.addEventListener('wheel', (e) => {
      e.preventDefault();
      const [mx, my] = this._mapPointer(e);
      const lay = this.layout;
      if (!lay) return;
      if (lay.drawer.visible && this.drawerOpen && my >= lay.drawer.y && my <= lay.drawer.y + lay.drawer.h) {
        this.drawerScrollTarget = Math.max(0, this.drawerScrollTarget + e.deltaY * 0.85);
        this.drawerScrollY = this.drawerScrollTarget;
        this.drawFrame(0);
        return;
      }
      if (lay.showEditor && mx >= lay.editor.x && mx <= lay.editor.x + lay.editor.w && my >= lay.editor.y && my <= lay.editor.y + lay.editor.h) {
        if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
          const dx = Math.abs(e.deltaX) > 0 ? e.deltaX : e.deltaY;
          this.scrollXTarget += dx * 0.85;
          this.scrollX = this.scrollXTarget;
        } else {
          this.scrollYTarget += e.deltaY * 0.85;
          this.scrollY = this.scrollYTarget;
        }
        this._clampScroll();
        this.drawFrame(0);
      }
    }, { passive: false });

    window.addEventListener('keydown', (e) => this._handleKeyDown(e));

    window.addEventListener('paste', (e) => {
      if (performance.now() - (this._lastPasteTs || 0) < 120) return;
      const txt = e.clipboardData?.getData('text/plain');
      if (txt) {
        e.preventDefault();
        this.clipboardFallback = txt;
        this.insertText(txt.replace(/\r\n/g, '\n'), 'paste');
        this.drawFrame(0);
      }
    });

    // Zero-DOM drag-and-drop .vuxdsl file loader directly onto canvas!
    c.addEventListener('dragover', (e) => { e.preventDefault(); });
    c.addEventListener('drop', (e) => {
      e.preventDefault();
      const file = e.dataTransfer?.files?.[0];
      if (!file) return;
      file.text().then((txt) => {
        this._setBufferInternal(txt, 0, 0, true, 'drop');
        this._syncToWasm(false, true);
        this.showToast(`Loaded ${file.name}`);
        this.drawFrame(0);
      }).catch(() => {});
    });
  }

  _rafLoop(now) {
    const dt = Math.min(0.05, Math.max(0.0, (now - this.lastTs) / 1000.0));
    this.lastTs = now;
    this.drawFrame(dt);
    requestAnimationFrame((t) => this._rafLoop(t));
  }

  // =========================================================================
  // Unified Status & window.__VUX_DSL_IDE__ E2E Verification Contract
  // =========================================================================
  getStatus() {
    const snap = this.snapshot || {};
    const tel = snap.telemetry || {};
    const lc = this.offsetToLineCol(this.cursor);
    const comp = snap.completion || { items: [] };
    const topItem = comp.items?.[this.acSelected] || comp.items?.[0];
    const cm = snap.context_menu || { open: false, items: [] };
    const glErr = this.glContextLost || !this.gl || this.gl.gl.isContextLost() ? 0 : this.gl.gl.getError();

    const sel = this.getSelection();
    const selStartByte = this.utf8Maps.jsToByte(sel.start);
    const selEndByte = this.utf8Maps.jsToByte(sel.end);
    const scrollLine = Math.floor(this.scrollY / Math.max(1, this.lineH));

    return {
      // Legacy + new contract fields (both snake_case & camelCase aliases)
      preset: this.presetIndex,
      preset_index: this.presetIndex,
      preset_name: snap.presets?.[this.presetIndex]?.name || DEFAULT_PRESETS[this.presetIndex]?.name || 'Mission Control',
      preset_count: snap.preset_count || DEFAULT_PRESETS.length,
      revision: this.revision,
      using_last_good: Boolean(snap.using_last_good),
      cursor: this.utf8Maps.jsToByte(this.cursor),
      anchor: this.utf8Maps.jsToByte(this.anchor),
      selectionStart: selStartByte,
      selectionEnd: selEndByte,
      selection_len: Math.abs(this.cursor - this.anchor),
      line: lc.line + 1,
      col: lc.col + 1,
      cursorLine: lc.line + 1,
      cursorCol: lc.col + 1,
      scroll_line: scrollLine,
      scrollLine,
      scroll_y: Math.round(this.scrollY),
      scroll_x: Math.round(this.scrollX),
      line_count: this.lines.length,
      undo_depth: this.undoStack.length,
      redo_depth: this.redoStack.length,
      render_mode: this.renderMode,
      mobile_pane: this.mobilePane,
      theme: this.theme,
      themeName: this.theme === 'dark' ? 'obsidian' : 'porcelain',
      xray_on: this.xrayOn,
      xrayOn: this.xrayOn,
      reveal_pct: Math.round(this.revealPct),
      revealPct: Math.round(this.revealPct),
      split_ratio: Number(this.splitRatio.toFixed(3)),
      drawer_open: this.drawerOpen,
      drawer_tab: this.drawerTab,
      viewport_mode: this.viewportMode,
      inspect_mode: this.inspectMode,
      inspected_entity: this.inspectedEntityId,
      viewport_id: snap.viewport_id || 'dashboard',
      active_route: snap.active_route || '/dashboard',
      breadcrumbs: (snap.breadcrumbs || []).map((b) => b.label),
      entity_count: tel.entity_count ?? (snap.entities || []).length,
      error_count: tel.error_count ?? 0,
      warning_count: tel.warning_count ?? 0,
      total_diagnostics: (snap.diagnostics || []).length,
      completion_open: this.acOpen,
      completion_count: (comp.items || []).length,
      completion_selected: this.acSelected,
      top_completion: topItem ? topItem.label : '',
      signature_active: Boolean(snap.signature && snap.signature.label),
      signature_label: snap.signature?.label || '',
      context_menu_open: Boolean(cm.open),
      context_menu_items: (cm.items || []).map((it) => it.label),
      ui_tris: this.lastUiTris,
      written_ui_tris: this.lastUiTris,
      glyph_count: this.gl?.stats?.glyphCount || 0,
      splat_count: this.gl?.stats?.splatCount || 0,
      draw_calls: this.gl?.stats?.drawCalls || 0,
      hit_zone_count: this.hits.length,
      frame_count: this.frameCount,
      depth_bits: this.gl?.depthBits ?? 0,
      wasm_imports: this.wasmImportsCount,
      arena_bytes: tel.arena_bytes ?? 0,
      frame_sha256: snap.bundle_sha256 || '',
      bundle_sha256: snap.bundle_sha256 || '',
      state_sha256: snap.state_sha256 || '',
      status_banner: this.legacyStatus?.status_banner || '',
      diagnostics: snap.diagnostics || [],
      domUiElementCount: document.querySelectorAll(DOM_UI_SELECTOR).length,
      domInnerTextLen: (document.body.innerText || '').trim().length,
      renderedDomUiPixels: computeRenderedDomUiPixels(),
      conformanceTier: this.a11yBridge ? 'compat' : 'certified',
      certCode: this.a11yBridge ? this.a11yBridge.certCode : null,
      a11yNodeCount: this.a11yBridge ? this.a11yBridge.projectedCount : 0,
      a11yLiveText: this.a11yBridge ? this.a11yBridge.lastAnnouncement : '',
      bodyChildTags: Array.from(document.body.children).map((el) => el.tagName),
      glError: glErr,
      glContextLost: this.glContextLost,
      contextRestoreCount: this.contextRestoreCount,
      logicalWidth: this.gl?.cssW || 1280,
      logicalHeight: this.gl?.cssH || 800,
      depthBits: this.gl?.depthBits ?? 0,
      stencilBits: this.gl?.stencilBits ?? 0,
      wasmImports: this.wasmImportsCount,
      wasmUrl: this.wasmUrl,
      lastRenderMs: Number(this.lastRenderMs.toFixed(3)),
      hasSnapshotAbi: this.hasSnapshotAbi,
    };
  }

  _exposeE2EApi() {
    window.__VUX_DSL_IDE__ = {
      ready: true,
      getStatus: () => this.getStatus(),
      getA11yStatus: () => (this.a11yBridge ? this.a11yBridge.getStatus() : {
        conformanceTier: 'certified',
        certCode: null,
        activationReason: null,
        spatialBoundsEnabled: false,
        projectedNodeCount: 0,
        maxNodes: 256,
        deltaAppliedCount: 0,
        lastDeltaRevision: 0,
        liveText: '',
        imeMounted: false,
        imeComposing: false,
        imeCommitCount: 0,
        actionCount: 0,
        renderedDomUiPixels: computeRenderedDomUiPixels(),
        paintedDomUiPixels: computePaintedDomUiPixels(),
      }),
      enableCompatA11y: (opts = {}) => this.enableCompatA11y(opts),
      setA11ySpatialBounds: (enabled) => {
        if (!this.a11yBridge) this.enableCompatA11y({ reason: 'api_spatial_bounds', spatialBounds: Boolean(enabled) });
        else this.a11yBridge.setSpatialBoundsEnabled(Boolean(enabled));
        return this.a11yBridge.getStatus();
      },
      applyA11yDelta: (delta) => {
        if (!this.a11yBridge) this.enableCompatA11y({ reason: 'api_delta' });
        return this.a11yBridge.applyDelta(delta);
      },
      getSnapshot: () => this.snapshot,
      getVmReport: () => this.snapshot?.vm || null,
      getLayout: () => ({
        ...(this.layout || {}),
        previewStage: this.previewStage,
        charW: this.charW,
        lineH: this.lineH,
        codeFontPx: this.codeFontPx,
      }),
      getEntityRect: (id) => {
        const clean = String(id || '').replace(/^#/, '');
        const ent = (this.snapshot?.entities || []).find((e) => e.id === clean);
        if (!ent) return null;
        const st = this.previewStage;
        const x = st.originX + ent.x * st.scale;
        const y = st.originY + ent.y * st.scale;
        const w = Math.max(4, ent.w * st.scale);
        const h = Math.max(4, ent.h * st.scale);
        return {
          id: ent.id,
          kind: ent.kind,
          x,
          y,
          w,
          h,
          cx: x + w * 0.5,
          cy: y + h * 0.5,
          checked: Boolean(ent.checked),
          value: ent.value,
          span: ent.span || null,
        };
      },
      getEditorPoint: (line1Based, col1Based = 1) => {
        const ed = this.layout?.editor;
        if (!ed) return null;
        const codeTop = ed.y + 32;
        const codeX = ed.x + (this.layout?.gutterW || 48) + 10;
        return {
          x: codeX - this.scrollX + Math.max(0, (col1Based | 0) - 1) * this.charW,
          y: codeTop + Math.max(0, (line1Based | 0) - 1) * this.lineH - this.scrollY + this.lineH * 0.5,
        };
      },
      getMetrics: () => ({
        layout: this.layout,
        previewStage: this.previewStage,
        charW: this.charW,
        lineH: this.lineH,
        codeFontPx: this.codeFontPx,
        stats: this.gl?.stats || {},
        undoDepth: this.undoStack.length,
        redoDepth: this.redoStack.length,
      }),
      getSource: () => this.source,
      setSource: (text, cursorByte = -1) => {
        const cap = this.ex.wasm_dsl_ide_src_cap();
        const truncated = truncateUtf8ToCap(String(text), cap);
        const cleanText = decoder.decode(truncated);
        const maps = buildUtf8Maps(cleanText);
        const curJs = cursorByte < 0 ? cleanText.length : maps.byteToJs(Math.min(cursorByte, truncated.length));
        this.acOpen = false;
        this._setBufferInternal(cleanText, curJs, curJs, true, 'setSource');
        this._syncToWasm(false, true);
        this.drawFrame(0);
        return this.getStatus();
      },
      loadPreset: (idx) => {
        this.loadPreset(idx >>> 0);
        return this.getStatus();
      },
      sendKey: (code) => {
        this._sendKeyCode(code >>> 0);
        this.drawFrame(0);
        return this.getStatus();
      },
      typeText: (str) => {
        for (const ch of String(str)) {
          if (ch === '\n') this._sendKeyCode(KEYS.ENTER);
          else if (ch === '\t') this._sendKeyCode(KEYS.TAB);
          else this.insertText(ch, 'type');
        }
        this.drawFrame(0);
        return this.getStatus();
      },
      clickAt: (x, y, isRight = false) => {
        this._handlePointerDown(Number(x), Number(y), Boolean(isRight), false, false);
        this.drawFrame(0);
        return this.getStatus();
      },
      clickWidget: (labelOrPrefix, isRight = false) => {
        const z = this.hits.find((it) => it.label === labelOrPrefix || it.label.startsWith(labelOrPrefix));
        if (!z) {
          throw new Error(`Hit zone '${labelOrPrefix}' not found. Available: ${this.hits.map((a) => a.label).join(', ')}`);
        }
        this._handlePointerDown(z.x + z.w * 0.5, z.y + z.h * 0.5, Boolean(isRight), false, false);
        this.drawFrame(0);
        return this.getStatus();
      },
      getHitZones: () =>
        this.hits.map((z) => ({
          id: z.id,
          kind: z.kind,
          x: z.x,
          y: z.y,
          w: z.w,
          h: z.h,
          label: z.label,
        })),
      renderStep: (dtSec = 0.016) => {
        this.drawFrame(Number(dtSec) || 0.016);
        return this.getStatus();
      },
      setTheme: (mode) => {
        this.setTheme(mode);
        this.drawFrame(0);
        return this.getStatus();
      },
      setXray: (on, pct = null) => {
        this.setXray(Boolean(on), pct, true);
        this.drawFrame(0);
        return this.getStatus();
      },
      setSplitRatio: (ratio) => {
        this.splitRatio = Math.max(0.28, Math.min(0.74, Number(ratio) || 0.52));
        this.drawFrame(0);
        return this.getStatus();
      },
      selectDrawerTab: (tab) => {
        this.drawerOpen = true;
        let idx = typeof tab === 'number' ? tab | 0 : DRAWER_TABS.findIndex((t) => t.id === String(tab).toLowerCase());
        if (idx < 0) idx = 0;
        this.drawerTab = Math.max(0, Math.min(DRAWER_TABS.length - 1, idx));
        this.drawerScrollY = 0;
        this.drawerScrollTarget = 0;
        this.drawFrame(0);
        return this.getStatus();
      },
      setViewportMode: (modeId) => {
        if (VIEWPORT_MODES.some((m) => m.id === modeId)) this.viewportMode = modeId;
        this.drawFrame(0);
        return this.getStatus();
      },
      formatSource: () => {
        this.formatSource();
        this.drawFrame(0);
        return this.getStatus();
      },
      inspectEntity: (idOrIdx) => {
        const entities = this.snapshot?.entities || [];
        const ent =
          typeof idOrIdx === 'number'
            ? entities[idOrIdx]
            : entities.find((e) => e.id === String(idOrIdx).replace(/^#/, ''));
        if (ent) {
          this.inspectedEntityId = ent.id;
          this.drawerOpen = true;
          this.drawerTab = 2;
          if (ent.span && ent.span.length >= 2) this.jumpToSpan(ent.span[0], ent.span[1], true);
        }
        this.drawFrame(0);
        return this.getStatus();
      },
      scrollEditor: (deltaLines) => {
        this.scrollYTarget += Number(deltaLines || 0) * this.lineH;
        this.scrollY = this.scrollYTarget;
        this._clampScroll();
        this.drawFrame(0);
        return this.getStatus();
      },
      KEYS,
    };
  }
}

export async function bootVectorUxIde(opts) {
  const app = new VectorUxDslIdeApp(opts);
  await app.init();
  return app;
}
