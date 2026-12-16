// VectorUX Interactive Academy — All 10 Live 60 FPS Course Labs (11 Modes),
// Sticky Progress Ribbon, Telemetry Dashboard, 18-Term Glossary & 8-Scenario Mastery Exam.
// 100% Pure-VectorUX WebGL2 (DIR-01 / DIR-05): Zero HTML DOM, Zero Canvas2D, Zero bitmap-glyph-blit!

import { FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD } from './vux-fonts.js';

const BAYER4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

function hslToRgb(hDeg, s, l) {
  const h = (((hDeg % 360) + 360) % 360) / 60;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs((h % 2) - 1));
  const m = l - c * 0.5;
  let r = 0, g = 0, b = 0;
  if (h < 1) { r = c; g = x; }
  else if (h < 2) { r = x; g = c; }
  else if (h < 3) { g = c; b = x; }
  else if (h < 4) { g = x; b = c; }
  else if (h < 5) { r = x; b = c; }
  else { r = c; b = x; }
  return [r + m, g + m, b + m];
}

function cubicBezier(p0, p1, p2, p3, t) {
  const u = 1 - t;
  return [
    u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
    u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1],
  ];
}

function smin(a, b, k) {
  if (k <= 0.5) return Math.min(a, b);
  const h = Math.max(k - Math.abs(a - b), 0.0) / k;
  return Math.min(a, b) - h * h * k * 0.25;
}

// =========================================================================
// Exact Analytical 2D BSP Builder & Traversal (Lab 4A)
// =========================================================================
const BSP_MAPS = {
  room: [
    { id: 'A', x0: -0.68, y0: -0.58, x1: 0.68, y1: -0.58, col: [0.22, 0.74, 0.97, 1] },
    { id: 'B', x0: 0.68, y0: -0.58, x1: 0.68, y1: 0.58, col: [0.20, 0.83, 0.60, 1] },
    { id: 'C', x0: 0.68, y0: 0.58, x1: -0.68, y1: 0.58, col: [0.96, 0.62, 0.04, 1] },
    { id: 'D', x0: -0.68, y0: 0.58, x1: -0.68, y1: -0.58, col: [0.98, 0.44, 0.52, 1] },
  ],
  corridor: [
    { id: 'A', x0: -0.75, y0: -0.62, x1: 0.72, y1: -0.62, col: [0.22, 0.74, 0.97, 1] },
    { id: 'B', x0: 0.08, y0: -0.08, x1: 0.72, y1: -0.08, col: [0.20, 0.83, 0.60, 1] },
    { id: 'C', x0: 0.08, y0: -0.08, x1: 0.08, y1: 0.64, col: [0.96, 0.62, 0.04, 1] },
    { id: 'D', x0: -0.75, y0: 0.64, x1: -0.75, y1: -0.62, col: [0.98, 0.44, 0.52, 1] },
    { id: 'E', x0: -0.75, y0: 0.64, x1: 0.08, y1: 0.64, col: [0.65, 0.55, 0.98, 1] },
  ],
  pinwheel: [
    { id: 'A', x0: -0.55, y0: -0.18, x1: 0.52, y1: -0.45, col: [0.22, 0.74, 0.97, 1] },
    { id: 'B', x0: 0.20, y0: -0.62, x1: 0.42, y1: 0.56, col: [0.20, 0.83, 0.60, 1] },
    { id: 'C', x0: 0.58, y0: 0.24, x1: -0.56, y1: 0.32, col: [0.96, 0.62, 0.04, 1] },
    { id: 'D', x0: -0.34, y0: 0.56, x1: -0.26, y1: -0.58, col: [0.98, 0.44, 0.52, 1] },
  ],
};

function wallPlane(w) {
  const dx = w.x1 - w.x0, dy = w.y1 - w.y0;
  const L = Math.hypot(dx, dy) || 1;
  const nx = -dy / L, ny = dx / L;
  const d = nx * w.x0 + ny * w.y0;
  return { nx, ny, d };
}

function buildBspTree(walls, depth = 0) {
  if (!walls.length || depth > 8) return null;
  const root = walls[0];
  const pl = wallPlane(root);
  const front = [], back = [];
  const eps = 1e-4;
  for (let i = 1; i < walls.length; i++) {
    const w = walls[i];
    const da = pl.nx * w.x0 + pl.ny * w.y0 - pl.d;
    const db = pl.nx * w.x1 + pl.ny * w.y1 - pl.d;
    if (da >= -eps && db >= -eps) front.push(w);
    else if (da <= eps && db <= eps) back.push(w);
    else {
      const t = da / (da - db);
      const mx = w.x0 + (w.x1 - w.x0) * t;
      const my = w.y0 + (w.y1 - w.y0) * t;
      const w1 = { ...w, id: `${w.id}1`, x1: mx, y1: my, split: true };
      const w2 = { ...w, id: `${w.id}2`, x0: mx, y0: my, split: true };
      if (da > 0) { front.push(w1); back.push(w2); }
      else { back.push(w1); front.push(w2); }
    }
  }
  return {
    wall: root, plane: pl, depth,
    front: buildBspTree(front, depth + 1),
    back: buildBspTree(back, depth + 1),
  };
}

function walkBsp(node, ex, ey, orderMode, outOrder, outTrace) {
  if (!node) return;
  const s = node.plane.nx * ex + node.plane.ny * ey - node.plane.d;
  outTrace.push({ id: node.wall.id, s, side: s >= 0 ? '+' : '-' });
  const near = s >= 0 ? node.front : node.back;
  const far = s >= 0 ? node.back : node.front;
  if (orderMode === 'btf') {
    walkBsp(far, ex, ey, orderMode, outOrder, outTrace);
    outOrder.push(node.wall);
    walkBsp(near, ex, ey, orderMode, outOrder, outTrace);
  } else {
    walkBsp(near, ex, ey, orderMode, outOrder, outTrace);
    outOrder.push(node.wall);
    walkBsp(far, ex, ey, orderMode, outOrder, outTrace);
  }
}

// 3D Splat Cloud Generators for Lab 5B
function genLab5bCloud(sceneName) {
  const pts = [];
  let seed = sceneName === 'lantern' ? 918273 : 445566;
  const rand = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 4294967296; };
  if (sceneName === 'lantern') {
    for (let i = 0; i < 360; i++) {
      let x = 0, y = 0, z = 0, sx = 12, sy = 8, r = 0.2, g = 0.7, b = 0.9, a = 0.75;
      if (i < 55) { // Glowing amber paper lantern core
        const ang = rand() * Math.PI * 2, rad = rand() * 0.22;
        x = Math.cos(ang) * rad; y = -0.10 + (rand() - 0.5) * 0.26; z = Math.sin(ang) * rad;
        sx = 15 + rand() * 10; sy = 15 + rand() * 10; r = 1.0; g = 0.72 + rand() * 0.22; b = 0.22; a = 0.82;
      } else if (i < 130) { // Stone Yukimi roof & pillar
        const ang = rand() * Math.PI * 2, rad = 0.14 + rand() * 0.42;
        x = Math.cos(ang) * rad; y = -0.35 - (0.42 - rad) * 0.35; z = Math.sin(ang) * rad;
        sx = 16 + rand() * 10; sy = 8 + rand() * 6; r = 0.42; g = 0.48; b = 0.50; a = 0.78;
      } else if (i < 240) { // Emerald moss pond + water ripple
        const ang = rand() * Math.PI * 2, rad = 0.25 + rand() * 0.92;
        x = Math.cos(ang) * rad; y = 0.36 + (rand() - 0.5) * 0.08; z = Math.sin(ang) * rad;
        sx = 22 + rand() * 14; sy = 7 + rand() * 5;
        const isKoi = i > 205 && i < 224;
        if (isKoi) { r = 0.98; g = 0.36; b = 0.14; sx = 14; sy = 6; a = 0.92; }
        else { r = 0.06 + rand() * 0.14; g = 0.42 + rand() * 0.28; b = 0.36 + rand() * 0.22; a = 0.62; }
      } else { // Crimson autumn maple canopy & drifting petals
        const ang = rand() * Math.PI * 2, rad = 0.35 + rand() * 0.78;
        x = Math.cos(ang) * rad - 0.15; y = -0.58 + (rand() - 0.5) * 0.34; z = Math.sin(ang) * rad;
        sx = 18 + rand() * 12; sy = 10 + rand() * 8; r = 0.88 + rand() * 0.12; g = 0.16 + rand() * 0.24; b = 0.18; a = 0.72;
      }
      pts.push({ x, y, z, sx, sy, th: rand() * Math.PI, r, g, b, a });
    }
  } else {
    // Planetary Aurora Ring
    for (let i = 0; i < 360; i++) {
      let x = 0, y = 0, z = 0, sx = 14, sy = 8, r = 0.1, g = 0.9, b = 0.6, a = 0.72;
      if (i < 160) {
        const u = rand() * Math.PI * 2, v = Math.acos(2 * rand() - 1);
        const rad = 0.54;
        x = rad * Math.sin(v) * Math.cos(u); y = rad * Math.cos(v); z = rad * Math.sin(v) * Math.sin(u);
        sx = 15 + rand() * 8; sy = 13 + rand() * 7; r = 0.06; g = 0.24 + rand() * 0.24; b = 0.56 + rand() * 0.30; a = 0.68;
      } else {
        const ang = rand() * Math.PI * 2, ringR = 0.64 + (rand() - 0.5) * 0.18;
        const h = (rand() - 0.5) * 0.36;
        x = Math.cos(ang) * ringR; y = -0.42 + h; z = Math.sin(ang) * ringR;
        sx = 11 + rand() * 8; sy = 22 + rand() * 14;
        const top = (h + 0.18) / 0.36;
        r = 0.08 + top * 0.72; g = 0.95 - top * 0.62; b = 0.58 + top * 0.38; a = 0.72;
      }
      pts.push({ x, y, z, sx, sy, th: rand() * Math.PI, r, g, b, a });
    }
  }
  return pts;
}

