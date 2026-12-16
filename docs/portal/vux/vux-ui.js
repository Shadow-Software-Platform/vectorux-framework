// VectorUX Unified Pure-Vector Portal Shell, Responsive Document Layout, Theme Engine,
// Interactive Controls, Search Overlay, Mobile Drawer & Vectors/Splats Toggle + Reveal Slider.
// 100% Zero-HTML/CSS UI (DIR-01 / DIR-05), 0-Byte Z-Buffer, Full HTML Visual & Functional Parity.

import {
  FONT_SANS, FONT_SANS_BOLD, FONT_SANS_ITALIC,
  FONT_MONO, FONT_MONO_BOLD, FONT_DISPLAY,
} from './vux-fonts.js';
import { parseLatex, layoutMathNodes, drawLaidOutMath, drawVectorSvgFigure } from './vux-math-svg.js';

export const DEFAULT_VERSION = '1.0.0';
export const TOPBAR_H = 54;

export const NAV_ITEMS = [
  { key: 'home',         label: 'Overview',     href: '' },
  { key: 'guide',        label: 'Guide',        href: 'guide/' },
  { key: 'atari',        label: 'Atari ST',     href: 'atari/' },
  { key: 'flipper',      label: 'Flipper',      href: 'flipper/' },
  { key: 'examples',     label: 'Examples',     href: 'examples/' },
  { key: 'architecture', label: 'Architecture', href: 'architecture/' },
  { key: 'reference',    label: 'Reference',    href: 'reference/' },
  { key: 'api',          label: 'API',          href: 'api/' },
  { key: 'whitepaper',   label: 'Whitepaper',   href: 'whitepaper/' },
  { key: 'splats',       label: 'Splats',       href: 'splats/' },
  { key: 'lumina',       label: 'Lumina',       href: 'lumina/' },
  { key: 'studio',       label: 'Studio',       href: 'studio/' },
];

export function lerpCol(a, b, t) {
  return [
    a[0] + (b[0] - a[0]) * t,
    a[1] + (b[1] - a[1]) * t,
    a[2] + (b[2] - a[2]) * t,
    a[3] + (b[3] - a[3]) * t,
  ];
}

export function getPalette(lightMix) {
  const L = lightMix;
  return {
    bg:          lerpCol([0.0157, 0.0275, 0.0588, 1.0], [0.9333, 0.9490, 0.9686, 1.0], L),
    bgElev:      lerpCol([0.031,  0.055,  0.110,  0.86], [0.973,  0.980,  0.988,  0.92], L),
    scrim:       lerpCol([0.016,  0.027,  0.059,  0.64], [0.945,  0.961,  0.976,  0.80], L),
    scrimStrong: lerpCol([0.016,  0.027,  0.059,  0.90], [0.973,  0.980,  0.988,  0.95], L),
    hairline:    lerpCol([0.580,  0.639,  0.722,  0.22], [0.059,  0.090,  0.165,  0.16], L),
    hairBright:  lerpCol([0.220,  0.741,  0.973,  0.58], [0.008,  0.518,  0.780,  0.65], L),
    ink:         lerpCol([0.945,  0.961,  0.976,  1.0],  [0.059,  0.090,  0.165,  1.0],  L),
    muted:       lerpCol([0.580,  0.639,  0.722,  1.0],  [0.200,  0.255,  0.333,  1.0],  L),
    dim:         lerpCol([0.392,  0.455,  0.545,  1.0],  [0.278,  0.333,  0.412,  1.0],  L),
    cyan:        lerpCol([0.220,  0.741,  0.973,  1.0],  [0.008,  0.518,  0.780,  1.0],  L),
    emerald:     lerpCol([0.204,  0.827,  0.600,  1.0],  [0.020,  0.588,  0.412,  1.0],  L),
    amber:       lerpCol([0.961,  0.620,  0.043,  1.0],  [0.851,  0.467,  0.024,  1.0],  L),
    rose:        lerpCol([0.984,  0.443,  0.522,  1.0],  [0.882,  0.114,  0.282,  1.0],  L),
    codeBg:      lerpCol([0.027,  0.051,  0.102,  0.92], [0.886,  0.910,  0.941,  0.90], L),
    codePill:    lerpCol([0.055,  0.115,  0.210,  0.88], [0.850,  0.895,  0.945,  0.92], L),
    quoteBg:     lerpCol([0.025,  0.105,  0.090,  0.56], [0.880,  0.965,  0.935,  0.78], L),
    courseBg:    lerpCol([0.204,  0.827,  0.600,  0.10], [0.020,  0.588,  0.412,  0.09], L),
    courseText:  lerpCol([0.820,  0.980,  0.900,  1.0],  [0.024,  0.373,  0.275,  1.0],  L),
    rowAlt:      lerpCol([0.580,  0.639,  0.722,  0.04], [0.059,  0.090,  0.165,  0.04], L),
    rowSel:      lerpCol([0.220,  0.741,  0.973,  0.14], [0.008,  0.518,  0.780,  0.14], L),
  };
}

// =========================================================================
// Rich Inline Text Word Wrapper (uses exact VuxFontBank metrics — zero os-font-measure!)
// =========================================================================
function fontForRun(run, baseFont, baseBoldFont) {
  if (run.t === 'bold') return baseBoldFont;
  if (run.t === 'italic') return FONT_SANS_ITALIC;
  if (run.t === 'code') return FONT_MONO;
  if (run.t === 'mono') return FONT_MONO;
  if (run.t === 'mono-bold') return FONT_MONO_BOLD;
  return baseFont;
}

export function wrapRichRuns(runs, maxWidth, fontBank, baseSize, baseFont = FONT_SANS, baseBoldFont = FONT_SANS_BOLD, letterSpacing = 0) {
  const lines = [];
  let curLine = [];
  let curW = 0;
  let curMaxH = baseSize * 1.56;

  function pushLine() {
    lines.push({ items: curLine, width: curW, height: curMaxH });
    curLine = [];
    curW = 0;
    curMaxH = baseSize * 1.56;
  }

  for (const run of runs) {
    if (run.t === 'br') {
      pushLine();
      continue;
    }
    if (run.t === 'math') {
      const ast = parseLatex(run.v || '');
      const ml = layoutMathNodes(ast, fontBank, baseSize * 1.02, false);
      const mw = ml.width + 4;
      if (curW > 0 && curW + mw > maxWidth) pushLine();
      curLine.push({ ...run, mathLayout: ml, w: mw, size: baseSize });
      curW += mw;
      curMaxH = Math.max(curMaxH, ml.height + 6);
      continue;
    }

    const text = String(run.v || '');
    const fid = fontForRun(run, baseFont, baseBoldFont);
    const fsz = run.t === 'code' ? Math.max(10.5, baseSize * 0.87) : baseSize;
    const padX = run.t === 'code' ? 5 : 0;
    const ls = run.t === 'code' ? 0 : letterSpacing;

    const measureTok = (s, isSp) => {
      const raw = fontBank.measureWidth(s, fid, fsz, ls);
      const adv = (ls !== 0 && s.length > 0) ? Math.max(2, raw + ls) : raw;
      return adv + (isSp ? 0 : padX * 2);
    };

    // Keep short inline code spans intact inside ONE continuous pill!
    const tokens = (run.t === 'code' && text.length <= 28) ? [text] : text.split(/(\s+)/);
    for (const tok of tokens) {
      if (!tok) continue;
      const isSpace = /^\s+$/.test(tok);
      if (isSpace && curW === 0) continue;
      const tw = measureTok(tok, isSpace);
      if (!isSpace && curW > 0 && curW + tw > maxWidth) {
        pushLine();
      }
      // Hard-break super-long unbroken tokens (e.g. SHA-256 digests / URLs)
      if (!isSpace && tw > maxWidth && tok.length > 8) {
        let part = '';
        for (let ci = 0; ci < tok.length; ci++) {
          const cand = part + tok[ci];
          if (part && measureTok(cand, false) > maxWidth) {
            const pw = measureTok(part, false);
            curLine.push({ ...run, v: part, fid, fsz, padX, ls, w: pw });
            curW += pw;
            pushLine();
            part = tok[ci];
          } else {
            part = cand;
          }
        }
        if (part) {
          const pw = measureTok(part, false);
          curLine.push({ ...run, v: part, fid, fsz, padX, ls, w: pw });
          curW += pw;
        }
      } else {
        curLine.push({ ...run, v: tok, fid, fsz, padX: isSpace ? 0 : padX, ls, w: tw });
        curW += tw;
      }
    }
  }
  if (curLine.length > 0 || lines.length === 0) pushLine();
  return lines;
}

export function drawWrappedRichLines(gl, lines, x, y, pal, defaultCol, registerHit, onNavigate, align = 'left', boxW = 0) {
  // Precompute total multi-line span of contiguous gradient segments so cyan -> emerald (65%) -> amber sweeps across the full phrase!
  let totalGradW = 0;
  for (const line of lines) {
    for (const seg of line.items) {
      if (seg.t === 'grad') totalGradW += seg.w;
    }
  }
  let gradAccW = 0;
  let cy = y;
  for (const line of lines) {
    let cx = x;
    if (align === 'center' && boxW > 0) cx = x + Math.max(0, (boxW - line.width) * 0.5);
    const baseline = cy + line.height * 0.72;
    for (const seg of line.items) {
      if (seg.t === 'math' && seg.mathLayout) {
        drawLaidOutMath(gl, seg.mathLayout, cx + 2, baseline, pal.ink);
        cx += seg.w;
        continue;
      }
      let col = defaultCol;
      let opts = null;
      if (seg.t === 'cyan' || seg.t === 'link') col = pal.cyan;
      else if (seg.t === 'em') col = pal.emerald;
      else if (seg.t === 'amb') col = pal.amber;
      else if (seg.t === 'rose') col = pal.rose;
      else if (seg.t === 'muted') col = pal.muted;
      else if (seg.t === 'bold') col = pal.ink;
      else if (seg.t === 'grad') {
        col = pal.cyan;
        const spanW = Math.max(80, totalGradW);
        opts = { colB: pal.amber, gradTri: pal.emerald, gradOriginX: cx - gradAccW, gradSpanW: spanW };
        gradAccW += seg.w;
      } else if (seg.t === 'code') {
        col = pal.cyan;
        if (seg.padX > 0) {
          gl.pushBox(cx + 1, baseline - seg.fsz * 0.96, seg.w - 2, seg.fsz * 1.32, pal.codePill, {
            radius: 3, borderW: 0.75, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.24],
          });
        }
      }
      if (seg.ls) {
        opts = opts ? { ...opts, letterSpacing: seg.ls } : { letterSpacing: seg.ls };
      }
      gl.pushText(seg.v, cx + (seg.padX || 0), baseline, seg.fsz, seg.fid, col, opts);

      if (seg.t === 'link' && seg.href && registerHit) {
        gl.pushLine2D(cx, baseline + 2, cx + seg.w, baseline + 2, 1.0, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.48]);
        const href = seg.href;
        registerHit({
          x: cx, y: cy, w: seg.w, h: line.height,
          cursor: 'pointer',
          href,
          onClick: (ev) => onNavigate && onNavigate(href, ev),
        });
      }
      cx += seg.w;
    }
    cy += line.height;
  }
  return cy - y;
}

// =========================================================================
// Main Persistent VectorUX Portal Shell Controller (Topbar, Toggle+Slider, Search, Drawer, Scroll)
// =========================================================================
export class VuxPortalShell {
  constructor(gl, opts) {
    this.gl = gl;
    this.route = opts.route || 'home';
    this.rootPrefix = opts.rootPrefix || './';
    this.ledgerSha = opts.ledgerSha || '00000000000000000000000000000000';
    this.version = String(opts.version || DEFAULT_VERSION).replace(/^v/i, '');
    this.releaseTag = String(opts.releaseTag || `v${this.version}`);
    this.isHome = this.route === 'home';
    this.onThemeChange = opts.onThemeChange || null;
    this.onNavigate = opts.onNavigate || ((href, ev) => this.navigate(href, ev));
    this.onHomeShaderCycle = opts.onHomeShaderCycle || null;
    this.homeShaderLabel = 'Shader: Fresnel SDF';

    // Theme state (Dark Obsidian default, persisted in localStorage)
    let saved = null;
    try { saved = localStorage.getItem('vux_docs_theme'); } catch (_) {}
    this.theme = saved === 'light' ? 'light' : 'dark';
    this.lightMix = this.theme === 'light' ? 1.0 : 0.0;
    this.lightTarget = this.lightMix;
    this.gl.lightMix = this.lightMix;

    // VECTORS + SPLATS X-RAY TOGGLE & CONTINUOUS REVEAL SLIDER (0..100%)
    // Seamless by default (OFF / 0%) until toggled or slid by user (or ?xray=N)!
    const qp = new URLSearchParams(window.location.search);
    const qx = qp.get('xray');
    const initPct = qx !== null && !Number.isNaN(Number(qx)) ? Math.max(0, Math.min(100, Number(qx))) : 0;
    this.xrayOn = initPct > 0;
    this.revealPct = initPct;        // current rendered 0..100
    this.revealTarget = initPct;     // tween target 0..100
    this.lastNonZeroPct = initPct > 0 ? initPct : 50;
    this.draggingCurtain = false;
    this.draggingTopSlider = false;
    this.topSliderTrack = { x: 0, y: 0, w: 72, h: 16 };
    this.drawerSliderTrack = { x: 0, y: 0, w: 180, h: 20 };

    // Scroll state (for scrollable document routes)
    this.scrollY = 0;
    this.scrollTarget = 0;
    this.contentHeight = 900;
    this.draggingScrollbar = false;
    this.scrollbarDragOffset = 0;
    this.touchScrollActive = false;
    this.touchLastY = 0;
    this.touchVelY = 0;

    // Interactive overlays
    this.searchOpen = false;
    this.searchQuery = '';
    this.searchItems = null;
    this.searchLoading = false;
    this.searchScroll = 0;
    this.drawerOpen = false;
    this.tocMobileOpen = false;

    // Focused inline text input (zero HTML <input> DOM!)
    this.focusedInput = null; // { id, getValue, setValue, onSubmit }
    this.activeSlider = null; // { min, max, trackX, trackW, onChange }
    this.hoveredHit = null;
    this.hoverUrl = '';
    this.pointerX = -1000;
    this.pointerY = -1000;
    this.copyToast = { text: '', until: 0 };

    // Per-frame hit registry (topmost wins on reverse scan)
    this.hits = [];
    this.namedZones = new Map();

    // Sync initial reveal
    this.gl.revealRatio = this.revealPct / 100.0;
    this._bindEvents();
  }

  toggleTheme() {
    this.theme = this.theme === 'light' ? 'dark' : 'light';
    this.lightTarget = this.theme === 'light' ? 1.0 : 0.0;
    try { localStorage.setItem('vux_docs_theme', this.theme); } catch (_) {}
    if (this.onThemeChange) this.onThemeChange(this.theme);
  }

  toggleXray() {
    if (this.xrayOn && this.revealTarget > 0.5) {
      this.lastNonZeroPct = Math.max(15, this.revealTarget);
      this.xrayOn = false;
      this.revealTarget = 0;
    } else {
      this.xrayOn = true;
      this.revealTarget = Math.max(15, this.lastNonZeroPct || 50);
    }
  }

  setRevealPct(pct, instant = false) {
    const clamped = Math.max(0, Math.min(100, Number(pct) || 0));
    this.revealTarget = clamped;
    if (instant) this.revealPct = clamped;
    this.xrayOn = clamped > 0.5;
    if (clamped >= 5) this.lastNonZeroPct = clamped;
    this.gl.revealRatio = this.revealPct / 100.0;
  }

  setXray(on, pct = null, instant = false) {
    if (!on) {
      this.xrayOn = false;
      this.revealTarget = 0;
      if (instant) this.revealPct = 0;
    } else {
      const target = pct !== null ? Math.max(0, Math.min(100, Number(pct) || 0)) : Math.max(15, this.lastNonZeroPct || 50);
      this.xrayOn = target > 0.5;
      this.revealTarget = target;
      if (instant) this.revealPct = target;
      if (target >= 5) this.lastNonZeroPct = target;
    }
    this.gl.revealRatio = this.revealPct / 100.0;
  }

  scrollTo(y, instant = true) {
    const maxS = Math.max(0, this.contentHeight - this.gl.cssH);
    const clamped = Math.max(0, Math.min(maxS, Number(y) || 0));
    this.scrollTarget = clamped;
    if (instant) this.scrollY = clamped;
  }

  get activeInputId() {
    return this.focusedInput ? this.focusedInput.id : null;
  }

  focusInput(id, initialValue, onChange, onSubmit = null) {
    let val = String(initialValue || '');
    this.focusedInput = {
      id,
      getValue: () => val,
      setValue: (nv) => { val = String(nv); if (onChange) onChange(val); },
      onSubmit: () => { if (onSubmit) onSubmit(val); },
    };
  }

  openSearch() {
    this.drawerOpen = false;
    this.searchOpen = true;
    this.searchQuery = '';
    this.searchScroll = 0;
    this.focusedInput = {
      id: 'searchInput',
      getValue: () => this.searchQuery,
      setValue: (v) => { this.searchQuery = v; this.searchScroll = 0; },
      onSubmit: () => {
        const res = this.getFilteredSearch();
        if (res.length > 0) this.navigate(this.rootPrefix + res[0].url);
      },
    };
    this._ensureSearchIndex();
  }

  closeSearch() {
    this.searchOpen = false;
    if (this.focusedInput && this.focusedInput.id === 'searchInput') this.focusedInput = null;
  }

  async _ensureSearchIndex() {
    if (this.searchItems || this.searchLoading) return;
    this.searchLoading = true;
    try {
      const r = await fetch(`${this.rootPrefix}assets/search-index.json`);
      if (r.ok) this.searchItems = await r.json();
      else this.searchItems = [];
    } catch (_) {
      this.searchItems = [];
    }
    this.searchLoading = false;
  }

  getFilteredSearch() {
    const items = this.searchItems || [];
    const ql = this.searchQuery.trim().toLowerCase();
    const toks = ql ? ql.split(/\s+/).filter(Boolean) : [];
    return items.filter((it) => {
      if (!toks.length) return !!it.featured;
      const hay = `${it.title} ${it.category} ${it.summary || ''}`.toLowerCase();
      return toks.every((t) => hay.includes(t));
    }).slice(0, 28);
  }

  navigate(href, ev = null) {
    if (!href) return;
    if (href.startsWith('#')) {
      const id = href.slice(1);
      if (this.onHashJump) this.onHashJump(id);
      try { history.replaceState(null, '', '#' + id); } catch (_) {}
      return;
    }
    const isExt = /^https?:\/\//i.test(href);
    const newTab = isExt || (ev && (ev.ctrlKey || ev.metaKey || ev.button === 1));
    if (newTab) {
      window.open(href, '_blank', 'noopener');
    } else {
      window.location.href = href;
    }
  }

  showToast(text) {
    this.copyToast = { text, until: performance.now() + 1800 };
  }

  copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).catch(() => {});
    }
    this.showToast('Copied to clipboard');
  }

  step(dt) {
    const speed = Math.min(1, dt * 10);
    this.lightMix += (this.lightTarget - this.lightMix) * speed;
    if (Math.abs(this.lightTarget - this.lightMix) < 0.002) this.lightMix = this.lightTarget;
    this.gl.lightMix = this.lightMix;

    const rSpeed = Math.min(1, dt * 14);
    this.revealPct += (this.revealTarget - this.revealPct) * rSpeed;
    if (Math.abs(this.revealTarget - this.revealPct) < 0.08) this.revealPct = this.revealTarget;
    this.gl.revealRatio = this.revealPct / 100.0;

    // Smooth scroll clamping & touch inertia
    const maxS = Math.max(0, this.contentHeight - this.gl.cssH);
    if (!this.touchScrollActive && Math.abs(this.touchVelY) > 0.5) {
      this.scrollTarget = Math.max(0, Math.min(maxS, this.scrollTarget + this.touchVelY * dt * 60));
      this.touchVelY *= Math.pow(0.88, dt * 60);
    }
    this.scrollTarget = Math.max(0, Math.min(maxS, this.scrollTarget));
    this.scrollY += (this.scrollTarget - this.scrollY) * Math.min(1, dt * 18);
    if (Math.abs(this.scrollTarget - this.scrollY) < 0.25) this.scrollY = this.scrollTarget;
  }

  beginHits() {
    this.hits.length = 0;
    this.namedZones.clear();
  }

  registerHit(zone) {
    this.hits.push(zone);
    if (zone.id) this.namedZones.set(zone.id, zone);
  }

  hitTest(mx, my) {
    for (let i = this.hits.length - 1; i >= 0; i--) {
      const z = this.hits[i];
      if (mx >= z.x && mx <= z.x + z.w && my >= z.y && my <= z.y + z.h) {
        return z;
      }
    }
    return null;
  }

  _bindEvents() {
    const canvas = this.gl.canvas;

    const getPos = (e) => {
      const r = canvas.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };

    canvas.addEventListener('pointerdown', (e) => {
      canvas.focus();
      const [mx, my] = getPos(e);

      // 1. Check active hit zones (topmost first)
      const hit = this.hitTest(mx, my);
      if (hit) {
        if (hit.kind === 'curtain') {
          this.draggingCurtain = true;
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.kind === 'topSlider' || hit.kind === 'drawerSlider') {
          this.draggingTopSlider = true;
          this._activeXrayTrack = hit.kind === 'drawerSlider' ? this.drawerSliderTrack : this.topSliderTrack;
          this._applyXraySliderX(mx);
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.kind === 'slider') {
          this.activeSlider = hit;
          const t = Math.max(0, Math.min(1, (mx - hit.x) / Math.max(1, hit.w)));
          if (hit.onChange) hit.onChange(hit.min + t * (hit.max - hit.min));
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.kind === 'scrollbar') {
          this.draggingScrollbar = true;
          this.scrollbarDragOffset = my - hit.thumbY;
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.kind === 'input') {
          this.focusedInput = hit.inputSpec;
          if (hit.onClick) hit.onClick(e, mx, my);
          return;
        }
        if (hit.onDrag) {
          this._activeDragHit = hit;
          this._dragLastX = mx;
          this._dragLastY = my;
          hit.onDrag(mx, my, 0, 0);
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.onPointerDown) {
          this._activePointerHit = hit;
          hit.onPointerDown(e, mx, my);
          try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
          return;
        }
        if (hit.onClick) {
          if (!this.searchOpen) this.focusedInput = null;
          hit.onClick(e, mx, my);
          return;
        }
      }

      if (!this.searchOpen) this.focusedInput = null;
      if (this.onCanvasPointerDown && this.onCanvasPointerDown(e, mx, my)) return;

      // Touch drag scroll on mobile/touchscreens
      if (e.pointerType === 'touch') {
        this.touchScrollActive = true;
        this.touchLastY = my;
        this.touchVelY = 0;
        try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
      }
    });

    canvas.addEventListener('pointermove', (e) => {
      const [mx, my] = getPos(e);
      this.pointerX = mx;
      this.pointerY = my;
      if (this.draggingCurtain) {
        const pct = Math.max(0, Math.min(100, (mx / Math.max(1, this.gl.cssW)) * 100));
        this.setRevealPct(pct, true);
        canvas.style.cursor = 'ew-resize';
        return;
      }
      if (this.draggingTopSlider) {
        this._applyXraySliderX(mx);
        canvas.style.cursor = 'ew-resize';
        return;
      }
      if (this.activeSlider) {
        const s = this.activeSlider;
        const t = Math.max(0, Math.min(1, (mx - s.x) / Math.max(1, s.w)));
        if (s.onChange) s.onChange(s.min + t * (s.max - s.min));
        canvas.style.cursor = 'ew-resize';
        return;
      }
      if (this.draggingScrollbar) {
        const trackH = Math.max(1, this.gl.cssH - TOPBAR_H - 12);
        const maxS = Math.max(1, this.contentHeight - this.gl.cssH);
        const frac = Math.max(0, Math.min(1, (my - TOPBAR_H - 6 - this.scrollbarDragOffset) / Math.max(1, trackH - 44)));
        this.scrollTarget = frac * maxS;
        this.scrollY = this.scrollTarget;
        return;
      }
      if (this._activeDragHit && this._activeDragHit.onDrag) {
        const dx = mx - (this._dragLastX ?? mx);
        const dy = my - (this._dragLastY ?? my);
        this._dragLastX = mx;
        this._dragLastY = my;
        this._activeDragHit.onDrag(mx, my, dx, dy);
        canvas.style.cursor = this._activeDragHit.cursor || 'grabbing';
        return;
      }
      if (this._activePointerHit && this._activePointerHit.onPointerMove) {
        this._activePointerHit.onPointerMove(e, mx, my);
        return;
      }
      if (this.touchScrollActive) {
        const dy = this.touchLastY - my;
        this.touchLastY = my;
        this.touchVelY = dy;
        const maxS = Math.max(0, this.contentHeight - this.gl.cssH);
        this.scrollTarget = Math.max(0, Math.min(maxS, this.scrollTarget + dy));
        this.scrollY = this.scrollTarget;
        return;
      }
      if (this.onCanvasPointerMove && this.onCanvasPointerMove(e, mx, my)) return;

      const hit = this.hitTest(mx, my);
      this.hoveredHit = hit;
      this.hoverUrl = (hit && hit.href) ? hit.href : '';
      canvas.style.cursor = hit ? (hit.cursor || 'pointer') : (this.isHome ? 'grab' : 'default');
    });

    const endDrag = (e) => {
      this.draggingCurtain = false;
      this.draggingTopSlider = false;
      this.activeSlider = null;
      this.draggingScrollbar = false;
      this.touchScrollActive = false;
      this._activeDragHit = null;
      if (this._activePointerHit) {
        if (this._activePointerHit.onPointerUp) this._activePointerHit.onPointerUp(e);
        this._activePointerHit = null;
      }
      if (this.onCanvasPointerUp) this.onCanvasPointerUp(e);
    };
    canvas.addEventListener('pointerup', endDrag);
    canvas.addEventListener('pointercancel', endDrag);

    canvas.addEventListener('wheel', (e) => {
      e.preventDefault();
      if (this.searchOpen) {
        this.searchScroll = Math.max(0, this.searchScroll + e.deltaY * 0.7);
        return;
      }
      if (this.onCanvasWheel && this.onCanvasWheel(e)) return;
      const maxS = Math.max(0, this.contentHeight - this.gl.cssH);
      this.scrollTarget = Math.max(0, Math.min(maxS, this.scrollTarget + e.deltaY));
    }, { passive: false });

    window.addEventListener('keydown', (e) => {
      // Ctrl+K / Cmd+K global Search
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        if (this.searchOpen) this.closeSearch();
        else this.openSearch();
        return;
      }
      if (e.key === 'Escape') {
        if (this.searchOpen) { this.closeSearch(); return; }
        if (this.drawerOpen) { this.drawerOpen = false; return; }
        if (this.focusedInput) { this.focusedInput = null; return; }
      }

      // Active VectorUX text input
      if (this.focusedInput) {
        if (e.key === 'Backspace') {
          e.preventDefault();
          const v = this.focusedInput.getValue();
          this.focusedInput.setValue(v.slice(0, -1));
          return;
        }
        if (e.key === 'Enter') {
          e.preventDefault();
          if (this.focusedInput.onSubmit) this.focusedInput.onSubmit();
          return;
        }
        if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
          e.preventDefault();
          this.focusedInput.setValue(this.focusedInput.getValue() + e.key);
          return;
        }
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
          e.preventDefault();
          this.focusedInput.setValue('');
          return;
        }
        return;
      }

      // Route-specific keyboard hook first (Atari / Flipper / Splats / Lumina)
      if (this.onRouteKeyDown && this.onRouteKeyDown(e)) return;

      // Global X-Ray Toggle [X], Search [K / /], & Reveal Slider nudge [ / ]
      if (!e.ctrlKey && !e.metaKey && !e.altKey) {
        const k = e.key.toLowerCase();
        if (k === 'k' || e.key === '/') {
          e.preventDefault();
          if (this.searchOpen) this.closeSearch();
          else this.openSearch();
          return;
        }
        if (k === 'x') {
          e.preventDefault();
          this.toggleXray();
          return;
        }
        if (k === '[') {
          e.preventDefault();
          this.setRevealPct(this.revealTarget - 10);
          return;
        }
        if (k === ']') {
          e.preventDefault();
          this.setRevealPct(this.revealTarget + 10);
          return;
        }
        if (this.isHome && k === 's' && this.onHomeShaderCycle) {
          e.preventDefault();
          this.onHomeShaderCycle();
          return;
        }
        if (this.isHome && k === 'w') {
          e.preventDefault();
          this.toggleXray();
          return;
        }
      }

      // Standard page keyboard scroll
      const maxS = Math.max(0, this.contentHeight - this.gl.cssH);
      if (e.key === 'PageDown' || e.key === ' ') {
        e.preventDefault();
        this.scrollTarget = Math.min(maxS, this.scrollTarget + this.gl.cssH * 0.82);
      } else if (e.key === 'PageUp') {
        e.preventDefault();
        this.scrollTarget = Math.max(0, this.scrollTarget - this.gl.cssH * 0.82);
      } else if (e.key === 'Home') {
        this.scrollTarget = 0;
      } else if (e.key === 'End') {
        this.scrollTarget = maxS;
      } else if (e.key === 'ArrowDown') {
        this.scrollTarget = Math.min(maxS, this.scrollTarget + 64);
      } else if (e.key === 'ArrowUp') {
        this.scrollTarget = Math.max(0, this.scrollTarget - 64);
      }
    });
  }

  _applyXraySliderX(mx) {
    const tr = this._activeXrayTrack || this.topSliderTrack;
    const t = Math.max(0, Math.min(1, (mx - tr.x) / Math.max(1, tr.w)));
    this.setRevealPct(Math.round(t * 100), true);
  }

  // Draw persistent Topbar + Vectors/Splats Toggle & Slider + Mobile Drawer + Search Overlay + Split Curtain
  drawChrome(timeSec) {
    const gl = this.gl;
    const W = gl.cssW;
    const H = gl.cssH;
    const pal = getPalette(this.lightMix);
    const isCompact = W <= 1140;

    // 1. Scrollbar on right edge (when page scrolls)
    if (this.contentHeight > H + 10) {
      const trackY = TOPBAR_H + 6;
      const trackH = H - TOPBAR_H - 12;
      const thumbH = Math.max(36, (H / this.contentHeight) * trackH);
      const frac = this.scrollY / Math.max(1, this.contentHeight - H);
      const thumbY = trackY + frac * (trackH - thumbH);
      gl.pushBox(W - 8, trackY, 4, trackH, [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.16], { radius: 2 });
      gl.pushBox(W - 8, thumbY, 4, thumbH, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.55], { radius: 2 });
      this.registerHit({
        id: 'scrollbar', kind: 'scrollbar',
        x: W - 14, y: trackY, w: 14, h: trackH,
        thumbY, cursor: 'pointer',
      });
    }

    // 2. Topbar Chrome (height 54px, exact CSS parity)
    gl.pushBox(0, 0, W, TOPBAR_H, pal.scrimStrong, {
      borderW: 1, flags: 1, border: pal.hairline, layer: 1,
    });

    // Brand: VECTORUX V<release> (pulled dynamically from actual GitHub Release)
    const padX = W < 440 ? 12 : 16;
    const b1w = gl.pushText('VECTORUX', padX, 32, 13, FONT_MONO_BOLD, pal.ink, { letterSpacing: 1.0 });
    const b2w = gl.pushText(`V${this.version}`, padX + b1w + 7, 32, 12.5, FONT_MONO, pal.cyan, { letterSpacing: 0.6 });
    this.registerHit({
      id: 'brandLink', x: padX, y: 8, w: b1w + b2w + 10, h: 38,
      cursor: 'pointer', href: this.rootPrefix || './',
      onClick: (ev) => this.onNavigate(this.rootPrefix || './', ev),
    });

    // Right HUD Actions (measured right-to-left so zero clipping ever occurs!)
    let rx = W - padX;
    const drawHudBtn = (id, label, onClick, opts = null) => {
      const fsz = W < 420 ? 9.5 : 10.2;
      const bw = gl.fontBank.measureWidth(label, FONT_MONO_BOLD, fsz, 0.35) + (opts?.padX ?? 12);
      rx -= bw;
      const bx = rx;
      const by = 13;
      const bh = 28;
      const active = !!opts?.active;
      const bg = opts?.bg || (active ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.16] : [0, 0, 0, 0]);
      const border = opts?.border || (active ? pal.amber : [0, 0, 0, 0]);
      gl.pushBox(bx, by, bw, bh, bg, {
        radius: opts?.radius ?? 3,
        borderW: opts?.borderW ?? (active ? 1 : 0),
        border,
        flags: opts?.flags ?? 0,
      });
      const textCol = opts?.col || (active ? pal.amber : pal.muted);
      gl.pushText(label, bx + (opts?.padX ?? 12) * 0.5, 31, fsz, active ? FONT_MONO_BOLD : FONT_MONO, textCol, { letterSpacing: 0.35 });
      this.registerHit({ id, x: bx, y: by, w: bw, h: bh, cursor: 'pointer', onClick });
      rx -= (W < 420 ? 6 : 8);
      return { x: bx, w: bw };
    };

    if (isCompact) {
      drawHudBtn('menuBtn', this.drawerOpen ? 'CLOSE ×' : 'MENU ☰', () => {
        this.closeSearch();
        this.drawerOpen = !this.drawerOpen;
      }, { active: this.drawerOpen, col: pal.ink, border: pal.hairBright, borderW: 1, flags: 1 });
    }

    // Theme button (Porcelain / Obsidian)
    if (W >= 380) {
      drawHudBtn('themeBtn', this.theme === 'dark' ? 'PORCELAIN' : 'OBSIDIAN', () => this.toggleTheme());
    }

    // Search button
    if (!isCompact) {
      drawHudBtn('searchBtn', 'SEARCH [K]', () => this.openSearch());
    } else if (W >= 480) {
      drawHudBtn('searchBtn', 'SEARCH', () => this.openSearch());
    }

    // *** THE VECTORS+SPLATS REVEAL SLIDER + TOGGLE (always accessible!) ***
    const showTopSlider = W >= 560;
    const pctInt = Math.round(this.revealPct);
    if (showTopSlider) {
      const pctLbl = `${String(pctInt).padStart(2, ' ')}%`;
      const slW = W >= 1320 ? 66 : 52;
      const pillW = slW + 38;
      rx -= pillW;
      const sx = rx;
      const sy = 14;
      const sh = 26;
      const pillBg = this.xrayOn ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.12] : [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.08];
      const pillBr = this.xrayOn ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.55] : pal.hairline;
      gl.pushBox(sx, sy, pillW, sh, pillBg, { radius: 4, borderW: 1, border: pillBr });

      const trackX = sx + 8;
      const trackY = sy + 11;
      const trackH = 4;
      this.topSliderTrack = { x: trackX, y: sy, w: slW, h: sh };
      gl.pushBox(trackX, trackY, slW, trackH, [pal.muted[0], pal.muted[1], pal.muted[2], 0.35], { radius: 2 });
      const fillW = (this.revealPct / 100) * slW;
      if (fillW > 0.5) {
        gl.pushBox(trackX, trackY, fillW, trackH, pal.cyan, { radius: 2, fillB: pal.amber, gradMode: 1 });
      }
      const knobX = trackX + fillW;
      gl.pushCircle(knobX, trackY + 2, 5.5, this.xrayOn ? pal.amber : pal.cyan, {
        borderW: 1.4, border: pal.bg, glow: this.xrayOn ? 6 : 0,
      });
      gl.pushText(pctLbl, trackX + slW + 6, sy + 17, 9.6, FONT_MONO_BOLD, this.xrayOn ? pal.amber : pal.muted);

      this.registerHit({
        id: 'xraySlider', kind: 'topSlider',
        x: sx, y: sy, w: pillW, h: sh, cursor: 'ew-resize',
      });
      rx -= 6;
    }

    // Vectors/Splats Toggle Button
    drawHudBtn(
      'xrayToggleBtn',
      this.xrayOn ? 'VECTORS: ON' : 'VECTORS: OFF',
      () => this.toggleXray(),
      {
        active: this.xrayOn,
        padX: 10,
        bg: this.xrayOn ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.18] : [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.08],
        border: this.xrayOn ? pal.amber : [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.35],
        borderW: 1,
        col: this.xrayOn ? pal.amber : pal.cyan,
      },
    );

    // Home Shader cycle button on wide desktop
    if (this.isHome && W >= 1360 && this.onHomeShaderCycle) {
      drawHudBtn('shaderBtn', this.homeShaderLabel.toUpperCase(), () => this.onHomeShaderCycle());
    }

    // Center Navigation Rail + Separate Emerald Course Chip (Desktop > 1140px)
    if (!isCompact) {
      const navStartX = padX + b1w + b2w + 22;
      const navAvailW = rx - navStartX - 8;
      const fsz = W >= 1400 ? 10.0 : 9.2;
      const gap = W >= 1400 ? 8.5 : 6.0;

      // Measure total cluster width (12 nav links + divider + Course chip)
      let totalNavW = 0;
      const widths = NAV_ITEMS.map((it) => gl.fontBank.measureWidth(it.label.toUpperCase(), FONT_MONO, fsz, 0.35));
      for (let i = 0; i < widths.length; i++) totalNavW += widths[i] + (i > 0 ? gap : 0);
      const courseLbl = 'COURSE';
      const courseW = gl.fontBank.measureWidth(courseLbl, FONT_MONO_BOLD, fsz, 0.5) + 26;
      const clusterW = totalNavW + 18 + courseW;

      let nx = navStartX + Math.max(0, (navAvailW - clusterW) * 0.5);
      const railLeft = nx;
      for (let i = 0; i < NAV_ITEMS.length; i++) {
        const it = NAV_ITEMS[i];
        const lw = widths[i];
        const isAct = it.key === this.route;
        const col = isAct ? pal.ink : pal.muted;
        gl.pushText(it.label.toUpperCase(), nx, 31, fsz, FONT_MONO, col, { letterSpacing: 0.35 });
        if (isAct) {
          gl.pushBox(nx, TOPBAR_H - 2, lw, 2, pal.cyan);
        }
        const href = `${this.rootPrefix}${it.href}`;
        this.registerHit({
          id: `nav-${it.key}`, x: nx - 2, y: 6, w: lw + 4, h: TOPBAR_H - 8,
          cursor: 'pointer', href,
          onClick: (ev) => this.onNavigate(href, ev),
        });
        nx += lw + gap;
      }

      // Hairline vertical divider + Separate emerald Course chip
      const divX = nx + 3;
      gl.pushBox(divX, 18, 1, 18, pal.hairline);
      const chipX = divX + 10;
      const chipY = 14;
      const chipH = 26;
      const courseAct = this.route === 'course';
      gl.pushBox(chipX, chipY, courseW, chipH, pal.courseBg, {
        radius: 3, borderW: 1,
        border: courseAct ? pal.emerald : [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.45],
        glow: courseAct ? 14 : 6,
      });
      if (courseAct) gl.pushBox(chipX + 1, chipY + chipH - 2, courseW - 2, 2, pal.emerald);
      gl.pushCircle(chipX + 10, chipY + chipH * 0.5, 2.7, pal.emerald, { glow: 7 });
      gl.pushText(courseLbl, chipX + 18, chipY + 17, fsz, FONT_MONO_BOLD, courseAct ? pal.emerald : pal.courseText, { letterSpacing: 0.5 });
      const cHref = `${this.rootPrefix}course/`;
      this.registerHit({
        id: 'courseChip', x: chipX, y: chipY, w: courseW, h: chipH,
        cursor: 'pointer', href: cHref,
        onClick: (ev) => this.onNavigate(cHref, ev),
      });

      this.navGeom = {
        railCount: NAV_ITEMS.length,
        studioRight: Math.round(nx - gap),
        chipLeft: Math.round(chipX),
        chipRight: Math.round(chipX + courseW),
        hudLeft: Math.round(rx),
        railLeft: Math.round(railLeft),
        railClipPx: Math.max(0, Math.round((chipX + courseW) - rx)),
      };
    }

    // 3. Mobile Slide-Down Drawer (when open on <= 1140px)
    if (this.drawerOpen) {
      gl.pushBox(0, TOPBAR_H, W, H - TOPBAR_H, [0.008, 0.024, 0.055, 0.76]);
      const drawerH = Math.min(H - TOPBAR_H - 12, this.isHome ? 510 : 464);
      gl.pushBox(0, TOPBAR_H, W, drawerH, pal.bg, {
        borderW: 1, flags: 1, border: pal.hairBright,
      });
      let dy = TOPBAR_H + 16;
      const dPad = 16;
      const dW = W - dPad * 2;
      gl.pushText(`DOCUMENTATION & RUNTIMES (${NAV_ITEMS.length} SECTIONS)`, dPad, dy + 10, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 1.1 });
      dy += 20;

      const colW = (dW - 12) * 0.5;
      for (let i = 0; i < NAV_ITEMS.length; i++) {
        const it = NAV_ITEMS[i];
        const col = i % 2;
        const row = Math.floor(i / 2);
        const ix = dPad + col * (colW + 12);
        const iy = dy + row * 40;
        const isAct = it.key === this.route;
        gl.pushBox(ix, iy, colW, 36, isAct ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.12] : [0, 0, 0, 0], {
          borderW: 1, flags: 1, border: pal.hairline,
        });
        if (isAct) gl.pushBox(ix, iy, 2, 36, pal.cyan);
        gl.pushText(it.label.toUpperCase(), ix + 10, iy + 22, 11.2, FONT_MONO, isAct ? pal.ink : pal.muted);
        const href = `${this.rootPrefix}${it.href}`;
        this.registerHit({
          id: `drawer-${it.key}`, x: ix, y: iy, w: colW, h: 36, cursor: 'pointer', href,
          onClick: (ev) => { this.drawerOpen = false; this.onNavigate(href, ev); },
        });
      }
      dy += Math.ceil(NAV_ITEMS.length / 2) * 40 + 10;

      // Separate emerald Training Course card
      gl.pushBox(dPad, dy, dW, 44, pal.courseBg, {
        radius: 3, borderW: 1, border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.48],
      });
      gl.pushBox(dPad, dy, 3, 44, pal.emerald);
      gl.pushCircle(dPad + 16, dy + 22, 3, pal.emerald);
      gl.pushText('TRAINING COURSE · ATOMICS', dPad + 26, dy + 26, 11.2, FONT_MONO_BOLD, pal.emerald);
      gl.pushText(this.route === 'course' ? 'ACTIVE →' : 'OPEN →', dPad + dW - 64, dy + 26, 11, FONT_MONO_BOLD, pal.emerald);
      const cHref = `${this.rootPrefix}course/`;
      this.registerHit({
        id: 'drawer-course', x: dPad, y: dy, w: dW, h: 44, cursor: 'pointer', href: cHref,
        onClick: (ev) => { this.drawerOpen = false; this.onNavigate(cHref, ev); },
      });
      dy += 56;

      // Mobile Vector/Splat X-Ray Slider + Search + Theme controls inside drawer
      gl.pushText(`VECTORS + SPLATS X-RAY REVEAL (${pctInt}%)`, dPad, dy + 10, 10, FONT_MONO_BOLD, pal.amber, { letterSpacing: 0.9 });
      dy += 18;
      const trW = dW - 8;
      this.drawerSliderTrack = { x: dPad + 4, y: dy, w: trW, h: 24 };
      gl.pushBox(dPad + 4, dy + 10, trW, 4, [pal.muted[0], pal.muted[1], pal.muted[2], 0.35], { radius: 2 });
      const fW = (this.revealPct / 100) * trW;
      if (fW > 0.5) gl.pushBox(dPad + 4, dy + 10, fW, 4, pal.cyan, { radius: 2, fillB: pal.amber, gradMode: 1 });
      gl.pushCircle(dPad + 4 + fW, dy + 12, 7, this.xrayOn ? pal.amber : pal.cyan, { borderW: 1.5, border: pal.bg });
      this.registerHit({
        id: 'drawerXraySlider', kind: 'drawerSlider',
        x: dPad, y: dy, w: dW, h: 26, cursor: 'ew-resize',
      });
      dy += 34;

      // Quick utility buttons row in drawer
      const btnW = (dW - 10) * 0.5;
      gl.pushBox(dPad, dy, btnW, 36, pal.bgElev, { radius: 3, borderW: 1, border: pal.hairBright });
      gl.pushText('SEARCH DOCS [CTRL+K]', dPad + 10, dy + 22, 10.5, FONT_MONO_BOLD, pal.ink);
      this.registerHit({ id: 'drawerSearchBtn', x: dPad, y: dy, w: btnW, h: 36, cursor: 'pointer', onClick: () => this.openSearch() });

      gl.pushBox(dPad + btnW + 10, dy, btnW, 36, pal.bgElev, { radius: 3, borderW: 1, border: pal.hairline });
      gl.pushText(this.theme === 'dark' ? 'THEME: PORCELAIN' : 'THEME: OBSIDIAN', dPad + btnW + 20, dy + 22, 10.5, FONT_MONO_BOLD, pal.ink);
      this.registerHit({ id: 'drawerThemeBtn', x: dPad + btnW + 10, y: dy, w: btnW, h: 36, cursor: 'pointer', onClick: () => this.toggleTheme() });

      // Click outside drawer closes it
      this.registerHit({
        id: 'drawerBackdrop', x: 0, y: TOPBAR_H + drawerH, w: W, h: H - TOPBAR_H - drawerH,
        cursor: 'default', onClick: () => { this.drawerOpen = false; },
      });
    }

    // 4. Search Overlay Modal (Ctrl+K, 100% VectorUX)
    if (this.searchOpen) {
      gl.pushBox(0, 0, W, H, [0.008, 0.020, 0.050, 0.78]);
      const mw = Math.min(720, W - 28);
      const mh = Math.min(540, H - 80);
      const mx = (W - mw) * 0.5;
      const my = Math.max(58, (H - mh) * 0.35);

      gl.pushBox(mx, my, mw, mh, pal.bg, {
        radius: 6, borderW: 1, border: pal.hairBright, glow: 14,
      });
      gl.pushText(`SEARCH VECTORUX ${this.releaseTag} // ANYWHERE RUNTIME`, mx + 18, my + 26, 10.5, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 1.2 });

      // Close [ESC] button
      gl.pushBox(mx + mw - 64, my + 10, 48, 24, [0, 0, 0, 0], { radius: 3, borderW: 1, border: pal.hairline });
      gl.pushText('ESC', mx + mw - 50, my + 26, 10, FONT_MONO_BOLD, pal.muted);
      this.registerHit({ id: 'closeSearchBtn', x: mx + mw - 64, y: my + 10, w: 48, h: 24, cursor: 'pointer', onClick: () => this.closeSearch() });

      // Search Input Box
      const iy = my + 42;
      gl.pushBox(mx + 18, iy, mw - 36, 38, pal.codeBg, { radius: 4, borderW: 1.2, border: pal.cyan });
      const placeholder = 'Search crates, Rust APIs, Archify blueprints, CLI, HTML tags, Atari 520STfm, whitepaper...';
      const showTxt = this.searchQuery || placeholder;
      gl.pushText(showTxt, mx + 28, iy + 24, 13, FONT_MONO, this.searchQuery ? pal.ink : pal.dim);
      // Blinking analytical caret
      if (Math.floor(timeSec * 2.2) % 2 === 0) {
        const cw = gl.fontBank.measureWidth(this.searchQuery, FONT_MONO, 13);
        gl.pushBox(mx + 28 + cw + 1, iy + 9, 2, 20, pal.cyan);
      }
      this.registerHit({
        id: 'searchInput', kind: 'input',
        x: mx + 18, y: iy, w: mw - 36, h: 38, cursor: 'text',
        inputSpec: this.focusedInput,
      });

      // Results list
      const ly = iy + 48;
      const lh = mh - (ly - my) - 14;
      const matches = this.getFilteredSearch();
      gl.pushClip(mx + 14, ly, mw - 28, lh);
      let ry = ly - this.searchScroll;
      if (matches.length === 0) {
        gl.pushText(`No matches for "${this.searchQuery}". Try: vux-math, Atari, Archify, whitepaper, Studio, Q16, BSP.`, mx + 20, ry + 24, 12, FONT_MONO, pal.muted);
      } else {
        for (let i = 0; i < matches.length; i++) {
          const it = matches[i];
          const rowH = 52;
          if (ry + rowH >= ly && ry <= ly + lh) {
            gl.pushBox(mx + 18, ry, mw - 36, rowH - 4, [pal.hairline[0], pal.hairline[1], pal.hairline[2], 0.06], {
              radius: 3, borderW: 1, flags: 1, border: pal.hairline,
            });
            const tClip = it.title.length > 62 ? it.title.slice(0, 61) + '…' : it.title;
            const sClip = (it.summary || '').length > 78 ? it.summary.slice(0, 77) + '…' : (it.summary || '');
            gl.pushText(tClip, mx + 26, ry + 20, 12.5, FONT_SANS_BOLD, pal.ink);
            gl.pushText(sClip, mx + 26, ry + 38, 11, FONT_SANS, pal.muted);
            const catW = gl.fontBank.measureWidth(it.category || '', FONT_MONO, 9.5);
            gl.pushText(it.category || '', mx + mw - 26 - catW, ry + 20, 9.5, FONT_MONO_BOLD, pal.cyan);
            const href = `${this.rootPrefix}${it.url}`;
            this.registerHit({
              id: `search-res-${i}`, x: mx + 18, y: Math.max(ly, ry), w: mw - 36, h: rowH - 4,
              cursor: 'pointer', href,
              onClick: (ev) => { this.closeSearch(); this.onNavigate(href, ev); },
            });
          }
          ry += rowH;
        }
      }
      gl.popClip();

      // Backdrop click closes search
      this.registerHit({ id: 'searchBackdropTop', x: 0, y: 0, w: W, h: my, cursor: 'default', onClick: () => this.closeSearch() });
      this.registerHit({ id: 'searchBackdropBot', x: 0, y: my + mh, w: W, h: H - (my + mh), cursor: 'default', onClick: () => this.closeSearch() });
    }

    // 5. Glowing Split-Curtain Handle & Live X-Ray Telemetry HUD (ONLY when revealPct > 0.2!)
    if (this.revealPct > 0.2) {
      gl.flush();
      gl.noXrayOverlay = true;
      const splitX = (this.revealPct / 100) * W;

      // Vertical analytical curtain beam
      gl.pushBox(splitX - 1, TOPBAR_H, 2, H - TOPBAR_H, pal.amber, {
        fillB: pal.cyan, gradMode: 2, glow: 14,
      });

      // Draggable circular handle centered vertically (clamped inside viewport so 100% stays grabbable!)
      const hx = Math.max(20, Math.min(W - 20, splitX));
      const hy = TOPBAR_H + (H - TOPBAR_H) * 0.5;
      gl.pushCircle(hx, hy, 19, [0.035, 0.055, 0.095, 0.94], {
        borderW: 1.8, border: pal.amber, glow: 14,
      });
      gl.pushText('◄►', hx - 10.5, hy + 4.5, 11.5, FONT_MONO_BOLD, pal.amber);
      this.registerHit({
        id: 'xrayCurtainHandle', kind: 'curtain',
        x: hx - 22, y: TOPBAR_H, w: 44, h: H - TOPBAR_H, cursor: 'ew-resize',
      });

      // Dual Split-Curtain Badges (bottom-aligned above telemetry pill so top brand/eyebrow never overlap!)
      const badgeY = H - 66;
      if (splitX > 210) {
        const lblL = `VECTORS + SPLATS X-RAY (${pctInt}%)`;
        const lw = gl.fontBank.measureWidth(lblL, FONT_MONO_BOLD, 10, 0.5) + 18;
        gl.pushBox(14, badgeY, lw, 24, [0.03, 0.05, 0.10, 0.92], {
          radius: 4, borderW: 1, border: [pal.amber[0], pal.amber[1], pal.amber[2], 0.75],
        });
        gl.pushText(lblL, 23, badgeY + 16, 10, FONT_MONO_BOLD, pal.amber, { letterSpacing: 0.5 });
      }
      if (W - splitX > 180) {
        const lblR = 'SEAMLESS VECTORUX';
        const rw = gl.fontBank.measureWidth(lblR, FONT_MONO_BOLD, 10, 0.5) + 18;
        gl.pushBox(W - rw - 14, badgeY, rw, 24, [0.03, 0.05, 0.10, 0.92], {
          radius: 4, borderW: 1, border: [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.68],
        });
        gl.pushText(lblR, W - rw - 5, badgeY + 16, 10, FONT_MONO_BOLD, pal.emerald, { letterSpacing: 0.5 });
      }

      // Live Empirical VectorUX Anatomy Telemetry Strip (bottom-left of X-Ray side)
      if (splitX > 220) {
        const st = gl.stats;
        const tel = `TRIS: ${st.vecTris.toLocaleString()} | BEZIER GLYPHS: ${st.glyphCount.toLocaleString()} | SPLATS: ${st.splatCount.toLocaleString()} | Z-BUF: 0 B | HTML DOM: 0`;
        const tw = Math.min(splitX - 24, gl.fontBank.measureWidth(tel, FONT_MONO_BOLD, 9.8, 0.25) + 18);
        if (tw > 140) {
          gl.pushBox(14, H - 36, tw, 24, [0.025, 0.045, 0.090, 0.92], {
            radius: 4, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.55],
          });
          gl.pushClip(16, H - 36, tw - 4, 24);
          gl.pushText(tel, 22, H - 20, 9.8, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.25 });
          gl.popClip();
        }
      }
      gl.flush();
      gl.noXrayOverlay = false;
    }

    // 6. Subtle bottom-left link URL preview or copy toast
    const now = performance.now();
    if (this.copyToast.until > now) {
      gl.noXrayOverlay = true;
      const tw = gl.fontBank.measureWidth(this.copyToast.text, FONT_MONO_BOLD, 11) + 22;
      gl.pushBox(W - tw - 18, H - 44, tw, 28, [0.03, 0.14, 0.11, 0.96], { radius: 4, borderW: 1, border: pal.emerald });
      gl.pushText(this.copyToast.text, W - tw - 7, H - 26, 11, FONT_MONO_BOLD, pal.emerald);
      gl.flush();
      gl.noXrayOverlay = false;
    } else if (this.hoverUrl && !this.xrayOn) {
      const tw = Math.min(W - 32, gl.fontBank.measureWidth(this.hoverUrl, FONT_MONO, 10) + 16);
      gl.pushBox(10, H - 26, tw, 20, pal.scrimStrong, { radius: 3, borderW: 1, border: pal.hairline });
      gl.pushText(this.hoverUrl, 18, H - 12, 10, FONT_MONO, pal.muted);
    }
  }

  // Shared Footer Renderer (drawn at end of every document page)
  drawFooter(x, y, w) {
    const gl = this.gl;
    const pal = getPalette(this.lightMix);
    const shaShort = `${this.ledgerSha.slice(0, 16)}...${this.ledgerSha.slice(-8)}`;
    gl.pushBox(x, y, w, 1, pal.hairline);
    const l1 = `VectorUXFramework ${this.releaseTag} — Vectorized Framework for Anywhere Runtime · Author: Raul Astudillo Markoch · Rust 2024 · 0 External Deps · 0 Unsafe`;
    const wrapped1 = wrapRichRuns([{ t: 'muted', v: l1 }], w, gl.fontBank, 11, FONT_MONO, FONT_MONO_BOLD);
    let cy = y + 18;
    cy += drawWrappedRichLines(gl, wrapped1, x, cy, pal, pal.muted, null, null);
    cy += 4;
    const l2 = [
      { t: 'muted', v: 'Sealed Ledger Root: ' },
      { t: 'cyan', v: shaShort },
      { t: 'muted', v: ' · ' },
      { t: 'link', v: 'ledger_manifest.json', href: `${this.rootPrefix}proofs/ledger_manifest.json` },
      { t: 'muted', v: ' · ' },
      { t: 'link', v: 'GitHub', href: 'https://github.com/Shadow-Software-Platform/vectorux-framework' },
      { t: 'muted', v: ' · ' },
      { t: 'link', v: `Release ${this.releaseTag}`, href: `https://github.com/Shadow-Software-Platform/vectorux-framework/releases/tag/${this.releaseTag}` },
    ];
    const wrapped2 = wrapRichRuns(l2, w, gl.fontBank, 11, FONT_MONO, FONT_MONO_BOLD);
    cy += drawWrappedRichLines(gl, wrapped2, x, cy, pal, pal.muted, (z) => this.registerHit(z), this.onNavigate);
    return (cy - y) + 28;
  }
}