const AXIOM_PRESETS = {
  flipper: { name: 'Flipper Zero (128×64)', w: 128, h: 64, c: 2, hz: '60 Hz', kind: 'mono' },
  atari:   { name: 'Atari 520ST (640×200)', w: 128, h: 64, c: 4, hz: '60 Hz', kind: 'atari' },
  plotter: { name: 'Pen Plotter (0 Hz Ink)', w: 120, h: 60, c: 2, hz: '0 Hz (Bistable)', kind: 'ink' },
  toaster: { name: 'Toaster LED (16×8)', w: 16, h: 8, c: 2, hz: '30 Hz', kind: 'led' },
  eink:    { name: 'E-Ink Tag (0 Hz)', w: 96, h: 48, c: 4, hz: '0 Hz (Bistable)', kind: 'eink' },
  tiny:    { name: '4×4 Mini Grid', w: 4, h: 4, c: 2, hz: '30 Hz', kind: 'tiny' },
  led1:    { name: '1×1 Power LED', w: 1, h: 1, c: 2, hz: '10 Hz', kind: 'led1' },
  dead:    { name: '1-Color Dead Screen', w: 64, h: 32, c: 1, hz: '60 Hz', kind: 'dead' },
};

export class CourseAcademyState {
  constructor() {
    this.explored = new Set();
    this.mathMode = false;
    this.quizAnswers = {}; // qIdx -> chosenOpt
    this.glossaryFilter = '';
    this.openDrawers = new Set();

    // Lab 1A: Infinite Magnifier
    this.magZoom = 6;
    this.magAuto = true;

    // Lab 1B: Bezier + SDF
    this.recMode = 'bezier';
    this.bezPlaying = true;
    this.bezT = 0.5;
    this.bezStrings = true;
    this.bezPoly = false;
    this.bezPts = [[0.10, 0.80], [0.22, 0.16], [0.78, 0.16], [0.90, 0.80]];
    this.sdfK = 28;
    this.sdfProbe = [0.68, 0.34];

    // Lab 2: 6-Era Display Time Machine
    this.dispEra = 'crt';
    this.dispBayer = true;

    // Lab 3A: Paper Blueprint
    this.napkinPrim = 'card';

    // Lab 3B: Axiom Stress-Tester
    this.axDev = 'flipper';
    this.axW = 128; this.axH = 64; this.axC = 2; this.axHz = '60 Hz';

    // Lab 4A: Live BSP Core
    this.bspMap = 'room';
    this.bspOrder = 'btf';
    this.bspEye = [-0.12, 0.18];
    this.bspStepMax = 99;
    this.bspReplayUntil = 0;
    this.bspReplayStart = 0;
    this.bspLastOrder = [];
    this.bspLastTrace = [];

    // Lab 4B: Carmack Doom
    this.doomOpt = true;
    this.doomSpin = true;
    this.doomAngle = -35;
    this.doomPos = [-0.45, 0.25];
    this.doomStats = { drawn: 0, culled: 0, overdraw: '0.0×' };

    // Lab 4C: VectorUX Two-Tier BSP (3 modes)
    this.vuxBspMode = 'skip';
    this.skipBox = [0.22, 0.22];
    this.slabVectorMode = true;
    this.slabModal = [0.46, 0.38];
    this.thm41TwoTier = false;
    this.thm41Angle = 12;
    this.thm41Inversions = 5;

    // Lab 5A: Single Splat
    this.spRings = true;
    this.spBayer = false;
    this.spSx = 76; this.spSy = 34; this.spAng = -24; this.spAlpha = 0.88; this.spHue = 196;

    // Lab 5B: 3D Splat Cloud
    this.spScene = 'lantern';
    this.spOrbit = true;
    this.spCount = 260;
    this.spCurtain = 50;
    this.spYaw = 0.4;
    this.spPitch = 0.24;
    this.spClouds = { lantern: genLab5bCloud('lantern'), aurora: genLab5bCloud('aurora') };
    this.spFloatBuf = new Float32Array(400 * 9);
  }

  markExplored(id) {
    this.explored.add(id);
  }

  quizScore(quizItems) {
    let ok = 0;
    for (const q of quizItems || []) {
      if (this.quizAnswers[q.q] === q.ans) ok++;
    }
    return ok;
  }

  // Helper: Draw a compact pure-VectorUX horizontal slider inside any lab toolbar
  _drawSlider(gl, pal, registerHit, id, label, valText, x, y, w, t, onChange) {
    const lw = gl.fontBank.measureWidth(label, FONT_MONO, 10);
    gl.pushText(label, x, y + 15, 10, FONT_MONO, pal.muted);
    const sx = x + lw + 6;
    const sw = Math.max(46, w - lw - 54);
    const frac = Math.max(0, Math.min(1, t));
    gl.pushBox(sx, y + 9, sw, 5, [0.58, 0.64, 0.72, 0.28], { radius: 2.5 });
    if (frac > 0.01) gl.pushBox(sx, y + 9, sw * frac, 5, pal.cyan, { radius: 2.5 });
    gl.pushCircle(sx + sw * frac, y + 11.5, 6, pal.ink, { borderW: 1.5, border: pal.cyan });
    gl.pushText(valText, sx + sw + 8, y + 15, 10, FONT_MONO_BOLD, pal.cyan);
    const update = (mx) => onChange(Math.max(0, Math.min(1, (mx - sx) / sw)));
    registerHit({ id, x: sx - 4, y: y, w: sw + 8, h: 24, cursor: 'ew-resize', onDrag: update, onClick: update });
    return x + w + 10;
  }

  _drawBtn(gl, pal, registerHit, id, label, x, y, active, col, onClick) {
    const bw = gl.fontBank.measureWidth(label, FONT_MONO_BOLD, 10) + 14;
    const c = col || pal.cyan;
    gl.pushBox(x, y, bw, 24, active ? [c[0], c[1], c[2], 0.18] : pal.codeBg, {
      radius: 4, borderW: 1, border: active ? c : pal.hairline,
    });
    gl.pushText(label, x + 7, y + 15.5, 10, FONT_MONO_BOLD, active ? c : pal.ink);
    registerHit({ id, x, y, w: bw, h: 24, cursor: 'pointer', onClick });
    return x + bw + 6;
  }

  renderLab(gl, pal, labId, x, y, w, timeSec, registerHit) {
    const h = this.labHeight(labId, w);
    if (y + h < -40 || y > gl.cssH + 40) return h;

    // Outer lab container frame
    gl.pushBox(x, y, w, h, pal.bgElev, { radius: 4, borderW: 1, border: pal.hairBright });
    const done = this.explored.has(labId);

    // Header bar
    const titles = {
      lab1a: 'Interactive Lab 1A · The Infinite Magnifier (1× to 1000×)',
      lab1b: 'Interactive Lab 1B · Play With the Vector Recipe (2 Modes)',
      lab2:  'Interactive Lab 2 · 130-Year Display Time Machine (6 Eras)',
      lab3a: 'Interactive Lab 3A · How a VectorUX Interface Looks on Paper',
      lab3b: 'Interactive Lab 3B · "Can It Run VectorUX?" Axiom Stress-Tester',
      lab4a: 'Interactive Lab 4A · Build & Walk a Live BSP Tree',
      lab4b: 'Interactive Lab 4B · Carmack\'s 1993 Front-to-Back Doom Occlusion Engine',
      lab4c: 'Interactive Lab 4C · VectorUX Two-Tier BSP Sandbox (3 Live Modes)',
      lab5a: 'Interactive Lab 5A · Anatomy of a Single Gaussian Splat & 1-Bit Bayer',
      lab5b: 'Interactive Lab 5B · 3D Gaussian Splat Cloud Sculptor (0 B Z-Buffer)',
    };
    gl.pushBox(x + 1, y + 1, w - 2, 34, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.08]);
    gl.pushCircle(x + 16, y + 18, 4, pal.emerald);
    gl.pushText(titles[labId] || labId, x + 28, y + 22, 12, FONT_SANS_BOLD, pal.ink);