// =========================================================================
// Unified Responsive Document Block Renderer (renders JSON page specs identically to HTML)
// =========================================================================
export class VuxDocRenderer {
  constructor(shell, spec) {
    this.shell = shell;
    this.spec = spec;
    this.anchors = new Map();       // id -> document Y
    this.customRenderers = new Map(); // id -> fn(gl, x, y, w, h, timeSec, pal)
    this.tableFilters = new Map();  // tableId -> query string
    this.tableScroll = new Map();   // tableId -> scroll px
    this.tabStates = new Map();     // tabId -> active value
    this.detailsOpen = new Map();   // detailsId -> bool
    this.inputValues = new Map();   // inputId -> string
    this.svgCache = new Map();      // url -> parsed SVG json
    this.tocScroll = 0;

    // Initialize default open states / tab values
    if (spec && spec.defaults) {
      for (const [k, v] of Object.entries(spec.defaults.tabs || {})) this.tabStates.set(k, v);
      for (const [k, v] of Object.entries(spec.defaults.details || {})) this.detailsOpen.set(k, !!v);
    }

    this.shell.onHashJump = (id) => {
      const targetY = this.anchors.get(id);
      if (targetY !== undefined) {
        this.shell.scrollTarget = Math.max(0, targetY - TOPBAR_H - (this.spec.topOffset || 0) - 18);
      }
    };
  }

  ensureSvg(url) {
    if (this.svgCache.has(url)) return this.svgCache.get(url);
    this.svgCache.set(url, null);
    fetch(url).then((r) => r.ok ? r.json() : null).then((j) => {
      if (j) this.svgCache.set(url, j);
    }).catch(() => {});
    return null;
  }

  render(timeSec) {
    const gl = this.shell.gl;
    const W = gl.cssW;
    const H = gl.cssH;
    const pal = getPalette(this.shell.lightMix);
    const hasToc = !!(this.spec.toc && this.spec.toc.length > 0);
    const isCourse = !!this.spec.courseShell;
    const isDesktopToc = hasToc && W > 1040;
    const tocW = isDesktopToc ? (isCourse ? 204 : 230) : 0;
    const shellGap = isCourse ? 24 : 44;
    const padX = isCourse
      ? (W < 540 ? 12 : 22)
      : (W < 440 ? 14 : (W < 760 ? 20 : 36));
    const maxOuterW = isCourse ? 1720 : (this.spec.fullWidth ? 1380 : (hasToc ? 1380 : 1240));
    const shellW = Math.min(maxOuterW, W) - padX * 2;
    const shellX = (W - shellW) * 0.5;
    const homeLeftPad = (this.spec.homeStage && W >= 1040) ? 116 : 0;
    const articleX = isDesktopToc ? (shellX + tocW + shellGap) : (shellX + homeLeftPad);
    const articleW = isDesktopToc ? (shellW - tocW - shellGap) : (shellW - homeLeftPad);

    const topExtra = this.spec.topOffset || 0;
    const scrollY = this.shell.scrollY;
    this.anchors.clear();

    // Main document clip area below topbar
    gl.pushClip(0, TOPBAR_H + topExtra, W, H - TOPBAR_H - topExtra);

    // Course v3 Borderless Swiss Monograph full-viewport drafting veil (--course-veil)
    if (isCourse) {
      const veil = lerpCol([0.016, 0.027, 0.059, 0.80], [0.949, 0.965, 0.984, 0.88], gl.lightMix);
      gl.pushBox(0, TOPBAR_H + topExtra, W, H - TOPBAR_H - topExtra, veil);
    }

    let docY = TOPBAR_H + topExtra + (isCourse ? 10 : (this.spec.homeStage ? 34 : 28));

    // Mobile collapsible TOC accordion above H1 (when hasToc && !isDesktopToc)
    if (hasToc && !isDesktopToc) {
      const sy = docY - scrollY;
      const accH = 42;
      gl.pushBox(articleX, sy, articleW, accH, pal.bgElev, { radius: 4, borderW: 1, border: pal.hairline });
      gl.pushText(`${this.spec.tocTitle || 'ON THIS PAGE'} (${this.spec.toc.length})`, articleX + 14, sy + 26, 11.5, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(this.shell.tocMobileOpen ? '▲' : '▼', articleX + articleW - 24, sy + 26, 11, FONT_SANS_BOLD, pal.cyan);
      this.shell.registerHit({
        id: 'tocToggleBtn', x: articleX, y: sy, w: articleW, h: accH, cursor: 'pointer',
        onClick: () => { this.shell.tocMobileOpen = !this.shell.tocMobileOpen; },
      });
      docY += accH + 6;
      if (this.shell.tocMobileOpen) {
        const listY = docY - scrollY;
        const itemH = 30;
        const listH = this.spec.toc.length * itemH + 12;
        gl.pushBox(articleX, listY, articleW, listH, pal.scrimStrong, { radius: 4, borderW: 1, border: pal.hairline });
        this.spec.toc.forEach((t, ti) => {
          const iy = listY + 6 + ti * itemH;
          const indent = t.sub ? 22 : 12;
          gl.pushText(t.label, articleX + indent, iy + 20, t.sub ? 11.5 : 12, t.sub ? FONT_SANS : FONT_SANS_BOLD, t.sub ? pal.muted : pal.ink);
          this.shell.registerHit({
            id: `mtoc-${ti}`, x: articleX + 4, y: iy, w: articleW - 8, h: itemH, cursor: 'pointer',
            onClick: () => {
              this.shell.tocMobileOpen = false;
              const ay = this.anchors.get(t.id);
              if (ay !== undefined) this.shell.scrollTarget = Math.max(0, ay - TOPBAR_H - topExtra - 16);
            },
          });
        });
        docY += listH + 12;
      } else {
        docY += 10;
      }
    }

    // Exact styles.css .doc-article velvet surface (or Course v3 Borderless Swiss Monograph plane!)
    const articleStartY = docY;
    const panelPadL = isCourse ? (W < 540 ? 10 : 28) : (W < 540 ? 14 : 40);
    const panelPadR = isCourse ? (W < 540 ? 8 : 10) : (W < 540 ? 14 : 40);
    const innerX = articleX + (this.spec.transparent ? 0 : panelPadL);
    const innerW = articleW - (this.spec.transparent ? 0 : (panelPadL + panelPadR));

    if (isCourse) {
      const estH = Math.max(680, this.shell.contentHeight - articleStartY - 40);
      const artTop = articleStartY - scrollY;
      gl.pushBox(articleX, artTop, 1, estH, pal.hairline);
    } else if (!this.spec.transparent) {
      const estH = Math.max(680, this.shell.contentHeight - articleStartY - 60);
      const artTop = articleStartY - scrollY - 8;
      gl.pushBox(articleX, artTop, articleW, estH, pal.scrimStrong);
      gl.pushBox(articleX, artTop, articleW, 1, pal.hairline);
      gl.pushBox(articleX, artTop + estH - 1, articleW, 1, pal.hairline);
    }

    docY += (this.spec.transparent || isCourse) ? 2 : 24;

    // Render all document blocks
    for (const blk of (this.spec.blocks || [])) {
      const bw = (blk.leftCol && W >= 1040) ? Math.min(580, innerW) : innerW;
      docY += this._renderBlock(blk, innerX, docY, bw, scrollY, timeSec, pal);
    }

    // Footer
    docY += 20;
    const footH = this.shell.drawFooter(articleX, docY - scrollY, articleW);
    docY += footH;

    this.shell.contentHeight = Math.max(H, docY + 12);

    // Desktop Sticky TOC Rail (fixed in left gutter while article scrolls!)
    if (isDesktopToc) {
      const rx = shellX;
      const ry = TOPBAR_H + topExtra + (isCourse ? 10 : 22);
      const maxH = H - ry - 18;
      if (!isCourse) gl.pushBox(rx, ry, 1, maxH, pal.hairline);
      gl.pushClip(rx, ry, tocW, maxH);
      let ty = ry + 6 - this.tocScroll;
      const padL = isCourse ? 2 : 12;
      const titleLines = wrapRichRuns([{ t: 'cyan', v: `${this.spec.tocTitle || 'ON THIS PAGE'} (${this.spec.toc.length})` }], tocW - padL - 6, gl.fontBank, 10.5, FONT_MONO_BOLD, FONT_MONO_BOLD);
      ty += drawWrappedRichLines(gl, titleLines, rx + padL, ty, pal, pal.cyan, null, null);
      ty += 8;
      for (let i = 0; i < this.spec.toc.length; i++) {
        const it = this.spec.toc[i];
        const ay = this.anchors.get(it.id);
        const nxtAy = i + 1 < this.spec.toc.length ? this.anchors.get(this.spec.toc[i + 1].id) : 1e9;
        const isAct = (i === 0 && scrollY < 60) || (ay !== undefined && (scrollY + TOPBAR_H + 140 >= ay) && (nxtAy === undefined || scrollY + TOPBAR_H + 140 < nxtAy));
        const fsz = it.sub ? 10.2 : (isCourse ? 10.8 : 11.4);
        const indent = it.sub ? (padL + 10) : padL;
        const dotReserve = this.spec.tocDots && !it.sub ? 14 : 0;
        const actCol = isCourse ? pal.emerald : pal.cyan;
        const wLines = wrapRichRuns([{ t: isAct ? (isCourse ? 'em' : 'cyan') : (it.sub ? 'muted' : 'text'), v: it.label }], tocW - indent - 8 - dotReserve, gl.fontBank, fsz, isAct ? FONT_MONO_BOLD : FONT_MONO, FONT_MONO_BOLD);
        const itemH = wLines.reduce((s, l) => s + l.height * 0.80, 0) + (isCourse ? 3 : 4);
        if (isAct && !isCourse) gl.pushBox(rx, ty, 2, itemH - 2, pal.cyan);
        let ly = ty;
        for (const l of wLines) {
          drawWrappedRichLines(gl, [l], rx + indent, ly, pal, isAct ? actCol : (it.sub ? pal.dim : pal.muted), null, null);
          ly += l.height * 0.80;
        }
        if (this.spec.tocDots && !it.sub) {
          const done = ay !== undefined && scrollY + H * 0.45 >= ay;
          gl.pushCircle(rx + tocW - 10, ty + 7.5, 3, done ? pal.emerald : [0, 0, 0, 0], {
            borderW: 1, border: done ? pal.emerald : pal.hairBright, glow: done ? 6 : 0,
          });
        }
        if (ty + itemH > ry && ty < ry + maxH) {
          this.shell.registerHit({
            id: `toc-${it.id}`, x: rx, y: Math.max(ry, ty), w: tocW, h: itemH, cursor: 'pointer',
            onClick: () => {
              const target = this.anchors.get(it.id);
              if (target !== undefined) this.shell.scrollTarget = Math.max(0, target - TOPBAR_H - topExtra - 12);
            },
          });
        }
        ty += itemH + (isCourse ? 1.5 : 2);
      }
      if (this.spec.tocRoadmap && this.spec.tocRoadmap.length) {
        ty += 10;
        gl.pushBox(rx + padL, ty, tocW - padL - 8, 1, pal.hairline);
        ty += 10;
        gl.pushText('CURRICULUM ROADMAP', rx + padL, ty + 10, 9.5, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.6 });
        ty += 17;
        this.spec.tocRoadmap.forEach((rm, ri) => {
          gl.pushText(rm, rx + padL, ty + 10, 9.4, ri === 0 ? FONT_MONO_BOLD : FONT_MONO, ri === 0 ? pal.emerald : pal.dim);
          ty += 15;
        });
      }
      gl.popClip();
    }

    gl.popClip();
  }