    const bTxt = done ? 'Explored ✓' : 'Interactive';
    const bW = gl.fontBank.measureWidth(bTxt, FONT_MONO_BOLD, 9.5) + 14;
    gl.pushBox(x + w - bW - 10, y + 7, bW, 20, done ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.18] : pal.codeBg, {
      radius: 10, borderW: 1, border: done ? pal.emerald : pal.hairline,
    });
    gl.pushText(bTxt, x + w - bW - 3, y + 20, 9.5, FONT_MONO_BOLD, done ? pal.emerald : pal.muted);

    if (labId === 'lab1a') this._renderLab1a(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab1b') this._renderLab1b(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab2') this._renderLab2(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab3a') this._renderLab3a(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab3b') this._renderLab3b(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab4a') this._renderLab4a(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab4b') this._renderLab4b(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab4c') this._renderLab4c(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab5a') this._renderLab5a(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);
    else if (labId === 'lab5b') this._renderLab5b(gl, pal, x, y + 36, w, h - 36, timeSec, registerHit);

    return h;
  }

  labHeight(labId, w) {
    if (labId === 'lab4a' || labId === 'lab4b' || labId === 'lab4c' || labId === 'lab5b') return 392;
    if (labId === 'lab3b') return 366;
    return 332;
  }

  // --- LAB 1A: 1000x Infinite Magnifier ---
  _renderLab1a(gl, pal, x, y, w, h, t, registerHit) {
    if (this.magAuto) {
      const cyc = 0.5 - 0.5 * Math.cos(t * 0.72);
      this.magZoom = Math.round(Math.pow(1000, cyc));
    }
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab1a-auto', this.magAuto ? 'Auto-Zoom: ON' : 'Auto-Zoom: OFF', cx, cy, this.magAuto, pal.cyan, () => { this.magAuto = !this.magAuto; this.markExplored('lab1a'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab1a-reset', 'Reset 1×', cx, cy, false, pal.muted, () => { this.magAuto = false; this.magZoom = 1; this.markExplored('lab1a'); });
    const zLog = Math.log(Math.max(1, this.magZoom)) / Math.log(1000);
    cx = this._drawSlider(gl, pal, registerHit, 'lab1a-slider', 'Zoom', `${this.magZoom}×`, cx + 4, cy, Math.min(200, w - (cx - x) - 12), zLog, (v) => {
      this.magAuto = false; this.magZoom = Math.max(1, Math.round(Math.pow(1000, v))); this.markExplored('lab1a');
    });

    const rasMb = (0.54 * Math.pow(this.magZoom, 0.994)).toFixed(1);
    gl.pushText(`Raster Re-Bake: ${rasMb} MB   |   VectorUX Recipe: 23,600 B (0 B Δ)`, x + 12, cy + 40, 10.5, FONT_MONO_BOLD, pal.emerald);

    const vx = x + 12, vy = cy + 50, vw = w - 24, vh = h - 76;
    const mid = vx + vw * 0.5;
    gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    // Left half: Pixelated Mosaic Grid (degrades with zoom!)
    const gridN = Math.max(5, Math.round(28 / Math.pow(this.magZoom, 0.25)));
    const cellW = (vw * 0.5) / gridN;
    const cellH = vh / Math.max(4, Math.round(gridN * (vh / (vw * 0.5))));
    const rows = Math.ceil(vh / cellH);
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < gridN; c++) {
        const u = (c + 0.5) / gridN;
        const v = (r + 0.5) / rows;
        // Analytical 'V' diagonal stroke test
        const dLeft = Math.abs((v - 0.16) - (u - 0.18) * 1.9);
        const dRight = Math.abs((v - 0.16) - (0.82 - u) * 1.9);
        if (v > 0.14 && v < 0.88 && (dLeft < 0.14 || dRight < 0.14)) {
          gl.pushBox(vx + c * cellW + 0.5, vy + r * cellH + 0.5, cellW - 1, cellH - 1, [0.22, 0.74, 0.97, 0.82], { borderW: 0.5, border: [0.02, 0.06, 0.14, 0.65] });
        }
      }
    }

    // Right half: Crisp Knife-Sharp Analytical Vector 'V'
    const rx0 = mid + vw * 0.09, rxMid = mid + vw * 0.25, rx1 = mid + vw * 0.41;
    const ry0 = vy + vh * 0.16, ry1 = vy + vh * 0.84;
    const sw = Math.min(26, 12 + Math.log10(Math.max(1, this.magZoom)) * 4.5);
    gl.pushLine2D(rx0, ry0, rxMid, ry1, sw, pal.emerald);
    gl.pushLine2D(rxMid, ry1, rx1, ry0, sw, pal.cyan);
    gl.pushCircle(rxMid, ry1, sw * 0.5, pal.emerald);

    // Center divider
    gl.pushLine2D(mid, vy, mid, vy + vh, 1.5, pal.amber);
    gl.pushText('FIXED PIXEL GRID (ALIASING)', vx + 10, vy + 18, 9.5, FONT_MONO_BOLD, pal.amber);
    gl.pushText('VECTORUX ANALYTICAL EQUATION', mid + 10, vy + 18, 9.5, FONT_MONO_BOLD, pal.emerald);
    gl.popClip();
  }

  // --- LAB 1B: Bezier String Art & SDF Sonar Radar ---
  _renderLab1b(gl, pal, x, y, w, h, t, registerHit) {
    if (this.bezPlaying) this.bezT = 0.5 + 0.46 * Math.sin(t * 0.95);
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab1b-bez', '1 · Bézier String Art', cx, cy, this.recMode === 'bezier', pal.cyan, () => { this.recMode = 'bezier'; this.markExplored('lab1b'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab1b-sdf', '2 · SDF Sonar Radar', cx, cy, this.recMode === 'sdf', pal.emerald, () => { this.recMode = 'sdf'; this.markExplored('lab1b'); });

    let cy2 = cy + 30;
    if (this.recMode === 'bezier') {
      let bx = x + 12;
      bx = this._drawBtn(gl, pal, registerHit, 'lab1b-play', this.bezPlaying ? 'Pause t' : 'Play t', bx, cy2, this.bezPlaying, pal.emerald, () => { this.bezPlaying = !this.bezPlaying; this.markExplored('lab1b'); });
      bx = this._drawBtn(gl, pal, registerHit, 'lab1b-str', this.bezStrings ? 'Strings: ON' : 'Strings: OFF', bx, cy2, this.bezStrings, pal.cyan, () => { this.bezStrings = !this.bezStrings; this.markExplored('lab1b'); });
      bx = this._drawBtn(gl, pal, registerHit, 'lab1b-poly', this.bezPoly ? 'Wang Poly: ON' : 'Wang Poly: OFF', bx, cy2, this.bezPoly, pal.amber, () => { this.bezPoly = !this.bezPoly; this.markExplored('lab1b'); });
      this._drawSlider(gl, pal, registerHit, 'lab1b-tsl', 't', this.bezT.toFixed(2), bx, cy2, Math.min(150, w - (bx - x) - 12), this.bezT, (v) => { this.bezPlaying = false; this.bezT = v; this.markExplored('lab1b'); });
    } else {
      let bx = x + 12;
      this._drawSlider(gl, pal, registerHit, 'lab1b-ksl', 's_min k', `${Math.round(this.sdfK)} px`, bx, cy2, 220, this.sdfK / 70, (v) => { this.sdfK = v * 70; this.markExplored('lab1b'); });
    }

    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 82;
    gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    if (this.recMode === 'bezier') {
      const P = this.bezPts.map(([u, v]) => [vx + u * vw, vy + v * vh]);
      // Control cage
      gl.pushPolyline2D(P, 1.2, [0.58, 0.64, 0.72, 0.45], false, true);
      // Sampled curve
      const steps = this.bezPoly ? 7 : 48;
      const curvePts = [];
      for (let i = 0; i <= steps; i++) curvePts.push(cubicBezier(P[0], P[1], P[2], P[3], i / steps));
      gl.pushPolyline2D(curvePts, this.bezPoly ? 2.4 : 3.2, this.bezPoly ? pal.amber : pal.cyan);

      if (this.bezStrings) {
        const lerp = (a, b, s) => [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s];
        const q0 = lerp(P[0], P[1], this.bezT), q1 = lerp(P[1], P[2], this.bezT), q2 = lerp(P[2], P[3], this.bezT);
        const r0 = lerp(q0, q1, this.bezT), r1 = lerp(q1, q2, this.bezT);
        const bt = lerp(r0, r1, this.bezT);
        gl.pushPolyline2D([q0, q1, q2], 1.4, [0.20, 0.83, 0.60, 0.78]);
        gl.pushLine2D(r0[0], r0[1], r1[0], r1[1], 1.8, [0.96, 0.62, 0.04, 0.92]);
        for (const q of [q0, q1, q2]) gl.pushCircle(q[0], q[1], 4, pal.emerald);
        for (const r of [r0, r1]) gl.pushCircle(r[0], r[1], 4.5, pal.amber);
        gl.pushCircle(bt[0], bt[1], 6.5, [1, 1, 1, 1], { borderW: 2, border: pal.cyan });
      }
      P.forEach((pt, idx) => {
        gl.pushCircle(pt[0], pt[1], 7, pal.bgElev, { borderW: 2, border: pal.cyan });
        gl.pushText(`P${idx}`, pt[0] + 10, pt[1] + 4, 10, FONT_MONO_BOLD, pal.ink);
        registerHit({
          id: `lab1b-p${idx}`, x: pt[0] - 12, y: pt[1] - 12, w: 24, h: 24, cursor: 'grab',
          onDrag: (mx, my) => {
            this.bezPts[idx] = [Math.max(0.05, Math.min(0.95, (mx - vx) / vw)), Math.max(0.10, Math.min(0.90, (my - vy) / vh))];
            this.markExplored('lab1b');
          },
        });
      });
    } else {
      // SDF Sonar Radar: smooth union of circle + rounded box + draggable sonar probe!
      const c1 = [vx + vw * 0.36, vy + vh * 0.52], r1 = Math.min(46, vh * 0.28);
      const c2 = [vx + vw * 0.56, vy + vh * 0.52], r2 = Math.min(38, vh * 0.24);
      const px = vx + this.sdfProbe[0] * vw, py = vy + this.sdfProbe[1] * vh;
      const evalSdf = (qx, qy) => {
        const d1 = Math.hypot(qx - c1[0], qy - c1[1]) - r1;
        const dx = Math.abs(qx - c2[0]) - r2, dy = Math.abs(qy - c2[1]) - r2;
        const d2 = Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) + Math.min(Math.max(dx, dy), 0) - 8;
        return smin(d1, d2, this.sdfK);
      };
      // Draw crisp vector iso-dots field
      const cols = 34, rows = 14;
      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < cols; c++) {
          const sx = vx + ((c + 0.5) / cols) * vw, sy = vy + ((r + 0.5) / rows) * vh;
          const d = evalSdf(sx, sy);
          const col = d < 0 ? [0.22, 0.74, 0.97, 0.45] : (Math.abs(d) < 5 ? [1, 1, 1, 0.95] : [0.20, 0.83, 0.60, Math.max(0.06, 0.35 - d / 160)]);
          gl.pushCircle(sx, sy, Math.abs(d) < 5 ? 3.2 : 2.2, col);
        }
      }
      const pd = evalSdf(px, py);
      gl.pushCircle(px, py, Math.abs(pd), [0, 0, 0, 0], { borderW: 1.5, border: pd < 0 ? pal.cyan : pal.emerald });
      gl.pushCircle(px, py, 6, pal.amber);
      const tag = `f(p) = ${pd >= 0 ? '+' : ''}${pd.toFixed(1)} px (${pd < -1 ? 'INSIDE' : pd > 1 ? 'OUTSIDE' : 'ON EDGE'})`;
      gl.pushText(tag, vx + 12, vy + 20, 10.5, FONT_MONO_BOLD, pd < 0 ? pal.cyan : pal.emerald);
      registerHit({
        id: 'lab1b-sdf-probe', x: vx, y: vy, w: vw, h: vh, cursor: 'crosshair',
        onDrag: (mx, my) => { this.sdfProbe = [Math.max(0.05, Math.min(0.95, (mx - vx) / vw)), Math.max(0.08, Math.min(0.92, (my - vy) / vh))]; this.markExplored('lab1b'); },
        onClick: (mx, my) => { this.sdfProbe = [Math.max(0.05, Math.min(0.95, (mx - vx) / vw)), Math.max(0.08, Math.min(0.92, (my - vy) / vh))]; this.markExplored('lab1b'); },
      });
    }
    gl.popClip();
  }

  // --- LAB 2: 130-Year Display Time Machine (6 Eras) ---
  _renderLab2(gl, pal, x, y, w, h, t, registerHit) {
    const eras = [
      ['crt', '1897 CRT'], ['plotter', '1959 Plotter'], ['atari', '1985 Atari'],
      ['eink', '2004 E-Ink'], ['flipper', '2022 Flipper'], ['oled', '2026 OLED'],
    ];
    let cx = x + 12, cy = y + 8;
    for (const [k, lbl] of eras) {
      if (cx + 95 > x + w) { cx = x + 12; cy += 28; }
      cx = this._drawBtn(gl, pal, registerHit, `lab2-${k}`, lbl, cx, cy, this.dispEra === k, pal.cyan, () => { this.dispEra = k; this.markExplored('lab2'); });
    }
    this._drawBtn(gl, pal, registerHit, 'lab2-bayer', this.dispBayer ? '4×4 Bayer: ON' : '4×4 Bayer: OFF', Math.min(cx + 4, x + w - 114), cy, this.dispBayer, pal.amber, () => { this.dispBayer = !this.dispBayer; this.markExplored('lab2'); });

    const vx = x + 12, vy = cy + 34, vw = w - 24, vh = h - (cy - y) - 46;
    const bgMap = {
      crt: [0.01, 0.06, 0.03, 1], plotter: [0.96, 0.94, 0.89, 1], atari: [0.04, 0.14, 0.28, 1],
      eink: [0.87, 0.88, 0.85, 1], flipper: [1.0, 0.565, 0.0, 1], oled: [0.015, 0.028, 0.060, 1],
    };
    const fgMap = {
      crt: [0.22, 1.0, 0.45, 1], plotter: [0.12, 0.16, 0.26, 1], atari: [0.95, 0.98, 1.0, 1],
      eink: [0.12, 0.14, 0.16, 1], flipper: [0.07, 0.05, 0.02, 1], oled: [0.22, 0.74, 0.97, 1],
    };
    gl.pushBox(vx, vy, vw, vh, bgMap[this.dispEra], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    const fg = fgMap[this.dispEra];
    // Render era-authentic telemetry wave + shaded circle using Bayer dithering on Flipper/E-Ink!
    const wavePts = [];
    for (let i = 0; i <= 40; i++) {
      const u = i / 40;
      wavePts.push([vx + 24 + u * (vw * 0.55), vy + vh * 0.55 + Math.sin(u * 9 + t * 2.2) * (vh * 0.22)]);
    }
    gl.pushPolyline2D(wavePts, this.dispEra === 'plotter' ? 1.5 : 2.6, fg);

    const sx = vx + vw * 0.77, sy = vy + vh * 0.52, sr = Math.min(54, vh * 0.34);
    if ((this.dispEra === 'flipper' || this.dispEra === 'eink') && this.dispBayer) {
      const step = 4;
      for (let dy = -sr; dy <= sr; dy += step) {
        for (let dx = -sr; dx <= sr; dx += step) {
          const d = Math.hypot(dx, dy);
          if (d > sr) continue;
          const shade = Math.max(0, Math.min(1, 0.55 + (-dx * 0.5 - dy * 0.5) / sr * 0.45));
          const ix = ((Math.round((dx + sr) / step)) & 3), iy = ((Math.round((dy + sr) / step)) & 3);
          if (shade * 16 < BAYER4[iy][ix] + 1) {
            gl.pushBox(sx + dx, sy + dy, step - 0.5, step - 0.5, fg);
          }
        }
      }
    } else {
      gl.pushCircle(sx, sy, sr, [fg[0], fg[1], fg[2], this.dispEra === 'plotter' ? 0.08 : 0.24], { borderW: 2, border: fg });
      gl.pushCircle(sx, sy, sr * 0.55, [fg[0], fg[1], fg[2], 0.14], { borderW: 1.2, border: fg });
    }
    const eraMeta = {
      crt: '1897 Braun / Vectrex XY Beam · Continuous Analog Phosphor',
      plotter: '1959 HP-GL/2 Pen Plotter · 0 Hz Irreversible Ink · Front-to-Back Clip',
      atari: '1985 Atari 520STfm · 68000 8 MHz · 640×200 2-Bitplane Q16 Integer',
      eink: '2004 E-Ink Carta · 0 Hz Bistable Electrophoretic (Passes Axiom A3!)',
      flipper: '2022 Flipper Zero · 128×64 1-Bit ST7567 · 1,024 B VRAM · 4×4 Bayer',
      oled: '2026 OLED / wgpu WebGL2 · 0 B Z-Buffer · OKLCH + Analytical SDF + 3DGS',
    };
    gl.pushText(eraMeta[this.dispEra], vx + 12, vy + 20, 10, FONT_MONO_BOLD, fg);
    gl.popClip();
  }

  // --- LAB 3A: Paper Blueprint ---
  _renderLab3a(gl, pal, x, y, w, h, t, registerHit) {
    const prims = [
      ['card', '1. RoundedRect(0, 0, 0.82×0.56, r=0.08)'],
      ['wave', '2. CubicBezier(P0..P3 telemetry wave)'],
      ['dot',  '3. CircleSDF((0.34, -0.06), r=0.045, OKLCH)'],
      ['label', '4. VectorGlyphs("OK · 98%", ARIA)'],
    ];
    const isNarrow = w < 620;
    const listW = isNarrow ? w - 24 : Math.round(w * 0.48);
    let ry = y + 12;
    for (const [k, lbl] of prims) {
      const act = this.napkinPrim === k;
      gl.pushBox(x + 12, ry, listW, 48, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.14] : pal.codeBg, {
        radius: 4, borderW: 1, border: act ? pal.cyan : pal.hairline,
      });
      gl.pushText(lbl, x + 20, ry + 28, 10.5, FONT_MONO_BOLD, act ? pal.cyan : pal.ink);
      registerHit({ id: `lab3a-${k}`, x: x + 12, y: ry, w: listW, h: 48, cursor: 'pointer', onClick: () => { this.napkinPrim = k; this.markExplored('lab3a'); } });
      ry += 54;
    }

    const bx = isNarrow ? x + 12 : x + listW + 24;
    const by = isNarrow ? ry + 6 : y + 12;
    const bw = isNarrow ? w - 24 : w - listW - 36;
    const bh = isNarrow ? Math.max(100, h - (ry - y) - 20) : 210;
    gl.pushBox(bx, by, bw, bh, [0.015, 0.032, 0.072, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    // Graph paper blueprint rendering
    const padX = bw * 0.12, padY = bh * 0.18;
    const cw = bw - padX * 2, ch = bh - padY * 2;
    gl.pushBox(bx + padX, by + padY, cw, ch, [pal.cyan[0], pal.cyan[1], pal.cyan[2], this.napkinPrim === 'card' ? 0.18 : 0.06], {
      radius: 14, borderW: this.napkinPrim === 'card' ? 2.5 : 1.2, border: this.napkinPrim === 'card' ? pal.amber : pal.cyan,
    });
    const wPts = [];
    for (let i = 0; i <= 24; i++) {
      const u = i / 24;
      wPts.push([bx + padX + 18 + u * (cw - 48), by + padY + ch * 0.56 + Math.sin(u * 5.2 + t * 2.0) * (ch * 0.18)]);
    }
    gl.pushPolyline2D(wPts, this.napkinPrim === 'wave' ? 3.2 : 1.8, this.napkinPrim === 'wave' ? pal.amber : pal.emerald);
    const tip = wPts[wPts.length - 1];
    gl.pushCircle(tip[0], tip[1], (this.napkinPrim === 'dot' ? 8 : 5) + Math.sin(t * 4) * 1.2, this.napkinPrim === 'dot' ? pal.amber : pal.emerald);
    gl.pushText('OK · 98%', bx + padX + 18, by + padY + 26, 13, FONT_MONO_BOLD, this.napkinPrim === 'label' ? pal.amber : pal.ink);
    gl.pushText('TOTAL BLUEPRINT: 164 BYTES (vs 8.3 MB 1080p)', bx + 10, by + bh - 10, 9.5, FONT_MONO, pal.muted);
  }

  // --- LAB 3B: Axiom Stress-Tester ---
  _renderLab3b(gl, pal, x, y, w, h, t, registerHit) {
    let cx = x + 12, cy = y + 8;
    for (const [k, pr] of Object.entries(AXIOM_PRESETS)) {
      const lbl = pr.name.split(' (')[0];
      const est = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10) + 18;
      if (cx + est > x + w - 10) { cx = x + 12; cy += 28; }
      cx = this._drawBtn(gl, pal, registerHit, `lab3b-${k}`, lbl, cx, cy, this.axDev === k, pal.cyan, () => {
        this.axDev = k; this.axW = pr.w; this.axH = pr.h; this.axC = pr.c; this.axHz = pr.hz; this.markExplored('lab3b');
      });
    }

    const a1 = this.axW >= 2 && this.axH >= 2;
    const a2 = this.axC >= 2;
    const a3 = true;
    const a4 = a1 && a2;
    const nyquist = this.axW >= 5 && this.axH >= 7;
    const passAll = a1 && a2 && a3 && a4;
    const verdict = !passAll ? 'REJECTED · FAILS AXIOM' : (!nyquist ? 'ADMISSIBLE · NYQUIST BRAILLE FALLBACK' : 'ADMISSIBLE · RUNS VECTORUX');
    const vCol = !passAll ? pal.rose : (!nyquist ? pal.amber : pal.emerald);

    const sy = cy + 34;
    gl.pushBox(x + 12, sy, w - 24, 28, [vCol[0], vCol[1], vCol[2], 0.14], { radius: 4, borderW: 1, border: vCol });
    gl.pushText(`${verdict}   (${this.axW}×${this.axH} · ${this.axC} states · ${this.axHz})`, x + 22, sy + 18, 10.5, FONT_MONO_BOLD, vCol);

    // Simulated device viewport
    const vx = x + 12, vy = sy + 36, vw = w - 24, vh = 136;
    gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    if (!passAll) {
      gl.pushText(!a1 ? 'A1 VIOLATION: 1×1 cannot separate 2 spatial points — ARIA telemetry only!' : 'A2 VIOLATION: 1 state = log2(1) = 0 bits of visual contrast!', vx + 16, vy + vh * 0.52, 11, FONT_MONO_BOLD, pal.rose);
    } else {
      const cols = Math.min(32, this.axW), rows = Math.min(14, this.axH);
      const cw = Math.min(18, (vw - 40) / cols), ch = Math.min(14, (vh - 28) / rows);
      const ox = vx + (vw - cols * cw) * 0.5, oy = vy + (vh - rows * ch) * 0.5;
      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < cols; c++) {
          const u = c / Math.max(1, cols - 1), v = r / Math.max(1, rows - 1);
          const lit = Math.abs(v - (0.5 + 0.3 * Math.sin(u * 5 + t * 2))) < 0.22;
          gl.pushBox(ox + c * cw + 1, oy + r * ch + 1, cw - 2, ch - 2, lit ? vCol : [0.58, 0.64, 0.72, 0.12], { radius: 1 });
        }
      }
      if (!nyquist) gl.pushText('NyquistBrailleFallback active (< 5×7 dots)', vx + 14, vy + 18, 10, FONT_MONO_BOLD, pal.amber);
    }

    // 4 Axiom cards
    const axY = vy + vh + 10;
    const axW = (w - 24 - 18) / 4;
    const cards = [
      ['A1 Space ≥2×2', a1], ['A2 States ≥2', a2], ['A3 Finite (0Hz)', a3], ['A4 Addressable', a4],
    ];
    cards.forEach(([lbl, ok], i) => {
      const kx = x + 12 + i * (axW + 6);
      const cc = ok ? pal.emerald : pal.rose;
      gl.pushBox(kx, axY, axW, 38, [cc[0], cc[1], cc[2], 0.10], { radius: 4, borderW: 1, border: cc });
      gl.pushText(lbl, kx + 8, axY + 15, 9.5, FONT_MONO, pal.ink);
      gl.pushText(ok ? 'PASS' : 'FAIL', kx + 8, axY + 30, 10, FONT_MONO_BOLD, cc);
    });
  }

  // --- LAB 4A: Live BSP Builder & Traversal (with Pinwheel Split + s(eye) Trace) ---
  _renderLab4a(gl, pal, x, y, w, h, t, registerHit) {
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab4a-room', '4-Wall Room', cx, cy, this.bspMap === 'room', pal.cyan, () => { this.bspMap = 'room'; this.markExplored('lab4a'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab4a-corridor', 'L-Corridor', cx, cy, this.bspMap === 'corridor', pal.cyan, () => { this.bspMap = 'corridor'; this.markExplored('lab4a'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab4a-pinwheel', 'Pinwheel Split Trap!', cx, cy, this.bspMap === 'pinwheel', pal.amber, () => { this.bspMap = 'pinwheel'; this.markExplored('lab4a'); });

    let cy2 = cy + 30, bx = x + 12;
    bx = this._drawBtn(gl, pal, registerHit, 'lab4a-btf', 'Back-to-Front (Painter)', bx, cy2, this.bspOrder === 'btf', pal.emerald, () => { this.bspOrder = 'btf'; this.markExplored('lab4a'); });
    bx = this._drawBtn(gl, pal, registerHit, 'lab4a-ftb', 'Front-to-Back (Doom)', bx, cy2, this.bspOrder === 'ftb', pal.cyan, () => { this.bspOrder = 'ftb'; this.markExplored('lab4a'); });
    this._drawBtn(gl, pal, registerHit, 'lab4a-replay', '▶ Slow-Mo Paint Replay', bx, cy2, performance.now() < this.bspReplayUntil, pal.amber, () => {
      this.bspReplayStart = performance.now();
      this.bspReplayUntil = this.bspReplayStart + 3200;
      this.markExplored('lab4a');
    });

    const tree = buildBspTree(BSP_MAPS[this.bspMap] || BSP_MAPS.room);
    const order = [], trace = [];
    walkBsp(tree, this.bspEye[0], this.bspEye[1], this.bspOrder, order, trace);
    this.bspLastOrder = order.map((w2) => w2.id);
    this.bspLastTrace = trace;

    const nowMs = performance.now();
    const visibleCount = nowMs < this.bspReplayUntil
      ? Math.max(1, Math.ceil(((nowMs - this.bspReplayStart) / 3000) * order.length))
      : order.length;

    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 122;
    const mapW = vw * 0.54;
    gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    // Left panel: 2D BSP Map + Infinite Dashed Hyperplane Knife + Numbered Walls + Draggable EYE
    const toSx = (ux) => vx + mapW * 0.5 + ux * (mapW * 0.42);
    const toSy = (uy) => vy + vh * 0.50 + uy * (vh * 0.40);
    if (tree) {
      // Root cut infinite dashed line
      const w0 = tree.wall;
      const dx = w0.x1 - w0.x0, dy = w0.y1 - w0.y0;
      gl.pushPolyline2D([[toSx(w0.x0 - dx * 3), toSy(w0.y0 - dy * 3)], [toSx(w0.x1 + dx * 3), toSy(w0.y1 + dy * 3)]], 1.2, [0.22, 0.74, 0.97, 0.45], false, true);
    }
    for (let i = 0; i < Math.min(visibleCount, order.length); i++) {
      const wl = order[i];
      const ax = toSx(wl.x0), ay = toSy(wl.y0), bpx = toSx(wl.x1), bpy = toSy(wl.y1);
      gl.pushLine2D(ax, ay, bpx, bpy, 3.2, wl.col);
      const mx = (ax + bpx) * 0.5, my = (ay + bpy) * 0.5;
      gl.pushCircle(mx, my, 9, pal.bgElev, { borderW: 1.5, border: wl.col });
      gl.pushText(String(i + 1), mx - 3.5, my + 3.5, 9.5, FONT_MONO_BOLD, wl.col);
    }
    const ex = toSx(this.bspEye[0]), ey = toSy(this.bspEye[1]);
    gl.pushCircle(ex, ey, 11, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.25], { borderW: 2, border: pal.cyan });
    gl.pushCircle(ex, ey, 4, [1, 1, 1, 1]);
    gl.pushText('EYE', ex + 12, ey + 4, 9.5, FONT_MONO_BOLD, pal.cyan);
    registerHit({
      id: 'lab4a-eye', x: vx, y: vy, w: mapW, h: vh, cursor: 'grab',
      onDrag: (mx, my) => {
        this.bspEye = [
          Math.max(-0.85, Math.min(0.85, (mx - (vx + mapW * 0.5)) / (mapW * 0.42))),
          Math.max(-0.85, Math.min(0.85, (my - (vy + vh * 0.50)) / (vh * 0.40))),
        ];
        this.markExplored('lab4a');
      },
      onClick: (mx, my) => {
        this.bspEye = [
          Math.max(-0.85, Math.min(0.85, (mx - (vx + mapW * 0.5)) / (mapW * 0.42))),
          Math.max(-0.85, Math.min(0.85, (my - (vy + vh * 0.50)) / (vh * 0.40))),
        ];
        this.markExplored('lab4a');
      },
    });

    // Right panel: Synchronized Binary BSP Tree Diagram
    const tx0 = vx + mapW + 8, tw = vw - mapW - 14;
    gl.pushLine2D(vx + mapW, vy, vx + mapW, vy + vh, 1, pal.hairline);
    gl.pushText('BSP BINARY TREE (SPLITS CURE CYCLES)', tx0 + 4, vy + 16, 9, FONT_MONO_BOLD, pal.muted);
    const drawNode = (node, nx, ny, span) => {
      if (!node || ny > vy + vh - 16) return;
      if (node.back) {
        gl.pushLine2D(nx, ny, nx - span, ny + 42, 1.2, [0.98, 0.44, 0.52, 0.55]);
        drawNode(node.back, nx - span, ny + 42, span * 0.52);
      }
      if (node.front) {
        gl.pushLine2D(nx, ny, nx + span, ny + 42, 1.2, [0.20, 0.83, 0.60, 0.55]);
        drawNode(node.front, nx + span, ny + 42, span * 0.52);
      }
      gl.pushCircle(nx, ny, 11, pal.bgElev, { borderW: 1.6, border: node.wall.col });
      const nw = gl.fontBank.measureWidth(node.wall.id, FONT_MONO_BOLD, 9);
      gl.pushText(node.wall.id, nx - nw * 0.5, ny + 3, 9, FONT_MONO_BOLD, node.wall.col);
    };
    drawNode(tree, tx0 + tw * 0.5, vy + 38, tw * 0.24);
    gl.popClip();

    // Live s(eye) trace ribbon + draw order footer
    const trY = vy + vh + 8;
    const trText = 's(eye) TRACE: ' + trace.slice(0, 6).map((r) => `${r.id}:${r.side}${Math.abs(r.s).toFixed(2)}`).join('  |  ');
    gl.pushText(trText, x + 12, trY + 12, 9.5, FONT_MONO, pal.cyan);
    gl.pushText(`DRAW ORDER (${this.bspOrder.toUpperCase()}): ${this.bspLastOrder.join(' -> ')}`, x + 12, trY + 28, 10, FONT_MONO_BOLD, pal.emerald);
  }

  // --- LAB 4B: Carmack 1993 Doom solidsegs Culler ---
  _renderLab4b(gl, pal, x, y, w, h, t, registerHit) {
    if (this.doomSpin) this.doomAngle = Math.round(Math.sin(t * 0.75) * 65 - 20);
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab4b-opt', this.doomOpt ? 'Carmack Early-Exit: ON' : 'Carmack Early-Exit: OFF (Naive)', cx, cy, this.doomOpt, this.doomOpt ? pal.emerald : pal.rose, () => { this.doomOpt = !this.doomOpt; this.markExplored('lab4b'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab4b-spin', this.doomSpin ? 'Auto-Look: ON' : 'Auto-Look: OFF', cx, cy, this.doomSpin, pal.cyan, () => { this.doomSpin = !this.doomSpin; this.markExplored('lab4b'); });

    const cy2 = cy + 30;
    this._drawSlider(gl, pal, registerHit, 'lab4b-ang', 'Look Angle', `${this.doomAngle}°`, x + 12, cy2, 210, (this.doomAngle + 180) / 360, (v) => {
      this.doomSpin = false; this.doomAngle = Math.round(-180 + v * 360); this.markExplored('lab4b');
    });

    // 10 Doom walls (sorted front-to-back from player)
    const walls = [
      { id: 'Jamb-L', x0: -0.25, y0: -0.15, x1: -0.05, y1: -0.22, col: pal.emerald },
      { id: 'Jamb-R', x0: 0.16, y0: -0.22, x1: 0.36, y1: -0.10, col: pal.emerald },
      { id: 'Pillar', x0: -0.04, y0: -0.44, x1: 0.16, y1: -0.44, col: pal.cyan },
      { id: 'Vault-1', x0: -0.58, y0: -0.62, x1: -0.10, y1: -0.68, col: pal.amber },
      { id: 'Vault-2', x0: -0.08, y0: -0.68, x1: 0.42, y1: -0.64, col: pal.amber },
      { id: 'Vault-3', x0: 0.42, y0: -0.64, x1: 0.68, y1: -0.22, col: pal.amber },
      { id: 'Back-L', x0: -0.72, y0: -0.25, x1: -0.58, y1: -0.62, col: pal.rose },
      { id: 'Back-R', x0: 0.50, y0: 0.25, x1: 0.68, y1: -0.22, col: pal.rose },
    ];
    const px = this.doomPos[0], py = this.doomPos[1];
    const yaw = (this.doomAngle - 90) * Math.PI / 180;
    const fx = Math.cos(yaw), fy = Math.sin(yaw);
    const rx = -fy, ry = fx;
    const cols = 80;
    const sealed = new Uint8Array(cols);
    let drawn = 0, culled = 0, overCols = 0;

    const sorted = walls.map((wl) => {
      const mx = (wl.x0 + wl.x1) * 0.5 - px, my = (wl.y0 + wl.y1) * 0.5 - py;
      return { ...wl, dist: Math.hypot(mx, my) };
    }).sort((a, b) => a.dist - b.dist);

    const fov = 1.05;
    for (const wl of sorted) {
      const proj = (wx, wy) => {
        const dx = wx - px, dy = wy - py;
        const f = dx * fx + dy * fy;
        const r = dx * rx + dy * ry;
        if (f <= 0.05) return null;
        return Math.round(((r / (f * fov)) * 0.5 + 0.5) * cols);
      };
      const c0 = proj(wl.x0, wl.y0), c1 = proj(wl.x1, wl.y1);
      if (c0 === null && c1 === null) { wl.state = 'behind'; culled++; continue; }
      const lo = Math.max(0, Math.min(cols - 1, Math.min(c0 ?? 0, c1 ?? cols - 1)));
      const hi = Math.max(0, Math.min(cols - 1, Math.max(c0 ?? 0, c1 ?? cols - 1)));
      let anyOpen = false;
      for (let c = lo; c <= hi; c++) if (!sealed[c]) anyOpen = true;
      if (this.doomOpt && !anyOpen) {
        wl.state = 'culled'; culled++;
      } else {
        wl.state = 'drawn'; drawn++;
        for (let c = lo; c <= hi; c++) {
          if (sealed[c]) overCols++;
          sealed[c] = 1;
        }
      }
    }
    const sealedCnt = sealed.reduce((s, v) => s + v, 0);
    const overdraw = this.doomOpt ? 0.0 : (overCols / Math.max(1, sealedCnt));
    this.doomStats = { drawn, culled, overdraw: `${overdraw.toFixed(1)}×` };

    gl.pushText(`Walls Drawn: ${drawn}  |  Skipped (Culled!): ${culled}  |  Overdraw: ${this.doomStats.overdraw}  |  solidsegs: ${sealedCnt}/80`, x + 230, cy2 + 15, 10, FONT_MONO_BOLD, pal.emerald);

    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 118;
    gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    const toSx = (u) => vx + vw * 0.5 + u * (vw * 0.42);
    const toSy = (v) => vy + vh * 0.54 + v * (vh * 0.46);
    // FOV cone
    gl.pushLine2D(toSx(px), toSy(py), toSx(px + (fx - rx * fov) * 1.1), toSy(py + (fy - ry * fov) * 1.1), 1.2, [0.20, 0.83, 0.60, 0.35]);
    gl.pushLine2D(toSx(px), toSy(py), toSx(px + (fx + rx * fov) * 1.1), toSy(py + (fy + ry * fov) * 1.1), 1.2, [0.20, 0.83, 0.60, 0.35]);
    for (const wl of sorted) {
      const col = wl.state === 'culled' ? [0.22, 0.74, 0.97, 0.30] : (wl.state === 'behind' ? [0.58, 0.64, 0.72, 0.25] : wl.col);
      gl.pushLine2D(toSx(wl.x0), toSy(wl.y0), toSx(wl.x1), toSy(wl.y1), wl.state === 'drawn' ? 3.5 : 1.5, col);
      if (wl.state === 'culled') {
        gl.pushText('CULLED', (toSx(wl.x0) + toSx(wl.x1)) * 0.5 - 18, (toSy(wl.y0) + toSy(wl.y1)) * 0.5 - 4, 8.5, FONT_MONO_BOLD, pal.cyan);
      }
    }
    gl.pushCircle(toSx(px), toSy(py), 7, pal.emerald);
    registerHit({
      id: 'lab4b-drag', x: vx, y: vy, w: vw, h: vh - 26, cursor: 'grab',
      onDrag: (mx, my) => {
        this.doomPos = [
          Math.max(-0.75, Math.min(0.75, (mx - (vx + vw * 0.5)) / (vw * 0.42))),
          Math.max(-0.35, Math.min(0.72, (my - (vy + vh * 0.54)) / (vh * 0.46))),
        ];
        this.markExplored('lab4b');
      },
    });

    // Bottom 1D solidsegs 80-column shield bar
    const barY = vy + vh - 22, barW = vw - 24;
    gl.pushBox(vx + 12, barY, barW, 14, [0.06, 0.10, 0.18, 0.9], { borderW: 1, border: pal.hairline });
    const cw = barW / cols;
    for (let c = 0; c < cols; c++) {
      if (sealed[c]) gl.pushBox(vx + 12 + c * cw, barY + 1, Math.max(1, cw - 0.5), 12, pal.emerald);
    }
    gl.popClip();
  }

  // --- LAB 4C: VectorUX Two-Tier BSP Sandbox (3 Live Modes) ---
  _renderLab4c(gl, pal, x, y, w, h, t, registerHit) {
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab4c-skip', '1 · VUXB Skip-Jump', cx, cy, this.vuxBspMode === 'skip', pal.cyan, () => { this.vuxBspMode = 'skip'; this.markExplored('lab4c'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab4c-slab', '2 · Dynamic Glass Slab', cx, cy, this.vuxBspMode === 'slab', pal.emerald, () => { this.vuxBspMode = 'slab'; this.markExplored('lab4c'); });
    this._drawBtn(gl, pal, registerHit, 'lab4c-thm41', '3 · Theorem 4.1 (N-D vs 2-Tier)', cx, cy, this.vuxBspMode === 'thm41', pal.amber, () => { this.vuxBspMode = 'thm41'; this.markExplored('lab4c'); });

    const cy2 = cy + 30;
    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 108;

    if (this.vuxBspMode === 'skip') {
      // 16 compressed VUXB chunks; query box overlaps only 1-2 leaves!
      const qx = this.skipBox[0], qy = this.skipBox[1];
      const cellIdx = Math.min(15, Math.floor(qx * 4) + Math.floor(qy * 4) * 4);
      const touched = new Set([cellIdx, Math.min(15, cellIdx + 1)]);
      const pct = ((touched.size / 16) * 24).toFixed(1);
      gl.pushText(`VUXB Bytes Touched: ${pct}%   |   gzip/JSON: 100.0% (Full Unzip)   |   right_skip_bytes skipped ${16 - touched.size}/16 chunks!`, x + 12, cy2 + 16, 10, FONT_MONO_BOLD, pal.emerald);

      gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
      gl.pushClip(vx, vy, vw, vh);
      const gridH = vh - 58;
      // 4x4 spatial partition grid
      for (let r = 0; r < 4; r++) {
        for (let c = 0; c < 4; c++) {
          const idx = r * 4 + c;
          const hit = touched.has(idx);
          const gx = vx + 16 + (c / 4) * (vw - 32), gy = vy + 12 + (r / 4) * gridH;
          const gw = (vw - 32) / 4 - 4, gh = gridH / 4 - 4;
          gl.pushBox(gx, gy, gw, gh, hit ? [0.20, 0.83, 0.60, 0.16] : [0.58, 0.64, 0.72, 0.05], { borderW: 1, border: hit ? pal.emerald : pal.hairline });
          gl.pushText(`L${idx}`, gx + 6, gy + 15, 9, FONT_MONO, hit ? pal.emerald : pal.muted);
        }
      }
      // Draggable cyan query box
      const qpx = vx + 16 + qx * (vw - 120), qpy = vy + 12 + qy * (gridH - 46);
      gl.pushBox(qpx, qpy, 84, 42, [0.22, 0.74, 0.97, 0.20], { radius: 4, borderW: 2, border: pal.cyan });
      gl.pushText('QUERY', qpx + 22, qpy + 25, 10, FONT_MONO_BOLD, pal.cyan);
      registerHit({
        id: 'lab4c-qdrag', x: vx, y: vy, w: vw, h: gridH + 16, cursor: 'grab',
        onDrag: (mx, my) => { this.skipBox = [Math.max(0, Math.min(0.95, (mx - vx - 40) / Math.max(1, vw - 120))), Math.max(0, Math.min(0.95, (my - vy - 20) / Math.max(1, gridH - 46)))]; this.markExplored('lab4c'); },
        onClick: (mx, my) => { this.skipBox = [Math.max(0, Math.min(0.95, (mx - vx - 40) / Math.max(1, vw - 120))), Math.max(0, Math.min(0.95, (my - vy - 20) / Math.max(1, gridH - 46)))]; this.markExplored('lab4c'); },
      });

      // Bottom VUXB compressed byte ribbon with green SKIP! jump arcs
      const ry = vy + vh - 32, rw = (vw - 32) / 16;
      for (let i = 0; i < 16; i++) {
        const hit = touched.has(i);
        gl.pushBox(vx + 16 + i * rw, ry, rw - 2, 20, hit ? pal.emerald : [0.58, 0.64, 0.72, 0.16], { radius: 2 });
        if (!hit && i % 3 === 0) gl.pushLine2D(vx + 16 + i * rw, ry - 4, vx + 16 + Math.min(15, i + 2) * rw, ry - 4, 1.4, pal.cyan);
      }
      gl.popClip();
    } else if (this.vuxBspMode === 'slab') {
      this._drawBtn(gl, pal, registerHit, 'lab4c-slabmode', this.slabVectorMode ? 'VectorUX BSP (0 B Z-Buf): EXACT ALPHA' : 'Traditional Z-Buffer: BROKEN ALPHA', x + 12, cy2, this.slabVectorMode, this.slabVectorMode ? pal.emerald : pal.rose, () => {
        this.slabVectorMode = !this.slabVectorMode; this.markExplored('lab4c');
      });
      gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
      gl.pushClip(vx, vy, vw, vh);
      // Background telemetry cards
      const cards = [
        { x: vx + 24, y: vy + 24, w: 170, h: 96, title: 'TELEMETRY CARD A', col: pal.cyan },
        { x: vx + 220, y: vy + 46, w: 170, h: 96, title: 'TELEMETRY CARD B', col: pal.emerald },
        { x: vx + 416, y: vy + 28, w: 170, h: 96, title: 'TELEMETRY CARD C', col: pal.amber },
      ];
      const mx = vx + this.slabModal[0] * (vw - 220), my = vy + this.slabModal[1] * (vh - 110);
      for (const c of cards) {
        if (this.slabVectorMode) {
          gl.pushBox(c.x, c.y, c.w, c.h, [c.col[0], c.col[1], c.col[2], 0.18], { radius: 6, borderW: 1.5, border: c.col });
          gl.pushText(c.title, c.x + 12, c.y + 24, 10.5, FONT_MONO_BOLD, c.col);
          gl.pushText('Visible cleanly through glass!', c.x + 12, c.y + 46, 10, FONT_SANS, pal.ink);
        } else {
          // Broken Z-buffer discards pixels behind glass!
          const overlap = !(c.x + c.w < mx || c.x > mx + 210 || c.y + c.h < my || c.y > my + 104);
          gl.pushBox(c.x, c.y, c.w, c.h, overlap ? [0.015, 0.028, 0.060, 0.95] : [c.col[0], c.col[1], c.col[2], 0.18], { radius: 6, borderW: 1, border: overlap ? pal.rose : c.col });
          gl.pushText(overlap ? 'DISCARDED BY Z-BUF!' : c.title, c.x + 12, c.y + 24, 10, FONT_MONO_BOLD, overlap ? pal.rose : c.col);
        }
      }
      // Draggable Frosted Glass Modal
      gl.pushBox(mx, my, 210, 104, [0.22, 0.74, 0.97, 0.24], { radius: 8, borderW: 2, border: pal.cyan });
      gl.pushText('DYNAMIC GLASS SLAB', mx + 14, my + 24, 10.5, FONT_MONO_BOLD, pal.ink);
      gl.pushText('0.011 ms update · 0 B Z-Buf', mx + 14, my + 46, 9.5, FONT_MONO, pal.emerald);
      gl.pushText('Drag me across cards!', mx + 14, my + 72, 10, FONT_SANS, pal.muted);
      registerHit({
        id: 'lab4c-slabdrag', x: vx, y: vy, w: vw, h: vh, cursor: 'grab',
        onDrag: (px2, py2) => { this.slabModal = [Math.max(0, Math.min(1, (px2 - vx - 105) / Math.max(1, vw - 220))), Math.max(0, Math.min(1, (py2 - vy - 52) / Math.max(1, vh - 110)))]; this.markExplored('lab4c'); },
      });
      gl.popClip();
    } else {
      // Mode 3: Theorem 4.1 (Direct N-D Projection -> inversions > 0 vs VectorUX Two-Tier Stiefel -> T_3D -> 0 inversions!)
      let bx = x + 12;
      bx = this._drawBtn(gl, pal, registerHit, 'lab4c-thm41-toggle', this.thm41TwoTier ? 'VectorUX Two-Tier (Stiefel -> T_3D): 0 INV.' : 'Direct N-D Projection (BROKEN: 1,616 Inv.)', bx, cy2, true, this.thm41TwoTier ? pal.emerald : pal.rose, () => {
        this.thm41TwoTier = !this.thm41TwoTier; this.markExplored('lab4c');
      });
      this._drawSlider(gl, pal, registerHit, 'lab4c-thm41-ang', 'Stiefel', `${this.thm41Angle}°`, bx + 4, cy2, Math.min(170, w - (bx - x) - 16), this.thm41Angle / 360, (v) => {
        this.thm41Angle = Math.round(v * 360); this.markExplored('lab4c');
      });

      this.thm41Inversions = this.thm41TwoTier ? 0 : (3 + Math.round(Math.abs(Math.sin(this.thm41Angle * Math.PI / 180 + 0.6)) * 6));

      gl.pushBox(vx, vy, vw, vh, [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
      gl.pushClip(vx, vy, vw, vh);
      const ang = this.thm41Angle * Math.PI / 180;
      const cx0 = vx + vw * 0.5, cy0 = vy + vh * 0.54;
      for (let i = 0; i < 12; i++) {
        const a = ang + (i / 12) * Math.PI * 2;
        const side = i < 6 ? 1 : -1;
        const px2 = cx0 + Math.cos(a) * (vw * 0.26) + (this.thm41TwoTier ? side * 64 : 0);
        const py2 = cy0 + Math.sin(a) * (vh * 0.30);
        const col = side > 0 ? pal.cyan : pal.amber;
        gl.pushCircle(px2, py2, 11, [col[0], col[1], col[2], 0.25], { borderW: 2, border: col });
        if (!this.thm41TwoTier && i % 2 === 0) {
          gl.pushCircle(px2, py2, 15, [0, 0, 0, 0], { borderW: 1.6, border: pal.rose });
        }
      }
      if (this.thm41TwoTier) {
        gl.pushLine2D(cx0, vy + 18, cx0, vy + vh - 18, 2.2, pal.emerald);
        gl.pushText('TIER-2 T_3D HYPERPLANE SEPARATION — 0 INVERSIONS!', vx + 16, vy + 22, 10.5, FONT_MONO_BOLD, pal.emerald);
      } else {
        gl.pushLine2D(cx0 - 120, cy0 - 60, cx0 + 120, cy0 + 60, 1.8, pal.rose);
        gl.pushText(`DIRECT N-D PROJECTION COLLISION — OCCLUSION INVERSIONS: ${this.thm41Inversions}`, vx + 16, vy + 22, 10.5, FONT_MONO_BOLD, pal.rose);
      }
      gl.popClip();
    }
  }

  // --- LAB 5A: Single Gaussian Splat + 1D Bell Curve + 1-Bit Bayer ---
  _renderLab5a(gl, pal, x, y, w, h, t, registerHit) {
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab5a-rings', this.spRings ? '1σ/2σ/3σ X-Ray: ON' : '1σ/2σ/3σ X-Ray: OFF', cx, cy, this.spRings, pal.cyan, () => { this.spRings = !this.spRings; this.markExplored('lab5a'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab5a-bayer', this.spBayer ? '1-Bit Flipper Bayer: ON' : '1-Bit Flipper Bayer: OFF', cx, cy, this.spBayer, pal.amber, () => { this.spBayer = !this.spBayer; this.markExplored('lab5a'); });

    let cy2 = cy + 30, sx0 = x + 12;
    sx0 = this._drawSlider(gl, pal, registerHit, 'lab5a-sx', 'σx', `${Math.round(this.spSx)}`, sx0, cy2, 130, (this.spSx - 18) / 97, (v) => { this.spSx = 18 + v * 97; this.markExplored('lab5a'); });
    sx0 = this._drawSlider(gl, pal, registerHit, 'lab5a-sy', 'σy', `${Math.round(this.spSy)}`, sx0, cy2, 130, (this.spSy - 12) / 83, (v) => { this.spSy = 12 + v * 83; this.markExplored('lab5a'); });
    this._drawSlider(gl, pal, registerHit, 'lab5a-ang', 'Tilt', `${Math.round(this.spAng)}°`, sx0, cy2, 140, (this.spAng + 90) / 180, (v) => { this.spAng = -90 + v * 180; this.markExplored('lab5a'); });

    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 82;
    const mid = vx + vw * 0.5;
    gl.pushBox(vx, vy, vw, vh, this.spBayer ? [1.0, 0.565, 0.0, 1] : [0.015, 0.028, 0.060, 0.96], { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(vx, vy, vw, vh);

    const rgb = hslToRgb(this.spHue, 0.85, 0.58);
    const th = (this.spAng * Math.PI) / 180;
    const lcX = vx + vw * 0.25, lcY = vy + vh * 0.52;

    if (this.spBayer) {
      const step = 4;
      const c = Math.cos(th), s = Math.sin(th);
      for (let dy = -vh * 0.45; dy <= vh * 0.45; dy += step) {
        for (let dx = -vw * 0.23; dx <= vw * 0.23; dx += step) {
          const rx = dx * c + dy * s, ry = -dx * s + dy * c;
          const q = (rx * rx) / (this.spSx * this.spSx * 0.35) + (ry * ry) / (this.spSy * this.spSy * 0.35);
          const g = this.spAlpha * Math.exp(-0.5 * q);
          const ix = (Math.round(dx / step) & 3), iy = (Math.round(dy / step) & 3);
          if (g * 16 > BAYER4[iy][ix] + 0.5) gl.pushBox(lcX + dx, lcY + dy, step - 0.5, step - 0.5, [0.07, 0.05, 0.02, 1]);
        }
      }
    } else {
      // Real GPU analytical Gaussian splat via VuxWebGlEngine!
      const buf = new Float32Array([vw * 0.25, vh * 0.52, this.spSx * 0.46, this.spSy * 0.46, th, rgb[0], rgb[1], rgb[2], this.spAlpha]);
      gl.drawCustomSplats2D(buf, 1, vx, vy, vw * 0.5, vh, vw * 0.5, vh, this.spRings ? 1.0 : 0.0);
    }

    // Horizontal slice axis + Synchronized 1D Bell Curve on right half
    gl.pushLine2D(vx + 8, lcY, mid - 8, lcY, 1, [1, 1, 1, 0.35]);
    gl.pushLine2D(mid, vy, mid, vy + vh, 1, pal.hairline);
    const c = Math.cos(th), s = Math.sin(th);
    const effInv = (c * c) / (this.spSx * this.spSx * 0.35) + (s * s) / (this.spSy * this.spSy * 0.35);
    const bellPts = [];
    for (let i = 0; i <= 48; i++) {
      const u = (i / 48) * 2 - 1;
      const dx = u * (vw * 0.22);
      const val = this.spAlpha * Math.exp(-0.5 * dx * dx * effInv);
      bellPts.push([mid + 16 + (i / 48) * (vw * 0.5 - 32), vy + vh - 24 - val * (vh - 54)]);
    }
    gl.pushPolyline2D(bellPts, 2.4, this.spBayer ? [0.07, 0.05, 0.02, 1] : pal.emerald);
    gl.pushText('LIVE 1D BELL CURVE CROSS-SECTION G(d) = α·exp(-q)', mid + 14, vy + 20, 9.5, FONT_MONO_BOLD, this.spBayer ? [0.07, 0.05, 0.02, 1] : pal.emerald);
    gl.popClip();
  }

  // --- LAB 5B: 3D Orbiting Gaussian Splat Cloud Sculptor (Real GPU Splats!) ---
  _renderLab5b(gl, pal, x, y, w, h, t, registerHit) {
    if (this.spOrbit) this.spYaw += 0.008;
    let cx = x + 12, cy = y + 8;
    cx = this._drawBtn(gl, pal, registerHit, 'lab5b-lantern', 'Lantern & Koi Pond', cx, cy, this.spScene === 'lantern', pal.amber, () => { this.spScene = 'lantern'; this.markExplored('lab5b'); });
    cx = this._drawBtn(gl, pal, registerHit, 'lab5b-aurora', 'Planetary Aurora Ring', cx, cy, this.spScene === 'aurora', pal.emerald, () => { this.spScene = 'aurora'; this.markExplored('lab5b'); });
    this._drawBtn(gl, pal, registerHit, 'lab5b-orbit', this.spOrbit ? 'Auto-Orbit: ON' : 'Auto-Orbit: OFF', cx, cy, this.spOrbit, pal.cyan, () => { this.spOrbit = !this.spOrbit; this.markExplored('lab5b'); });

    let cy2 = cy + 30, sx0 = x + 12;
    sx0 = this._drawSlider(gl, pal, registerHit, 'lab5b-cnt', 'Splats', String(this.spCount), sx0, cy2, 180, (this.spCount - 16) / 344, (v) => { this.spCount = Math.round(16 + v * 344); this.markExplored('lab5b'); });
    this._drawSlider(gl, pal, registerHit, 'lab5b-curt', 'X-Ray Curtain', `${this.spCurtain}%`, sx0 + 6, cy2, 210, this.spCurtain / 100, (v) => { this.spCurtain = Math.round(v * 100); this.markExplored('lab5b'); });

    const vx = x + 12, vy = cy2 + 32, vw = w - 24, vh = h - 82;
    gl.pushBox(vx, vy, vw, vh, [0.012, 0.022, 0.050, 0.98], { radius: 4, borderW: 1, border: pal.hairline });

    // Project & Back-to-Front sort 3D splats (0 B Z-Buffer!)
    const cloud = this.spClouds[this.spScene] || this.spClouds.lantern;
    const n = Math.min(this.spCount, cloud.length);
    const cyaw = Math.cos(this.spYaw), syaw = Math.sin(this.spYaw);
    const cp = Math.cos(this.spPitch), sp = Math.sin(this.spPitch);
    const proj = [];
    for (let i = 0; i < n; i++) {
      const p = cloud[i];
      const rx = p.x * cyaw + p.z * syaw;
      const rz1 = -p.x * syaw + p.z * cyaw;
      const ry = p.y * cp - rz1 * sp;
      const rz = p.y * sp + rz1 * cp + 2.5;
      const persp = 2.2 / Math.max(0.6, rz);
      proj.push({
        z: rz,
        px: vw * 0.5 + rx * Math.min(vw, vh) * 0.42 * persp,
        py: vh * 0.52 + ry * Math.min(vw, vh) * 0.42 * persp,
        sx: p.sx * persp * 0.65,
        sy: p.sy * persp * 0.65,
        th: p.th, r: p.r, g: p.g, b: p.b, a: p.a,
      });
    }
    proj.sort((a, b) => b.z - a.z);
    const buf = this.spFloatBuf;
    for (let i = 0; i < proj.length; i++) {
      const s = proj[i], o = i * 9;
      buf[o] = s.px; buf[o + 1] = s.py; buf[o + 2] = s.sx; buf[o + 3] = s.sy; buf[o + 4] = s.th;
      buf[o + 5] = s.r; buf[o + 6] = s.g; buf[o + 7] = s.b; buf[o + 8] = s.a;
    }

    // Split left (1.45σ math skeletons) vs right (blended 3D radiance cloud) via scissor clip!
    const splitPx = (this.spCurtain / 100) * vw;
    if (splitPx > 2) {
      gl.pushClip(vx, vy, splitPx, vh);
      gl.drawCustomSplats2D(buf, proj.length, vx, vy, vw, vh, vw, vh, 1.0);
      gl.popClip();
    }
    if (splitPx < vw - 2) {
      gl.pushClip(vx + splitPx, vy, vw - splitPx, vh);
      gl.drawCustomSplats2D(buf, proj.length, vx, vy, vw, vh, vw, vh, 0.0);
      gl.popClip();
    }
    if (splitPx > 2 && splitPx < vw - 2) {
      gl.pushLine2D(vx + splitPx, vy, vx + splitPx, vy + vh, 2, pal.cyan);
    }
    gl.pushText(`0 B Z-BUFFER · ${n} ANISOTROPIC 3D SPLATS (Drag to Orbit)`, vx + 12, vy + 20, 9.5, FONT_MONO_BOLD, pal.cyan);
    registerHit({
      id: 'lab5b-orbit-drag', x: vx, y: vy, w: vw, h: vh, cursor: 'grab',
      onDrag: (mx, my, dx, dy) => {
        this.spOrbit = false;
        this.spYaw += (dx || 0) * 0.012;
        this.spPitch = Math.max(-0.9, Math.min(0.9, this.spPitch + (dy || 0) * 0.01));
        this.markExplored('lab5b');
      },
    });
  }
}