  _renderBlock(blk, x, docY, w, scrollY, timeSec, pal) {
    const gl = this.shell.gl;
    if (blk.id) this.anchors.set(blk.id, docY);
    const sy = docY - scrollY;
    const isMob = gl.cssW < 740;

    switch (blk.type) {
      case 'anchor': {
        return 0;
      }

      case 'divider': {
        gl.pushBox(x, sy + 10, w, 1, pal.hairline);
        return 26;
      }

      case 'eyebrow': {
        const rightText = blk.versionEyebrow ? `ANYWHERE RUNTIME ${this.shell.releaseTag}` : blk.right;
        const runs = blk.runs || [
          { t: 'cyan', v: (blk.left || '').toUpperCase() },
          ...(rightText ? [{ t: 'muted', v: ' // ' }, { t: 'em', v: rightText.toUpperCase() }] : []),
        ];
        const lines = wrapRichRuns(runs, w, gl.fontBank, 10.8, FONT_MONO_BOLD, FONT_MONO_BOLD, 0.55);
        const h = drawWrappedRichLines(gl, lines, x, sy, pal, pal.cyan, null, null);
        return h + 6;
      }

      case 'metaInline': {
        const runs = (blk.runs || []).map((r) => ({ ...r, v: typeof r.v === 'string' ? r.v.toUpperCase() : r.v }));
        const lines = wrapRichRuns(runs, w, gl.fontBank, 10.6, FONT_MONO, FONT_MONO_BOLD, 0.35);
        for (const l of lines) l.height = 17;
        const innerH = lines.reduce((s, l) => s + l.height, 0);
        const boxH = innerH + 14;
        gl.pushBox(x, sy + 2, w, 1, pal.hairline);
        drawWrappedRichLines(gl, lines, x, sy + 9, pal, pal.muted, null, null);
        gl.pushBox(x, sy + boxH + 1, w, 1, pal.hairline);
        return boxH + 10;
      }

      case 'h1': {
        // Exact styles.css clamp(32px, 4.2vw, 54px); line-height: 1.06; letter-spacing: -0.032em
        const maxSz = blk.hero ? 54 : (blk.size || 54);
        const vwK = blk.vwFactor || 0.042;
        const fsz = isMob ? 28 : Math.max(30, Math.min(maxSz, gl.cssW * vwK));
        const ls = -fsz * 0.032;
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'bold', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w, gl.fontBank, fsz, FONT_DISPLAY, FONT_DISPLAY, ls);
        for (const l of lines) l.height = fsz * 1.06;
        const h = drawWrappedRichLines(gl, lines, x, sy, pal, pal.ink, null, null);
        return h + (this.spec.courseShell ? 10 : 16);
      }

      case 'h2': {
        // Exact styles.css clamp(22px, 2.5vw, 30px); line-height: 1.18; letter-spacing: -0.024em
        const maxSz = blk.size || 30;
        const fsz = isMob ? 21 : Math.max(22, Math.min(maxSz, gl.cssW * 0.025));
        const ls = -fsz * 0.024;
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'bold', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w, gl.fontBank, fsz, FONT_DISPLAY, FONT_DISPLAY, ls);
        for (const l of lines) l.height = fsz * 1.18;
        const h = drawWrappedRichLines(gl, lines, x, sy + 6, pal, pal.ink, null, null);
        return h + 16;
      }

      case 'h3': {
        const fsz = isMob ? 16 : 18.5;
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'bold', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w, gl.fontBank, fsz, FONT_SANS_BOLD, FONT_SANS_BOLD);
        for (const l of lines) l.height = fsz * 1.3;
        const h = drawWrappedRichLines(gl, lines, x, sy + 8, pal, pal.ink, null, null);
        return h + 16;
      }

      case 'h4': {
        const fsz = 14;
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'bold', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w, gl.fontBank, fsz, FONT_SANS_BOLD, FONT_SANS_BOLD);
        const h = drawWrappedRichLines(gl, lines, x, sy + 4, pal, pal.ink, null, null);
        return h + 8;
      }

      case 'p': {
        const fsz = blk.size || 15;
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'text', v: blk.text || '' }];
        const baseF = blk.mono ? FONT_MONO : FONT_SANS;
        const lines = wrapRichRuns(runs, w, gl.fontBank, fsz, baseF, FONT_SANS_BOLD);
        const defCol = blk.bright ? pal.ink : pal.muted;
        const h = drawWrappedRichLines(gl, lines, x, sy, pal, defCol, (z) => this.shell.registerHit(z), this.shell.onNavigate);
        return h + 13;
      }

      case 'list': {
        let cur = 0;
        const items = blk.items || [];
        items.forEach((it, idx) => {
          const marker = blk.ordered ? `${idx + 1}.` : '▪';
          gl.pushText(marker, x + 4, sy + cur + 16, 12.5, FONT_MONO_BOLD, pal.cyan);
          const runs = Array.isArray(it) ? it : [{ t: 'text', v: String(it) }];
          const lines = wrapRichRuns(runs, w - 24, gl.fontBank, 14, FONT_SANS, FONT_SANS_BOLD);
          const lh = drawWrappedRichLines(gl, lines, x + 24, sy + cur, pal, pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate);
          cur += lh + 5;
        });
        return cur + 8;
      }

      case 'blockquote': {
        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'text', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w - 34, gl.fontBank, 14.2, FONT_SANS, FONT_SANS_BOLD);
        const textH = lines.reduce((s, l) => s + l.height, 0);
        const boxH = textH + 26;
        gl.pushBox(x, sy + 2, w, boxH, pal.quoteBg, { radius: 2 });
        gl.pushBox(x, sy + 2, 3, boxH, pal.emerald);
        drawWrappedRichLines(gl, lines, x + 18, sy + 14, pal, pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate);
        return boxH + 16;
      }

      case 'marginNote': {
        const accent = blk.accent === 'cyan' ? pal.cyan : (blk.accent === 'amber' ? pal.amber : (blk.accent === 'rose' ? pal.rose : pal.emerald));
        const isBorderless = !!blk.borderless;
        const padL = isBorderless ? 16 : 14;
        const padT = isBorderless ? 4 : 12;
        const tagLines = blk.tag ? wrapRichRuns([{ t: 'text', v: blk.tag.toUpperCase() }], w - padL - 6, gl.fontBank, 10.2, FONT_MONO_BOLD, FONT_MONO_BOLD, 0.45) : [];
        for (const l of tagLines) l.height = 14.5;
        let innerH = tagLines.reduce((s, l) => s + l.height, 0) + (tagLines.length ? 4 : 0);
        const bodyWrapped = [];
        for (const p of (blk.paragraphs || [])) {
          const wl = wrapRichRuns(Array.isArray(p) ? p : [{ t: 'text', v: String(p) }], w - padL - 6, gl.fontBank, 13.6, FONT_SANS, FONT_SANS_BOLD);
          for (const l of wl) l.height = 20.5;
          bodyWrapped.push(wl);
          innerH += wl.reduce((s, l) => s + l.height, 0) + 6;
        }
        const workedWrapped = [];
        for (const wr of (blk.workedRows || [])) {
          const wl = wrapRichRuns(Array.isArray(wr) ? wr : [{ t: 'text', v: String(wr) }], w - padL - 6, gl.fontBank, 11.4, FONT_MONO, FONT_MONO_BOLD);
          for (const l of wl) l.height = 17.5;
          workedWrapped.push(wl);
          innerH += wl.reduce((s, l) => s + l.height, 0) + 10;
        }
        const boxH = innerH + (isBorderless ? 8 : 20);
        if (!isBorderless) {
          gl.pushBox(x, sy + 2, w, boxH, [accent[0], accent[1], accent[2], 0.06], { radius: 2 });
        }
        gl.pushBox(x, sy + 2, 2, boxH, accent);
        let cy = sy + padT;
        if (tagLines.length) cy += drawWrappedRichLines(gl, tagLines, x + padL, cy, pal, accent, null, null) + 4;
        for (const wl of bodyWrapped) {
          cy += drawWrappedRichLines(gl, wl, x + padL, cy, pal, isBorderless ? pal.muted : pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate) + 6;
        }
        workedWrapped.forEach((wl, wi) => {
          cy += drawWrappedRichLines(gl, wl, x + padL, cy, pal, pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate);
          if (wi + 1 < workedWrapped.length) {
            gl.pushBox(x + padL, cy + 4, w - padL - 4, 1, pal.hairline);
          }
          cy += 10;
        });
        return boxH + (isBorderless ? 10 : 14);
      }

      case 'worldSection': {
        // Exact styles.css .world-section: full-viewport spatial chapter (min-height: 100vh)
        // Top-left .editorial-block (scrim veil protecting text over 3D stage) + open right 3D stage
        // + bottom full-width opaque .editorial-wide deck!
        const minH = isMob ? 0 : Math.max(gl.cssH - TOPBAR_H - 18, 780);
        const padL = isMob ? 12 : 22;
        const topW = isMob ? w : Math.min(blk.maxW || 548, Math.round(w * 0.48));
        const estTopH = blk._lastTopH || 340;

        // 1. Top-left .editorial-block with opaque-to-fade scrim veil + left bright cyan accent hairline
        gl.pushBox(x, sy, topW, estTopH, [pal.scrimStrong[0], pal.scrimStrong[1], pal.scrimStrong[2], 0.86], {
          fillB: [pal.scrimStrong[0], pal.scrimStrong[1], pal.scrimStrong[2], isMob ? 0.82 : 0.14],
          gradMode: 1,
        });
        gl.pushBox(x, sy, 2, estTopH, pal.hairBright);
        let topH = 16;
        for (const child of (blk.top || [])) {
          topH += this._renderBlock(child, x + padL, docY + topH, topW - padL - 10, scrollY, timeSec, pal);
        }
        topH += 10;
        blk._lastTopH = topH;

        // 2. Bottom full-width .editorial-wide deck (pinned near bottom of 100vh viewport, cleanly below 3D stage!)
        const botBlocks = blk.bottom || [];
        let endDocY = docY + topH;
        if (botBlocks.length > 0) {
          const estBotH = blk._lastBotH || 180;
          const targetBotY = isMob
            ? (docY + topH + 18)
            : Math.max(docY + topH + 26, docY + minH - estBotH - 22);
          const botScreenY = targetBotY - scrollY;
          if (!blk.bottomTransparent) {
            const bPadX = isMob ? 14 : 24;
            const bPadY = isMob ? 14 : 18;
            gl.pushBox(x, botScreenY, w, estBotH, [pal.scrimStrong[0], pal.scrimStrong[1], pal.scrimStrong[2], 0.94]);
            gl.pushBox(x, botScreenY, w, 1, pal.hairline);
            gl.pushBox(x, botScreenY + estBotH - 1, w, 1, pal.hairline);
            let bh = bPadY;
            for (const child of botBlocks) {
              bh += this._renderBlock(child, x + bPadX, targetBotY + bh, w - bPadX * 2, scrollY, timeSec, pal);
            }
            bh += bPadY - 6;
            blk._lastBotH = bh;
            endDocY = targetBotY + bh;
          } else {
            let bh = 0;
            for (const child of botBlocks) {
              bh += this._renderBlock(child, x, targetBotY + bh, w, scrollY, timeSec, pal);
            }
            blk._lastBotH = bh;
            endDocY = targetBotY + bh;
          }
        }
        const totalH = Math.max(minH, (endDocY - docY) + (isMob ? 28 : 34));
        return totalH;
      }

      case 'editorialBox': {
        // Exact styles.css .editorial-block: left bright cyan accent line + horizontal fade scrim
        const padL = isMob ? 12 : 22;
        const bw = isMob ? w : Math.min(blk.maxW || 560, w);
        let h = 16;
        // Measure & render inside left-accent veil
        const startY = docY;
        const boxStartScreenY = sy;
        // Estimate/use cached height for backing veil
        const estH = blk._lastH || 420;
        gl.pushBox(x, boxStartScreenY, bw, estH, pal.scrim, {
          fillB: [pal.scrim[0], pal.scrim[1], pal.scrim[2], 0.0],
          gradMode: 1,
        });
        gl.pushBox(x, boxStartScreenY, 2, estH, pal.hairBright);
        for (const child of (blk.blocks || [])) {
          h += this._renderBlock(child, x + padL, startY + h, bw - padL, scrollY, timeSec, pal);
        }
        h += 12;
        blk._lastH = h;
        return h + 14;
      }

      case 'editorialSplit': {
        if (isMob || w < 680) {
          let h = 0;
          for (const b of (blk.left || [])) h += this._renderBlock(b, x, docY + h, w, scrollY, timeSec, pal);
          for (const b of (blk.right || [])) h += this._renderBlock(b, x, docY + h, w, scrollY, timeSec, pal);
          return h;
        }
        const gap = blk.gap || 24;
        const rightW = blk.rightPx ? Math.min(blk.rightPx, Math.round(w * 0.40)) : Math.round((w - gap) * (1 - (blk.ratio || 0.568)));
        const leftW = w - gap - rightW;
        let lh = 0;
        for (const b of (blk.left || [])) lh += this._renderBlock(b, x, docY + lh, leftW, scrollY, timeSec, pal);
        let rh = 0;
        for (const b of (blk.right || [])) rh += this._renderBlock(b, x + leftW + gap, docY + rh, rightW, scrollY, timeSec, pal);
        return Math.max(lh, rh) + 6;
      }

      case 'swissGrid': {
        const cols = isMob ? 1 : Math.min(blk.cols || 3, w < 840 ? 2 : (blk.cols || 3));
        const gap = 16;
        const cw = (w - gap * (cols - 1)) / cols;
        const cells = blk.cells || [];
        let totalH = 0;
        for (let r = 0; r < cells.length; r += cols) {
          let rowH = 0;
          // Render row cells
          for (let c = 0; c < cols && r + c < cells.length; c++) {
            const cell = cells[r + c];
            const cx = x + c * (cw + gap);
            const cy = docY + totalH;
            const csy = cy - scrollY;
            let ch = 12;
            const kickerCol = cell.accent === 'amb' ? pal.amber : (cell.accent === 'cyan' ? pal.cyan : pal.emerald);
            if (cell.kicker) {
              const kl = wrapRichRuns([{ t: 'bold', v: cell.kicker.toUpperCase() }], cw - 16, gl.fontBank, 9.8, FONT_MONO_BOLD, FONT_MONO_BOLD);
              ch += drawWrappedRichLines(gl, kl, cx + 10, csy + ch, pal, kickerCol, null, null) + 2;
            }
            if (cell.title) {
              const tl = wrapRichRuns([{ t: 'bold', v: cell.title }], cw - 16, gl.fontBank, 14.5, FONT_SANS_BOLD, FONT_SANS_BOLD);
              ch += drawWrappedRichLines(gl, tl, cx + 10, csy + ch, pal, pal.ink, null, null) + 4;
            }
            if (cell.runs) {
              const bl = wrapRichRuns(cell.runs, cw - 16, gl.fontBank, 13, FONT_SANS, FONT_SANS_BOLD);
              ch += drawWrappedRichLines(gl, bl, cx + 10, csy + ch, pal, pal.muted, (z) => this.shell.registerHit(z), this.shell.onNavigate) + 6;
            }
            if (cell.spec) {
              gl.pushText(cell.spec, cx + 10, csy + ch + 10, 10, FONT_MONO, pal.cyan);
              ch += 18;
            }
            gl.pushBox(cx, csy, cw, 1, pal.hairline);
            if (c > 0) gl.pushBox(cx - gap * 0.5, csy + 4, 1, Math.max(40, ch), pal.hairline);
            rowH = Math.max(rowH, ch + 10);
          }
          totalH += rowH + 8;
        }
        return totalH + 8;
      }

      case 'actions': {
        let cx = x;
        let cy = sy + 4;
        const rowH = 34;
        for (const a of (blk.items || [])) {
          const lbl = (a.label || '').toUpperCase();
          const bw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 11.2, 0.7) + 6;
          if (cx > x && cx + bw > x + w) {
            cx = x;
            cy += rowH;
          }
          const isSec = !!a.secondary;
          const isAct = !!a.active;
          const textCol = isAct ? pal.emerald : (isSec ? pal.muted : pal.ink);
          const lineCol = isAct ? pal.emerald : (isSec ? pal.hairline : pal.cyan);
          gl.pushText(lbl, cx + 2, cy + 18, 11.2, FONT_MONO_BOLD, textCol, { letterSpacing: 0.7 });
          gl.pushBox(cx, cy + 24, bw, isSec ? 1 : 1.5, lineCol);
          this.shell.registerHit({
            id: a.id || undefined,
            x: cx - 2, y: cy, w: bw + 4, h: 28,
            cursor: 'pointer',
            href: a.href,
            onClick: (ev) => {
              if (a.onClick) a.onClick(ev);
              else if (a.href) this.shell.onNavigate(a.href, ev);
            },
          });
          cx += bw + 18;
        }
        return (cy - sy) + rowH + 6;
      }

      case 'metrics': {
        const items = blk.items || [];
        const cols = (isMob || w < 760) ? 2 : Math.min(4, items.length);
        const cw = w / cols;
        gl.pushBox(x, sy, w, 1, pal.hairline);
        const rows = Math.ceil(items.length / cols);
        for (let i = 0; i < items.length; i++) {
          const it = items[i];
          const col = i % cols;
          const row = Math.floor(i / cols);
          const mx = x + col * cw;
          const my = sy + 14 + row * 64;
          if (it.parts && it.parts.length) {
            let px = mx + 4;
            for (const pt of it.parts) {
              const pc = pt.c === 'cyan' ? pal.cyan : (pt.c === 'em' ? pal.emerald : (pt.c === 'amb' ? pal.amber : pal.ink));
              const sz = pt.sm ? 13 : (isMob ? 18 : 22);
              const fid = pt.sm ? FONT_MONO_BOLD : FONT_DISPLAY;
              px += gl.pushText(pt.v, px, my + 24, sz, fid, pc) + 4;
            }
          } else {
            const vCol = it.accent === 'em' ? pal.emerald : (it.accent === 'amb' ? pal.amber : pal.ink);
            const valW = gl.pushText(String(it.value || ''), mx + 4, my + 24, isMob ? 18 : 22, FONT_DISPLAY, vCol);
            if (it.unit) {
              gl.pushText(it.unit, mx + 4 + valW + 5, my + 23, 13, FONT_MONO_BOLD, pal.cyan);
            }
          }
          gl.pushText(String(it.label || '').toUpperCase(), mx + 4, my + 44, 9.8, FONT_MONO, pal.muted, { letterSpacing: 0.45 });
        }
        return rows * 64 + 18;
      }

      case 'tabs': {
        const tid = blk.tabId;
        const activeVal = this.tabStates.get(tid) ?? (blk.items?.[0]?.value);
        let cx = x;
        let cy = sy + 2;
        const rowH = 34;
        for (const it of (blk.items || [])) {
          const lbl = (it.label || '').toUpperCase();
          const bw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10.6, 0.4) + 14;
          if (cx > x && cx + bw > x + w) {
            cx = x;
            cy += rowH;
          }
          const isAct = it.value === activeVal;
          gl.pushText(lbl, cx + 6, cy + 19, 10.6, FONT_MONO_BOLD, isAct ? pal.cyan : pal.muted, { letterSpacing: 0.4 });
          if (isAct) gl.pushBox(cx, cy + 27, bw, 2, pal.cyan);
          this.shell.registerHit({
            id: it.id || `tab-${tid}-${it.value}`,
            x: cx, y: cy, w: bw, h: 30, cursor: 'pointer',
            onClick: () => {
              this.tabStates.set(tid, it.value);
              if (blk.onChange) blk.onChange(it.value);
            },
          });
          cx += bw + 10;
        }
        const totalH = (cy - sy) + 32;
        gl.pushBox(x, sy + totalH - 2, w, 1, pal.hairline);
        return totalH + 10;
      }

      case 'input': {
        const iid = blk.inputId;
        const val = this.inputValues.get(iid) || '';
        const isFoc = this.shell.focusedInput && this.shell.focusedInput.id === iid;
        const iw = Math.min(w, blk.width || 440);
        const ih = 36;
        gl.pushBox(x, sy, iw, ih, pal.codeBg, {
          radius: 4, borderW: isFoc ? 1.4 : 1, border: isFoc ? pal.cyan : pal.hairline,
        });
        const shown = val || blk.placeholder || '';
        gl.pushClip(x + 8, sy, iw - 16, ih);
        gl.pushText(shown, x + 12, sy + 23, 12, FONT_MONO, val ? pal.ink : pal.dim);
        if (isFoc && Math.floor(timeSec * 2.2) % 2 === 0) {
          const cw = gl.fontBank.measureWidth(val, FONT_MONO, 12);
          gl.pushBox(x + 12 + cw + 1, sy + 8, 2, 19, pal.cyan);
        }
        gl.popClip();
        this.shell.registerHit({
          id: iid, kind: 'input', x, y: sy, w: iw, h: ih, cursor: 'text',
          inputSpec: {
            id: iid,
            getValue: () => this.inputValues.get(iid) || '',
            setValue: (v) => {
              this.inputValues.set(iid, v);
              if (blk.onChange) blk.onChange(v);
            },
            onSubmit: () => { if (blk.onSubmit) blk.onSubmit(this.inputValues.get(iid) || ''); },
          },
        });
        return ih + 12;
      }

      case 'code': {
        const codeText = String(blk.code || '');
        const rawLines = codeText.split('\n');
        const fsz = isMob ? 11.2 : 12.2;
        const lh = fsz * 1.52;
        const maxH = blk.maxHeight || 9999;
        const innerH = rawLines.length * lh + 24;
        const boxH = Math.min(maxH, innerH);
        gl.pushBox(x, sy, w, boxH, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });

        if (blk.copyable) {
          const cw = 92;
          const cx = x + w - cw - 10;
          const cy = sy + 8;
          gl.pushBox(cx, cy, cw, 24, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.12], {
            radius: 3, borderW: 1, border: [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.45],
          });
          gl.pushText('COPY SNIPPET', cx + 10, cy + 16, 9.6, FONT_MONO_BOLD, pal.cyan);
          this.shell.registerHit({
            id: blk.copyId || 'copyCodeBtn', x: cx, y: cy, w: cw, h: 24, cursor: 'pointer',
            onClick: () => this.shell.copyText(codeText),
          });
        }

        gl.pushClip(x + 12, sy + 6, w - 24, boxH - 12);
        let ly = sy + 18;
        for (let i = 0; i < rawLines.length; i++) {
          if (ly > sy + boxH) break;
          const ln = rawLines[i];
          const isComment = ln.trim().startsWith('#') || ln.trim().startsWith('//') || ln.trim().startsWith('--');
          gl.pushText(ln, x + 14, ly + fsz * 0.75, fsz, FONT_MONO, isComment ? pal.emerald : pal.ink);
          ly += lh;
        }
        gl.popClip();
        return boxH + 14;
      }

      case 'mathBlock': {
        const ast = parseLatex(blk.latex || '');
        const fsz = isMob ? 14 : 17;
        const ml = layoutMathNodes(ast, gl.fontBank, fsz, true);
        const boxH = Math.max(46, ml.height + 26);
        gl.pushBox(x, sy, w, boxH, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
        const mx = x + Math.max(14, (w - ml.width) * 0.5);
        const my = sy + 13 + ml.ascent;
        gl.pushClip(x + 4, sy, w - 8, boxH);
        drawLaidOutMath(gl, ml, mx, my, pal.ink);
        gl.popClip();
        return boxH + 14;
      }

      case 'details': {
        const did = blk.detailsId || blk.summary;
        const open = !!this.detailsOpen.get(did);
        const hdrH = 38;
        gl.pushBox(x, sy, w, hdrH, [pal.amber[0], pal.amber[1], pal.amber[2], 0.08], {
          radius: 3, borderW: 1, border: [pal.amber[0], pal.amber[1], pal.amber[2], 0.42],
        });
        gl.pushText(open ? '▼' : '▶', x + 12, sy + 24, 11, FONT_SANS_BOLD, pal.amber);
        gl.pushText(blk.summary || 'Details', x + 28, sy + 23, 12.2, FONT_MONO_BOLD, pal.amber);
        this.shell.registerHit({
          id: `details-${did}`, x, y: sy, w, h: hdrH, cursor: 'pointer',
          onClick: () => { this.detailsOpen.set(did, !open); },
        });
        if (!open) return hdrH + 12;

        const runs = Array.isArray(blk.runs) ? blk.runs : [{ t: 'text', v: blk.text || '' }];
        const lines = wrapRichRuns(runs, w - 28, gl.fontBank, 13.2, FONT_SANS, FONT_SANS_BOLD);
        const bh = lines.reduce((s, l) => s + l.height, 0) + 22;
        gl.pushBox(x, sy + hdrH, w, bh, pal.codeBg, {
          borderW: 1, border: [pal.amber[0], pal.amber[1], pal.amber[2], 0.30],
        });
        drawWrappedRichLines(gl, lines, x + 14, sy + hdrH + 10, pal, pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate);
        return hdrH + bh + 14;
      }

      case 'table': {
        const cols = blk.headers || [];
        let rows = blk.rows || [];
        if (blk.filterInputId) {
          const q = (this.inputValues.get(blk.filterInputId) || '').trim().toLowerCase();
          if (q) {
            rows = rows.filter((r) => {
              const txt = r.cells.map((c) => typeof c === 'string' ? c : c.map((x) => x.v || '').join('')).join(' ').toLowerCase();
              return txt.includes(q);
            });
          }
        }
        const weights = blk.colWeights || cols.map(() => 1 / Math.max(1, cols.length));
        const colWidths = weights.map((wt) => Math.max(56, wt * w));
        const hdrH = 34;

        // Header row
        gl.pushBox(x, sy, w, hdrH, pal.bgElev, { borderW: 1, flags: 1, border: pal.hairBright });
        let cx = x;
        cols.forEach((hText, ci) => {
          gl.pushText(hText.toUpperCase(), cx + 8, sy + 21, 10.2, FONT_MONO_BOLD, pal.muted, { letterSpacing: 0.4 });
          cx += colWidths[ci];
        });

        const maxVisibleRows = blk.maxRows || 40;
        const shownRows = rows.slice(0, maxVisibleRows);
        let ry = sy + hdrH;

        for (let ri = 0; ri < shownRows.length; ri++) {
          const row = shownRows[ri];
          const cellWrapped = row.cells.map((c, ci) => {
            const runs = typeof c === 'string' ? [{ t: ci === 0 ? 'cyan' : 'text', v: c }] : c;
            return wrapRichRuns(runs, Math.max(44, colWidths[ci] - 14), gl.fontBank, 12.0, ci === 0 ? FONT_MONO : FONT_SANS, FONT_SANS_BOLD);
          });
          const rowH = Math.max(34, Math.max(...cellWrapped.map((wl) => wl.reduce((s, l) => s + l.height, 0))) + 14);
          const isSel = blk.selectedIdx !== undefined && blk.selectedIdx === ri;
          const rowBg = isSel ? pal.rowSel : (ri % 2 === 1 ? pal.rowAlt : [0, 0, 0, 0]);
          if (ry + rowH >= TOPBAR_H - 10 && ry <= gl.cssH + 10) {
            gl.pushBox(x, ry, w, rowH, rowBg, { borderW: 1, flags: 1, border: pal.hairline });
            let rcx = x;
            cellWrapped.forEach((wl, ci) => {
              drawWrappedRichLines(gl, wl, rcx + 8, ry + 6, pal, pal.ink, (z) => this.shell.registerHit(z), this.shell.onNavigate);
              rcx += colWidths[ci];
            });
            if (row.onClick || blk.onRowClick) {
              const rIdx = ri;
              this.shell.registerHit({
                id: row.id || undefined, x, y: ry, w, h: rowH, cursor: 'pointer',
                onClick: (ev) => {
                  if (row.onClick) row.onClick(ev);
                  else if (blk.onRowClick) blk.onRowClick(rIdx, row);
                },
              });
            }
          }
          ry += rowH;
        }
        if (rows.length > maxVisibleRows) {
          gl.pushText(`Showing ${maxVisibleRows} of ${rows.length} rows — type in filter above to narrow results`, x + 8, ry + 18, 11, FONT_MONO, pal.muted);
          ry += 26;
        }
        return (ry - sy) + 14;
      }

      case 'splatFigure': {
        const fh = blk.height || Math.min(340, Math.round(w * 0.56));
        const plateUrl = blk.plateUrl;
        gl.drawSplatPlate2D(plateUrl, x, sy, w, fh);
        let extra = 0;
        if (blk.caption) {
          const cl = wrapRichRuns([{ t: 'muted', v: blk.caption }], w, gl.fontBank, 11.5, FONT_MONO, FONT_MONO_BOLD);
          extra = drawWrappedRichLines(gl, cl, x, sy + fh + 6, pal, pal.muted, null, null);
        }
        return fh + extra + 16;
      }

      case 'svgFigure': {
        const fh = blk.height || Math.min(380, Math.round(w * 0.52));
        gl.pushBox(x, sy, w, fh, [0.02, 0.04, 0.08, 0.92], { radius: 4, borderW: 1, border: pal.hairline });
        const svgJson = this.ensureSvg(blk.svgUrl);
        if (svgJson) {
          drawVectorSvgFigure(gl, svgJson, x + 8, sy + 8, w - 16, fh - 16);
        } else {
          gl.pushText('Loading pure-vector SVG plate...', x + 16, sy + 28, 12, FONT_MONO, pal.cyan);
        }
        let extra = 0;
        if (blk.caption) {
          const cl = wrapRichRuns([{ t: 'muted', v: blk.caption }], w, gl.fontBank, 11.5, FONT_MONO, FONT_MONO_BOLD);
          extra = drawWrappedRichLines(gl, cl, x, sy + fh + 6, pal, pal.muted, null, null);
        }
        return fh + extra + 18;
      }

      case 'custom': {
        const ch = typeof blk.height === 'function' ? blk.height(w, isMob) : (blk.height || 300);
        const fn = this.customRenderers.get(blk.widgetId);
        if (fn && sy + ch >= TOPBAR_H - 40 && sy <= gl.cssH + 40) {
          fn(gl, x, sy, w, ch, timeSec, pal);
        }
        return ch + (blk.marginBottom ?? 16);
      }

      default:
        return 0;
    }
  }
}
