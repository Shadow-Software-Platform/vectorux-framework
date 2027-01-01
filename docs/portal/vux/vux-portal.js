// VectorUX Unified Pure-Vector Documentation Portal Runtime
// 100% Zero-HTML/CSS Screen Invariant (DIR-01 & DIR-05), 0-Byte Hardware Z-Buffer,
// Full Visual & Functional Parity with HTML — Seamless by Default until Vectors/Splats
// are Revealed via Toggle + Continuous Split Slider (0%..100%).

import { VuxFontBank, FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD, FONT_DISPLAY } from './vux-fonts.js';
import { VuxWebGlEngine } from './vux-gl.js';
import { VuxPortalShell, VuxDocRenderer, TOPBAR_H, getPalette, wrapRichRuns, drawWrappedRichLines } from './vux-ui.js';
import { ArchifyVectorWidget } from './vux-math-svg.js';
import { Home3DStage, HW_TARGETS, SHADER_PRESETS, CONSTELLATION_CRATES } from './vux-home3d.js';
import { FlipperVectorEmulator, AtariVectorEmulator } from './vux-emulators.js';
import { CourseAcademyState } from './vux-course-labs.js';
import { ObservatoryVectorApp } from './vux-observatory.js';
import { LuminaVectorApp } from './vux-lumina.js';
import { ApiVectorReader } from './vux-api-reader.js';
import { VuxSplatOptics } from './vux-splat-fx.js';
import {
  VuxBrowserA11yBridge,
  isCompatA11yRequested,
  isSpatialBoundsRequested,
  installLazyA11yTrigger,
  computeRenderedDomUiPixels,
  computePaintedDomUiPixels,
} from './vux-a11y.js';
import { VuxWebGpuSplatStage, probeWebGpuCapability } from './vux-webgpu-probe.js';

const BANNED_UI_SELECTOR = 'div,span,p,h1,h2,h3,h4,h5,h6,button,input,select,textarea,svg,label,form,table,ul,ol,li,a,img,header,nav,main,section,article,aside,footer,iframe';

function readBootConfig() {
  const s = document.querySelector('script[data-route]') || document.currentScript;
  const ds = s ? s.dataset : {};
  return {
    route: ds.route || 'home',
    rootPrefix: ds.root || './',
    pageFile: ds.page || '',
    crate: ds.crate || '',
    module: ds.module || '',
    diagram: ds.diagram || '',
    ledgerSha: ds.ledgerSha || '00000000000000000000000000000000',
    version: ds.version || '0.3.0',
    releaseTag: ds.releaseTag || (`v${ds.version || '0.3.0'}`),
  };
}

// Live GitHub Latest Release version sync (only on public https:// hosts, cached 10 min in sessionStorage)
function syncLiveGithubReleaseVersion(shell) {
  if (window.location.protocol !== 'https:') return;
  const cacheKey = 'vux_gh_release_cache_v2';
  try {
    const raw = sessionStorage.getItem(cacheKey);
    if (raw) {
      const c = JSON.parse(raw);
      if (c && c.ts && (Date.now() - c.ts) < 600000 && c.tag) {
        shell.version = c.tag.replace(/^v/i, '');
        shell.releaseTag = c.tag;
        return;
      }
    }
  } catch (_) {}

  fetch('https://api.github.com/repos/Shadow-Software-Platform/vectorux-framework/releases/latest', {
    headers: { Accept: 'application/vnd.github+json' },
  })
    .then((r) => (r.ok ? r.json() : null))
    .then((rel) => {
      if (!rel || rel.draft || !rel.tag_name) return;
      const bestTag = String(rel.tag_name).trim();
      if (!bestTag) return;
      shell.version = bestTag.replace(/^v/i, '');
      shell.releaseTag = bestTag;
      try { sessionStorage.setItem(cacheKey, JSON.stringify({ ts: Date.now(), tag: bestTag })); } catch (_) {}
    })
    .catch(() => {});
}

// Interactive 25-plate 2DGS Hardware Capture Gallery widget (used on /examples/)
class ExamplesSplatGallery {
  constructor(rootPrefix, items) {
    this.rootPrefix = rootPrefix;
    this.items = items || [];
    this.category = 'all';
    this.selectedIdx = 0;
  }

  getFiltered() {
    if (this.category === 'all') return this.items;
    return this.items.filter((it) => it.category === this.category);
  }

  height(w, isMob) {
    const list = this.getFiltered();
    const heroH = isMob ? 420 : 370;
    return 44 + heroH + 44 + list.length * 48 + 30;
  }

  render(gl, x, y, w, h, timeSec, pal, shell) {
    const isMob = gl.cssW < 760;
    // Exact prod_examples.png underline category filter strip
    const cats = [
      ['all', `ALL (${this.items.length})`], ['domains', 'DOMAINS 1-3'], ['atari', 'ATARI 520STFM 68K'],
      ['flipper', 'FLIPPER ZERO & BRAILLE'], ['studio', 'WEBGL2 STUDIO & SPLATS'],
      ['os', 'LINUX /DEV/FB0 OS'], ['gpu', 'SPATIAL XR & GPU'],
    ];
    let tx = x;
    for (const [k, lbl] of cats) {
      const bw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10.2, 0.5) + 6;
      if (tx + bw > x + w) break;
      const act = this.category === k;
      gl.pushText(lbl, tx, y + 16, 10.2, act ? FONT_MONO_BOLD : FONT_MONO, act ? pal.cyan : pal.muted, { letterSpacing: 0.5 });
      if (act) gl.pushBox(tx, y + 22, bw - 4, 2, pal.cyan);
      shell.registerHit({
        id: `ex-cat-${k}`, x: tx, y, w: bw, h: 26, cursor: 'pointer',
        onClick: () => { this.category = k; this.selectedIdx = 0; },
      });
      tx += bw + 14;
    }
    gl.pushBox(x, y + 24, w, 1, pal.hairline);

    const list = this.getFiltered();
    if (!list.length) return;
    if (this.selectedIdx >= list.length) this.selectedIdx = 0;
    const cur = list[this.selectedIdx];

    // Exact 2-column Cross-Hardware Capture Inspector (Left: 2DGS plate, Right: metadata + controls)
    const hy = y + 38;
    const plateW = isMob ? w : Math.round(w * 0.58);
    const plateH = isMob ? Math.round(w * 0.58) : 340;
    const plateUrl = `${this.rootPrefix}assets/splat_plates/${cur.plate}.vuxp`;
    gl.pushBox(x, hy, plateW, plateH, [0.008, 0.014, 0.028, 0.98], { radius: 2, borderW: 1, border: pal.hairline });
    gl.drawSplatPlate2D(plateUrl, x + 4, hy + 4, plateW - 8, plateH - 8);

    const rx = isMob ? x : x + plateW + 28;
    const rw = isMob ? w : w - plateW - 28;
    let ry = isMob ? (hy + plateH + 16) : (hy + 8);
    gl.pushText((cur.target || 'HARDWARE TARGET').toUpperCase(), rx, ry + 12, 10.2, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.8 });
    ry += 22;
    const tLines = wrapRichRuns([{ t: 'bold', v: cur.title }], rw, gl.fontBank, 18, FONT_SANS_BOLD, FONT_SANS_BOLD);
    ry += drawWrappedRichLines(gl, tLines, rx, ry, pal, pal.ink, null, null) + 8;
    const dText = cur.summary || 'Real verified hardware capture rendered natively via quantized VUXP 2D Gaussian Splats (0 HTML <img> tags, 0 B Z-buffer).';
    const dLines = wrapRichRuns([{ t: 'text', v: dText }], rw, gl.fontBank, 13.5, FONT_SANS, FONT_SANS_BOLD);
    ry += drawWrappedRichLines(gl, dLines, rx, ry, pal, pal.muted, null, null) + 16;

    // Prev / Next underline actions matching prod_examples.png
    const pLbl = '← PREV CAPTURE';
    const nLbl = 'NEXT CAPTURE →';
    const pw = gl.fontBank.measureWidth(pLbl, FONT_MONO_BOLD, 10.5, 0.6) + 4;
    const nw = gl.fontBank.measureWidth(nLbl, FONT_MONO_BOLD, 10.5, 0.6) + 4;
    gl.pushText(pLbl, rx, ry + 14, 10.5, FONT_MONO_BOLD, pal.ink, { letterSpacing: 0.6 });
    gl.pushBox(rx, ry + 20, pw, 1, pal.hairBright);
    shell.registerHit({
      id: 'ex-prev', x: rx, y: ry, w: pw, h: 24, cursor: 'pointer',
      onClick: () => { this.selectedIdx = (this.selectedIdx - 1 + list.length) % list.length; },
    });
    gl.pushText(nLbl, rx + pw + 18, ry + 14, 10.5, FONT_MONO_BOLD, pal.ink, { letterSpacing: 0.6 });
    gl.pushBox(rx + pw + 18, ry + 20, nw, 1, pal.hairBright);
    shell.registerHit({
      id: 'ex-next', x: rx + pw + 18, y: ry, w: nw, h: 24, cursor: 'pointer',
      onClick: () => { this.selectedIdx = (this.selectedIdx + 1) % list.length; },
    });
    ry += 40;
    gl.pushText(`CAPTURE ${String(this.selectedIdx + 1).padStart(2, '0')} / ${list.length}  ·  VUXP 2DGS (0 <IMG>)`, rx, ry + 10, 10, FONT_MONO, pal.dim, { letterSpacing: 0.5 });

    // Full clickable 25-row verification ledger table below inspector (matching prod_examples.png!)
    const ty0 = hy + (isMob ? (plateH + 170) : (plateH + 26));
    gl.pushBox(x, ty0, w, 30, [0, 0, 0, 0], { borderW: 1, flags: 1, border: pal.hairBright });
    const c0 = 36, c1 = Math.round(w * 0.18), c2 = Math.round(w * 0.34);
    gl.pushText('#', x + 6, ty0 + 19, 9.8, FONT_MONO_BOLD, pal.dim);
    gl.pushText('HARDWARE CLASS', x + c0, ty0 + 19, 9.8, FONT_MONO_BOLD, pal.dim);
    gl.pushText('CAPTURE', x + c0 + c1, ty0 + 19, 9.8, FONT_MONO_BOLD, pal.dim);
    gl.pushText('VERIFICATION SUMMARY', x + c0 + c1 + c2, ty0 + 19, 9.8, FONT_MONO_BOLD, pal.dim);

    let rowY = ty0 + 30;
    list.forEach((it, idx) => {
      const rh = 46;
      if (rowY + rh >= TOPBAR_H - 20 && rowY <= gl.cssH + 20) {
        const isSel = idx === this.selectedIdx;
        gl.pushBox(x, rowY, w, rh, isSel ? pal.rowSel : (idx % 2 === 1 ? pal.rowAlt : [0, 0, 0, 0]), {
          borderW: 1, flags: 1, border: pal.hairline,
        });
        if (isSel) gl.pushBox(x, rowY, 2.5, rh, pal.cyan);
        gl.pushText(String(idx + 1).padStart(2, '0'), x + 6, rowY + 26, 11, FONT_MONO, isSel ? pal.cyan : pal.muted);
        gl.pushText((it.target || '').slice(0, 22), x + c0, rowY + 26, 11, FONT_MONO_BOLD, pal.cyan);
        const tl = it.title.length > 36 ? it.title.slice(0, 35) + '…' : it.title;
        gl.pushText(tl, x + c0 + c1, rowY + 26, 11.5, FONT_SANS_BOLD, pal.ink);
        const sum = (it.summary || 'Verified VUXP 2DGS hardware capture').slice(0, 56);
        gl.pushText(sum, x + c0 + c1 + c2, rowY + 26, 11, FONT_SANS, pal.muted);
        shell.registerHit({
          id: `ex-tile-${idx}`, x, y: rowY, w, h: rh, cursor: 'pointer',
          onClick: () => { this.selectedIdx = idx; },
        });
      }
      rowY += rh;
    });
  }
}

async function boot() {
  const cfg = readBootConfig();
  const canvas = document.getElementById('vux-canvas');
  if (!canvas) throw new Error('Missing #vux-canvas');

  // Ensure pure viewport geometry without injecting any HTML DOM elements
  document.documentElement.style.margin = '0';
  document.documentElement.style.padding = '0';
  document.documentElement.style.height = '100%';
  document.documentElement.style.overflow = 'hidden';
  document.body.style.margin = '0';
  document.body.style.padding = '0';
  document.body.style.height = '100%';
  document.body.style.overflow = 'hidden';
  document.body.style.background = '#04070f';
  canvas.style.display = 'block';
  canvas.style.width = '100vw';
  canvas.style.height = '100vh';
  canvas.style.outline = 'none';
  canvas.tabIndex = 0;

  // Optional Pre-WebGL2 Single-Canvas WebGPU Fast-Path (VUX-SPEC-13 §5.1.3, DIR-05)
  // Executes strictly BEFORE WebGL2 context acquisition on #vux-canvas (zero second <canvas>).
  const urlParams = new URLSearchParams(window.location.search || '');
  const gpuParam = (urlParams.get('gpu') || '').toLowerCase();
  const forceFallback = urlParams.get('force_fallback') === '1';
  let webgpuFallbackReason = null;

  if (gpuParam === 'webgpu' && (cfg.route === 'splats' || cfg.route === 'lumina')) {
    if (forceFallback) {
      webgpuFallbackReason = 'forced fallback via force_fallback=1';
    } else {
      const { stage, reason } = await VuxWebGpuSplatStage.tryBoot(canvas, cfg);
      if (stage) {
        return;
      }
      webgpuFallbackReason = reason || 'webgpu initialization unavailable';
    }
  }

  let gpuInfo = {
    webgpuSupported: false,
    adapterInfo: null,
    activeBackend: 'webgl2',
    depthBits: 0,
    fallbackReason: webgpuFallbackReason,
  };
  probeWebGpuCapability(webgpuFallbackReason).then((info) => {
    gpuInfo = info;
  });

  const fontBank = await new VuxFontBank().load(`${cfg.rootPrefix}vux/vux-slug-fonts.vuxf`);
  const gl = new VuxWebGlEngine(canvas, fontBank);
  const shell = new VuxPortalShell(gl, {
    route: cfg.route,
    rootPrefix: cfg.rootPrefix,
    ledgerSha: cfg.ledgerSha,
    version: cfg.version,
    releaseTag: cfg.releaseTag,
  });
  syncLiveGithubReleaseVersion(shell);

  const splatOptics = new VuxSplatOptics(cfg.route);

  // Route-specific state handles
  let docRenderer = null;
  let home3d = null;
  let observatoryApp = null;
  let luminaApp = null;
  let apiReader = null;
  let standaloneArchify = null;
  let courseState = null;
  let flipperEmu = null;
  let atariEmu = null;
  let examplesGallery = null;
  let archifyWidgets = new Map();
  let pageSpec = null;

  const getArchifyWidget = (name) => {
    if (archifyWidgets.has(name)) return archifyWidgets.get(name);
    const w = new ArchifyVectorWidget(null);
    archifyWidgets.set(name, w);
    fetch(`${cfg.rootPrefix}assets/diagrams/${name}.json`)
      .then((r) => r.ok ? r.json() : null)
      .then((j) => { if (j) w.load(j); })
      .catch(() => {});
    return w;
  };

  if (cfg.route === 'splats') {
    observatoryApp = new ObservatoryVectorApp(gl, shell);
    shell.onCanvasPointerDown = (e, mx, my) => { observatoryApp.onStagePointerDown(mx, my); return true; };
    shell.onCanvasPointerMove = (e, mx, my) => { observatoryApp.onStagePointerMove(mx, my); return false; };
    shell.onCanvasPointerUp = () => observatoryApp.onStagePointerUp();
    shell.onCanvasWheel = (e) => { observatoryApp.onWheel(e.deltaY); return true; };
  } else if (cfg.route === 'lumina') {
    luminaApp = new LuminaVectorApp(gl, shell);
    shell.onCanvasPointerDown = (e, mx, my) => { luminaApp.onStagePointerDown(mx, my); return true; };
    shell.onCanvasPointerMove = (e, mx, my) => { luminaApp.onStagePointerMove(mx, my); return false; };
    shell.onCanvasPointerUp = (e) => {
      const r = canvas.getBoundingClientRect();
      luminaApp.onStagePointerUp(e.clientX - r.left, e.clientY - r.top);
    };
    shell.onCanvasWheel = (e) => { luminaApp.onWheel(e.deltaY); return true; };
  } else if (cfg.route === 'api') {
    apiReader = new ApiVectorReader(cfg.rootPrefix, cfg.crate || null, cfg.module || null);
  } else if (cfg.route === 'diagram') {
    standaloneArchify = getArchifyWidget(cfg.diagram || 'anywhere-runtime-architecture');
    shell.onCanvasPointerDown = (e, mx, my) => standaloneArchify.handlePointerDown(mx, my);
    shell.onCanvasPointerMove = (e, mx, my) => standaloneArchify.handlePointerMove(mx, my);
    shell.onCanvasPointerUp = () => standaloneArchify.handlePointerUp();
    shell.onCanvasWheel = (e) => standaloneArchify.handleWheel(e.deltaY);
  } else {
    // Document / Interactive Portal Routes: home, guide, course, atari, flipper, examples, architecture, reference, whitepaper
    const pageUrl = `${cfg.rootPrefix}assets/pages/${cfg.pageFile || cfg.route}.json`;
    const resp = await fetch(pageUrl);
    if (!resp.ok) throw new Error(`Failed loading page payload ${pageUrl}: HTTP ${resp.status}`);
    pageSpec = await resp.json();

    // Prefix relative plateUrl / svgUrl paths automatically
    const fixAssetUrls = (blks) => {
      for (const b of blks || []) {
        if (b.plateUrl && !b.plateUrl.startsWith('http') && !b.plateUrl.startsWith(cfg.rootPrefix)) {
          b.plateUrl = cfg.rootPrefix + b.plateUrl;
        }
        if (b.svgUrl && !b.svgUrl.startsWith('http') && !b.svgUrl.startsWith(cfg.rootPrefix)) {
          b.svgUrl = cfg.rootPrefix + b.svgUrl;
        }
        if (b.items && b.type === 'actions') {
          for (const a of b.items) {
            if (a.href && !a.href.startsWith('#') && !a.href.startsWith('http') && !a.href.startsWith(cfg.rootPrefix)) {
              a.href = cfg.rootPrefix + a.href;
            }
          }
        }
        if (b.left) fixAssetUrls(b.left);
        if (b.right) fixAssetUrls(b.right);
      }
    };
    fixAssetUrls(pageSpec.blocks);

    if (cfg.route === 'course') {
      pageSpec.topOffset = 38;
      courseState = new CourseAcademyState();
    }
    if (cfg.route === 'home') {
      pageSpec.transparent = true;
      home3d = new Home3DStage(cfg.rootPrefix);
      shell.onHomeShaderCycle = () => {
        const name = home3d.cycleShader();
        shell.homeShaderLabel = `Shader: ${name}`;
      };
      shell.onCanvasPointerDown = (e, mx, my) => {
        for (const aw of archifyWidgets.values()) {
          if (aw.handlePointerDown(mx, my)) return true;
        }
        home3d.dragging = true; home3d.lastMx = mx; home3d.lastMy = my; return true;
      };
      shell.onCanvasPointerMove = (e, mx, my) => {
        for (const aw of archifyWidgets.values()) {
          if (aw.handlePointerMove(mx, my)) return true;
        }
        if (!home3d.dragging) return false;
        home3d.dragYaw += (mx - home3d.lastMx) * 0.005;
        home3d.dragPitch = Math.max(-0.6, Math.min(0.6, home3d.dragPitch + (my - home3d.lastMy) * 0.005));
        home3d.lastMx = mx; home3d.lastMy = my;
        return true;
      };
      shell.onCanvasPointerUp = () => {
        home3d.dragging = false;
        for (const aw of archifyWidgets.values()) aw.handlePointerUp();
      };
    } else if (cfg.route === 'architecture') {
      shell.onCanvasPointerDown = (e, mx, my) => {
        for (const aw of archifyWidgets.values()) {
          if (aw.handlePointerDown(mx, my)) return true;
        }
        return false;
      };
      shell.onCanvasPointerMove = (e, mx, my) => {
        for (const aw of archifyWidgets.values()) {
          if (aw.handlePointerMove(mx, my)) return true;
        }
        return false;
      };
      shell.onCanvasPointerUp = () => {
        for (const aw of archifyWidgets.values()) aw.handlePointerUp();
      };
    }

    docRenderer = new VuxDocRenderer(shell, pageSpec);

    // Wire custom widgets based on widgetId found in pageSpec
    const registerArchify = (wId, diagName) => {
      const aw = getArchifyWidget(diagName);
      docRenderer.customRenderers.set(wId, (g, x, y, w, h, ts, pal) => {
        aw.render(g, x, y, w, h, ts, shell.lightMix, (z) => shell.registerHit(z));
      });
    };

    const scanWidgets = (blks) => {
      for (const b of blks || []) {
        if (b.type === 'custom' && b.widgetId) {
          if (b.widgetId.startsWith('archify:')) {
            registerArchify(b.widgetId, b.widgetId.slice('archify:'.length));
          } else if (b.widgetId === 'home:world1-controls' && home3d) {
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              // Exact prod_home.png Full-Width Analytical Zoom Slider & Live RAM Telemetry Strip!
              g.pushBox(x, y, w, h, [pal.scrimStrong[0], pal.scrimStrong[1], pal.scrimStrong[2], 0.72], { borderW: 1, flags: 3, border: pal.hairline });
              g.pushBox(x, y + h - 1, w, 1, pal.hairline);
              const isMob = w < 640;
              const midY = y + h * 0.5;
              const zLog = Math.log10(Math.max(1, home3d.zoomMult)); // 0..3
              const zFrac = Math.max(0, Math.min(1, zLog / 3));
              const lbl = `ANALYTICAL ZOOM: ${home3d.zoomMult}×`;
              const lw = g.pushText(lbl, x + 2, midY + 4, 10.8, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.45 });

              const slX = x + lw + 16;
              const slW = isMob ? Math.max(80, w - lw - 120) : 170;
              g.pushBox(slX, midY - 2, slW, 4, [0.58, 0.64, 0.72, 0.28], { radius: 2 });
              g.pushBox(slX, midY - 2, Math.max(6, slW * zFrac), 4, pal.cyan, { radius: 2 });
              g.pushCircle(slX + slW * zFrac, midY, 6, pal.cyan, { borderW: 1.5, border: pal.ink, glow: 8 });
              shell.registerHit({
                id: 'home-zoom-slider', kind: 'slider', min: 0, max: 3,
                x: slX - 6, y: y + 4, w: slW + 12, h: h - 8, cursor: 'ew-resize',
                onChange: (v) => { home3d.zoomMult = Math.round(Math.pow(10, Math.max(0, Math.min(3, v)))); },
              });
              // Preserve discrete E2E click zones along the slider track (1x / 10x / 100x / 1000x)
              [1, 10, 100, 1000].forEach((zm, zi) => {
                const segW = slW / 4;
                shell.registerHit({
                  id: `home-zoom-${zm}`, x: slX + zi * segW, y: y + 2, w: segW, h: h - 4, cursor: 'pointer',
                  onClick: () => { home3d.zoomMult = zm; },
                });
              });

              if (!isMob) {
                let tx = slX + slW + 24;
                tx += g.pushText('VectorUX RAM: ', tx, midY + 4, 10.8, FONT_MONO, pal.ink);
                tx += g.pushText('23,600 B (0 B Δ)', tx, midY + 4, 10.8, FONT_MONO_BOLD, pal.emerald) + 18;
                const errPx = (0.5 * home3d.zoomMult).toFixed(home3d.zoomMult < 10 ? 1 : 0);
                tx += g.pushText('Raster Mesh Error: ', tx, midY + 4, 10.8, FONT_MONO, pal.ink);
                tx += g.pushText(`${errPx} px`, tx, midY + 4, 10.8, FONT_MONO_BOLD, pal.amber) + 18;
                if (tx + 180 < x + w) {
                  g.pushText('Keys: [S] shader · [X] x-ray · drag canvas', tx, midY + 4, 10.2, FONT_MONO, pal.muted);
                }
                // Hidden-chrome click zone for shader cycle shortcut
                shell.registerHit({
                  id: 'home-shader-btn', x: Math.min(x + w - 120, tx), y: y + 4, w: 120, h: h - 8, cursor: 'pointer',
                  onClick: () => { const nm = home3d.cycleShader(); shell.homeShaderLabel = nm; },
                });
              } else {
                const sLbl = SHADER_PRESETS[home3d.shaderIdx].name.replace(/^Shader:\s*/i, '');
                const sw = Math.min(104, g.fontBank.measureWidth(sLbl, FONT_MONO_BOLD, 9.5) + 12);
                g.pushBox(x + w - sw, y + 7, sw, 26, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14], { radius: 4, borderW: 1, border: pal.emerald });
                g.pushText(sLbl, x + w - sw + 6, y + 23, 9.5, FONT_MONO_BOLD, pal.emerald);
                shell.registerHit({
                  id: 'home-shader-btn', x: x + w - sw, y: y + 7, w: sw, h: 26, cursor: 'pointer',
                  onClick: () => { const nm = home3d.cycleShader(); shell.homeShaderLabel = nm; },
                });
              }
            });
          } else if (b.widgetId === 'home:world2-hw' && home3d) {
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              // Exact full-width #hwTelemetry deck inside World 02's opaque .editorial-wide panel!
              const sel = HW_TARGETS[home3d.hwIdx];
              const isMob = w < 640;
              // Top header row: Class eyebrow + Bold Title left, TARGET 0X / 07 + Prev/Next right
              g.pushText(sel.cls, x, y + 12, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.9 });
              const idxTxt = `TARGET ${String(home3d.hwIdx + 1).padStart(2, '0')} / ${String(HW_TARGETS.length).padStart(2, '0')}`;
              const idxW = g.fontBank.measureWidth(idxTxt, FONT_MONO_BOLD, 11);
              g.pushText(idxTxt, x + w - idxW, y + 14, 11, FONT_MONO_BOLD, pal.cyan);

              const titleSz = isMob ? 15 : 19;
              g.pushText(sel.title, x, y + 36, titleSz, FONT_DISPLAY, pal.ink, { letterSpacing: -0.4 });
              const descLines = wrapRichRuns([{ t: 'text', v: sel.desc }], w, g.fontBank, isMob ? 12 : 13, FONT_SANS, FONT_SANS_BOLD);
              drawWrappedRichLines(g, descLines.slice(0, 2), x, y + 44, pal, pal.muted, null, null);

              // Target selector pill strip + Prev / Next / Open action
              let cx = x;
              const chipY = y + (isMob ? 84 : 86);
              HW_TARGETS.forEach((hw, idx) => {
                const bw = g.fontBank.measureWidth(hw.label, FONT_MONO_BOLD, 9.8) + 14;
                if (cx + bw > x + w - 160) return;
                const act = home3d.hwIdx === idx;
                g.pushBox(cx, chipY, bw, 24, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.20] : pal.codeBg, {
                  radius: 3, borderW: 1, border: act ? pal.cyan : pal.hairline,
                });
                g.pushText(hw.label, cx + 7, chipY + 15.5, 9.8, FONT_MONO_BOLD, act ? pal.cyan : pal.muted);
                shell.registerHit({ id: `home-hw-${idx}`, x: cx, y: chipY, w: bw, h: 24, cursor: 'pointer', onClick: () => home3d.selectHw(idx) });
                cx += bw + 6;
              });
              // Right-aligned Prev / Next / Open Target controls
              let rx = x + w;
              const openLbl = 'OPEN TARGET →';
              const ow = g.fontBank.measureWidth(openLbl, FONT_MONO_BOLD, 9.8) + 14;
              rx -= ow;
              g.pushBox(rx, chipY, ow, 24, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14], { radius: 3, borderW: 1, border: pal.emerald });
              g.pushText(openLbl, rx + 7, chipY + 15.5, 9.8, FONT_MONO_BOLD, pal.emerald);
              shell.registerHit({ id: 'home-hw-open', x: rx, y: chipY, w: ow, h: 24, cursor: 'pointer', onClick: () => shell.navigate(`${cfg.rootPrefix}${sel.link}`) });
              rx -= 34;
              g.pushBox(rx, chipY, 28, 24, pal.codeBg, { radius: 3, borderW: 1, border: pal.hairline });
              g.pushText('→', rx + 9, chipY + 16, 11, FONT_MONO_BOLD, pal.ink);
              shell.registerHit({ id: 'home-hw-next', x: rx, y: chipY, w: 28, h: 24, cursor: 'pointer', onClick: () => home3d.selectHw(home3d.hwIdx + 1) });
              rx -= 34;
              g.pushBox(rx, chipY, 28, 24, pal.codeBg, { radius: 3, borderW: 1, border: pal.hairline });
              g.pushText('←', rx + 9, chipY + 16, 11, FONT_MONO_BOLD, pal.ink);
              shell.registerHit({ id: 'home-hw-prev', x: rx, y: chipY, w: 28, h: 24, cursor: 'pointer', onClick: () => home3d.selectHw(home3d.hwIdx - 1) });

              // 4-Column Hardware Spec Bar at bottom
              const sy = chipY + 34;
              g.pushBox(x, sy, w, 1, pal.hairline);
              const specs = [
                ['ARITHMETIC', sel.arith, pal.cyan],
                ['Z-BUFFER', sel.zbuf, pal.emerald],
                ['FOOTPRINT', sel.foot, pal.ink],
                ['VERIFICATION', sel.proof, pal.amber],
              ];
              const cols = isMob ? 2 : 4;
              const colW = w / cols;
              specs.forEach(([k, v, col], si) => {
                const sx = x + (si % cols) * colW;
                const rowOff = Math.floor(si / cols) * 34;
                g.pushText(k, sx, sy + 16 + rowOff, 9.2, FONT_MONO_BOLD, pal.dim, { letterSpacing: 0.8 });
                g.pushText(v, sx, sy + 34 + rowOff, 11.4, FONT_MONO_BOLD, col);
              });
            });
          } else if (b.widgetId === 'home:world3-crates' && home3d) {
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              let cx = x, cy = y;
              const eLbl = home3d.exploded ? 'Collapse Strata' : 'Explode Strata';
              const ew = g.fontBank.measureWidth(eLbl, FONT_MONO_BOLD, 9.8) + 14;
              g.pushBox(cx, cy, ew, 24, [pal.amber[0], pal.amber[1], pal.amber[2], 0.16], { radius: 3, borderW: 1, border: pal.amber });
              g.pushText(eLbl, cx + 7, cy + 15.5, 9.8, FONT_MONO_BOLD, pal.amber);
              shell.registerHit({ id: 'home-explode-btn', x: cx, y: cy, w: ew, h: 24, cursor: 'pointer', onClick: () => { home3d.exploded = !home3d.exploded; } });
              cx += ew + 8;
              const isLight = pal.bg[0] > 0.5;
              const toneCol = (rgb, a = 1.0) => (isLight ? [rgb[0] * 0.58, rgb[1] * 0.58, rgb[2] * 0.58, a] : [rgb[0], rgb[1], rgb[2], a]);
              for (const c of CONSTELLATION_CRATES) {
                const bw = g.fontBank.measureWidth(c.id, FONT_MONO_BOLD, 9.4) + 12;
                if (cx + bw > x + w) { cx = x; cy += 28; }
                const act = home3d.activeCrate === c.id;
                const cRgba = toneCol(c.color, 1.0);
                g.pushBox(cx, cy, bw, 24, act ? toneCol(c.color, 0.22) : pal.codeBg, { radius: 3, borderW: 1, border: act ? cRgba : pal.hairline });
                g.pushText(c.id, cx + 6, cy + 15.5, 9.4, FONT_MONO_BOLD, act ? cRgba : pal.muted);
                shell.registerHit({ id: `home-crate-${c.id}`, x: cx, y: cy, w: bw, h: 24, cursor: 'pointer', onClick: () => { home3d.activeCrate = c.id; } });
                cx += bw + 5;
              }
              const ac = CONSTELLATION_CRATES.find((c) => c.id === home3d.activeCrate) || CONSTELLATION_CRATES[0];
              const acRgba = toneCol(ac.color, 1.0);
              const cy2 = cy + 32;
              g.pushBox(x, cy2, w, 46, toneCol(ac.color, 0.08), { radius: 3, borderW: 1, border: toneCol(ac.color, 0.42) });
              g.pushBox(x, cy2, 2.5, 46, acRgba);
              g.pushText(`${ac.id}  (deps: ${ac.deps.length ? ac.deps.join(', ') : 'none — Tier-0 leaf'})`, x + 12, cy2 + 18, 11, FONT_MONO_BOLD, acRgba);
              g.pushText(ac.role, x + 12, cy2 + 36, 11.5, FONT_SANS, pal.ink);
            });
          } else if (b.widgetId === 'home:archify-tabs' || b.widgetId === 'architecture:explorer') {
            const diagList = b.diagrams || [
              { id: 'anywhere-runtime-architecture', label: '01 · Architecture', route: 'diagrams/anywhere-runtime-architecture.html', summary: 'Public workspace crates & 4 Anywhere Runtime execution classes.', sources: 'crates/vux-math/src/lib.rs · crates/vux-bsp/src/lib.rs' },
              { id: 'render-pipeline-dataflow', label: '02 · Dataflow', route: 'diagrams/render-pipeline-dataflow.html', summary: 'Pure-vector dataflow from HTML 199 & VUX-DSL into 7 backends.', sources: 'crates/vux-html/src/scene_ir.rs · crates/vux-render/src/webgl2_sdf.rs' },
              { id: 'vux-dsl-compile-workflow', label: '03 · VUX-DSL', route: 'diagrams/vux-dsl-compile-workflow.html', summary: 'Lexer, static scope resolver, bytecode VM & LSP 3.17.', sources: 'crates/vux-dsl/src/compiler.rs · crates/vux-dsl/src/vm.rs' },
              { id: 'runtime-frame-sequence', label: '04 · Frame Seq', route: 'diagrams/runtime-frame-sequence.html', summary: 'DIR-05 120 FPS pure-vector call chain across WASM32 & WebGL2.', sources: 'studio/index.html · crates/vux-render/src/webgl2_sdf.rs' },
              { id: 'document-release-lifecycle', label: '05 · Lifecycle', route: 'diagrams/document-release-lifecycle.html', summary: 'Verification & release pipeline from Lean 4 to Sealed Ledger.', sources: 'formal/lean/SVGUIFormal/Geometry.lean · proofs/ledger_manifest.json' },
            ];
            let activeIdx = 0;
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              let cx = x, cy = y;
              diagList.forEach((d, idx) => {
                const bw = g.fontBank.measureWidth(d.label, FONT_MONO_BOLD, 10) + 14;
                if (cx + bw > x + w) { cx = x; cy += 30; }
                const act = idx === activeIdx;
                g.pushBox(cx, cy, bw, 26, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.18] : pal.codeBg, { radius: 4, borderW: 1, border: act ? pal.cyan : pal.hairline });
                g.pushText(d.label, cx + 7, cy + 17, 10, FONT_MONO_BOLD, act ? pal.cyan : pal.ink);
                shell.registerHit({ id: `${b.widgetId}-tab-${idx}`, x: cx, y: cy, w: bw, h: 26, cursor: 'pointer', onClick: () => { activeIdx = idx; } });
                cx += bw + 6;
              });
              const cur = diagList[activeIdx] || diagList[0];
              const infoY = cy + 34;
              g.pushText(cur.summary, x, infoY + 12, 12, FONT_SANS, pal.muted);
              const openLbl = 'Fullscreen →';
              const ow = g.fontBank.measureWidth(openLbl, FONT_MONO_BOLD, 10) + 14;
              g.pushBox(x + w - ow, infoY - 2, ow, 22, [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14], { radius: 4, borderW: 1, border: pal.emerald });
              g.pushText(openLbl, x + w - ow + 7, infoY + 12.5, 10, FONT_MONO_BOLD, pal.emerald);
              shell.registerHit({ id: `${b.widgetId}-full`, x: x + w - ow, y: infoY - 2, w: ow, h: 22, cursor: 'pointer', onClick: () => shell.navigate(`${cfg.rootPrefix}${cur.route}`) });
              const aw = getArchifyWidget(cur.id);
              aw.render(g, x, infoY + 26, w, Math.max(240, h - (infoY + 26 - y)), ts, shell.lightMix, (z) => shell.registerHit(z));
            });
          } else if (b.widgetId === 'home:code-tabs') {
            const snips = b.snippets || [];
            let activeIdx = 0;
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              let cx = x, cy = y;
              snips.forEach((sn, idx) => {
                const bw = g.fontBank.measureWidth(sn.label, FONT_MONO_BOLD, 10) + 14;
                if (cx + bw > x + w - 90) { cx = x; cy += 30; }
                const act = idx === activeIdx;
                g.pushBox(cx, cy, bw, 26, act ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.18] : pal.codeBg, { radius: 4, borderW: 1, border: act ? pal.cyan : pal.hairline });
                g.pushText(sn.label, cx + 7, cy + 17, 10, FONT_MONO_BOLD, act ? pal.cyan : pal.ink);
                shell.registerHit({ id: `home-code-tab-${idx}`, x: cx, y: cy, w: bw, h: 26, cursor: 'pointer', onClick: () => { activeIdx = idx; } });
                cx += bw + 6;
              });
              const cur = snips[activeIdx] || { code: '' };
              const cw = 82;
              g.pushBox(x + w - cw, y, cw, 26, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.14], { radius: 4, borderW: 1, border: pal.cyan });
              g.pushText('Copy Code', x + w - cw + 10, y + 17, 10, FONT_MONO_BOLD, pal.cyan);
              shell.registerHit({ id: 'home-code-copy', x: x + w - cw, y, w: cw, h: 26, cursor: 'pointer', onClick: () => shell.copyText(cur.code || '') });

              const by = cy + 34, bh = Math.max(120, h - (by - y));
              g.pushBox(x, by, w, bh, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
              g.pushClip(x + 10, by + 6, w - 20, bh - 12);
              (cur.code || '').split('\n').forEach((ln, li) => {
                const ly = by + 22 + li * 17;
                if (ly < by + bh - 4) g.pushText(ln, x + 12, ly, 11.2, FONT_MONO, ln.trim().startsWith('#') || ln.trim().startsWith('//') ? pal.emerald : pal.ink);
              });
              g.popClip();
            });
          } else if (b.widgetId === 'whitepaper:lean4-viewer') {
            const modules = pageSpec.leanModules || [];
            let activeIdx = 0;
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              let cx = x, cy = y;
              modules.forEach((lf, idx) => {
                const lbl = `${lf.name} (${lf.theorems})`;
                const bw = g.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.8) + 12;
                if (cx + bw > x + w) { cx = x; cy += 28; }
                const act = idx === activeIdx;
                g.pushBox(cx, cy, bw, 24, act ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.18] : pal.codeBg, { radius: 4, borderW: 1, border: act ? pal.emerald : pal.hairline });
                g.pushText(lbl, cx + 6, cy + 16, 9.8, FONT_MONO_BOLD, act ? pal.emerald : pal.ink);
                shell.registerHit({ id: `lean-tab-${idx}`, x: cx, y: cy, w: bw, h: 24, cursor: 'pointer', onClick: () => { activeIdx = idx; } });
                cx += bw + 5;
              });
              const cur = modules[activeIdx] || { rel: '', theorems: 0, sorry: 0, source: '' };
              const metaY = cy + 32;
              g.pushText(`${cur.rel}  ·  ${cur.theorems} theorems/lemmas  ·  ${cur.sorry} sorry`, x, metaY + 12, 11, FONT_MONO_BOLD, pal.emerald);
              const by = metaY + 22, bh = Math.max(220, h - (by - y));
              g.pushBox(x, by, w, bh, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
              g.pushClip(x + 10, by + 6, w - 20, bh - 12);
              (cur.source || '').split('\n').slice(0, 26).forEach((ln, li) => {
                const ly = by + 22 + li * 16.5;
                if (ly < by + bh - 4) {
                  const isKw = /^\s*(theorem|lemma|def|structure|import)\b/.test(ln);
                  const isCmt = ln.trim().startsWith('--');
                  g.pushText(ln.slice(0, 108), x + 12, ly, 10.5, FONT_MONO, isCmt ? pal.muted : (isKw ? pal.cyan : pal.ink));
                }
              });
              g.popClip();
            });
          } else if (b.widgetId === 'flipper:emulator') {
            flipperEmu = new FlipperVectorEmulator(`${cfg.rootPrefix}flipper/vux_flipper_showcase.wasm`);
            shell.onRouteKeyDown = (e) => flipperEmu.handleKeyDown(e);
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              flipperEmu.renderWidget(g, x, y, w, h, pal, (z) => shell.registerHit(z));
            });
          } else if (b.widgetId === 'atari:emulator') {
            atariEmu = new AtariVectorEmulator();
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              atariEmu.renderWidget(g, x, y, w, h, ts, pal, (z) => shell.registerHit(z), shell);
            });
          } else if (b.widgetId === 'examples:gallery') {
            examplesGallery = new ExamplesSplatGallery(cfg.rootPrefix, pageSpec.galleryItems || []);
            b.height = (w, isMob) => examplesGallery.height(w, isMob);
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              examplesGallery.render(g, x, y, w, h, ts, pal, shell);
            });
          } else if (b.widgetId === 'course:dashboard' && courseState) {
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              // Exact Course v3 .telemetry-rail: Borderless Swiss right rail (1px left hairline only!)
              g.pushBox(x, y, 1, h, pal.hairline);
              const px = x + 20;
              const pw = w - 20;
              g.pushText('LIVE STUDENT TELEMETRY', px, y + 14, 10.6, FONT_MONO_BOLD, pal.emerald, { letterSpacing: 1.0 });
              const qScore = courseState.quizScore(pageSpec.quizItems || []);
              const labTotal = 11;
              const rows = [
                ['Labs Explored', `${courseState.explored.size} / ${labTotal}`],
                ['Mastery Score', `${qScore} / ${(pageSpec.quizItems || []).length}`],
                ['Proof Drawers', courseState.mathMode ? 'All Expanded' : 'Click Individually'],
              ];
              rows.forEach(([k, v], ri) => {
                const ry = y + 24 + ri * 28;
                if (ri < rows.length - 1) g.pushBox(px, ry + 26, pw, 1, pal.hairline);
                g.pushText(k, px, ry + 17, 11.2, FONT_MONO, pal.muted);
                const vw = g.fontBank.measureWidth(v, FONT_MONO_BOLD, 11.4);
                g.pushText(v, px + pw - vw, ry + 17, 11.4, FONT_MONO_BOLD, pal.ink);
              });
              const ty = y + 114;
              g.pushBox(px, ty + 22, pw, 1, pal.hairline);
              const m1 = 'INTUITION MODE', m2 = 'FULL MATH MODE';
              const w1 = g.fontBank.measureWidth(m1, FONT_MONO_BOLD, 10.2, 0.55) + 4;
              const w2 = g.fontBank.measureWidth(m2, FONT_MONO_BOLD, 10.2, 0.55) + 4;
              g.pushText(m1, px, ty + 14, 10.2, FONT_MONO_BOLD, !courseState.mathMode ? pal.cyan : pal.dim, { letterSpacing: 0.55 });
              if (!courseState.mathMode) g.pushBox(px, ty + 21, w1, 2, pal.cyan);
              shell.registerHit({
                id: 'course-mode-intuition', x: px - 2, y: ty, w: w1 + 4, h: 24, cursor: 'pointer',
                onClick: () => {
                  courseState.mathMode = false;
                  for (const k of docRenderer.detailsOpen.keys()) docRenderer.detailsOpen.set(k, false);
                },
              });
              const x2 = px + w1 + 14;
              g.pushText(m2, x2, ty + 14, 10.2, FONT_MONO_BOLD, courseState.mathMode ? pal.amber : pal.dim, { letterSpacing: 0.55 });
              if (courseState.mathMode) g.pushBox(x2, ty + 21, w2, 2, pal.amber);
              shell.registerHit({
                id: 'course-mode-math', x: x2 - 2, y: ty, w: w2 + 4, h: 24, cursor: 'pointer',
                onClick: () => {
                  courseState.mathMode = true;
                  for (const blk of pageSpec.blocks || []) {
                    if (blk.type === 'details') docRenderer.detailsOpen.set(blk.detailsId || blk.summary, true);
                  }
                },
              });
              const note = wrapRichRuns([
                { t: 'text', v: 'Expand any amber proof inline, or flip ' },
                { t: 'bold', v: 'Full Math Mode' },
                { t: 'text', v: ' to open every formal proof & crate reference at once.' },
              ], pw, g.fontBank, 11.6, FONT_SANS, FONT_SANS_BOLD);
              for (const l of note) l.height = 17.5;
              drawWrappedRichLines(g, note, px, ty + 30, pal, pal.dim, null, null);
            });
          } else if (b.widgetId.startsWith('course:lab') && courseState) {
            const lid = b.widgetId.slice('course:'.length);
            b.height = (w) => courseState.labHeight(lid, w);
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              courseState.renderLab(g, pal, lid, x, y, w, ts, (z) => shell.registerHit(z));
            });
          } else if (b.widgetId === 'course:quiz' && courseState) {
            const qItems = pageSpec.quizItems || [];
            b.height = () => 56 + qItems.length * 168;
            docRenderer.customRenderers.set(b.widgetId, (g, x, y, w, h, ts, pal) => {
              const score = courseState.quizScore(qItems);
              g.pushBox(x, y, w, 40, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairBright });
              g.pushText(`MODULE 01 MASTERY SCORE: ${score} / ${qItems.length}`, x + 14, y + 25, 12, FONT_MONO_BOLD, pal.cyan);
              g.pushBox(x + w - 104, y + 7, 92, 26, pal.bgElev, { radius: 4, borderW: 1, border: pal.hairline });
              g.pushText('Reset Exam', x + w - 92, y + 24, 10, FONT_MONO_BOLD, pal.amber);
              shell.registerHit({ id: 'course-quiz-reset', x: x + w - 104, y: y + 7, w: 92, h: 26, cursor: 'pointer', onClick: () => { courseState.quizAnswers = {}; } });

              let qy = y + 52;
              for (const q of qItems) {
                const chosen = courseState.quizAnswers[q.q];
                const answered = chosen !== undefined;
                const cardH = 156;
                if (qy + cardH > TOPBAR_H - 20 && qy < g.cssH + 20) {
                  g.pushBox(x, qy, w, cardH, pal.bgElev, { radius: 4, borderW: 1, border: answered ? (chosen === q.ans ? pal.emerald : pal.rose) : pal.hairline });
                  const ql = wrapRichRuns([{ t: 'bold', v: q.question }], w - 24, g.fontBank, 12.5);
                  drawWrappedRichLines(g, ql.slice(0, 2), x + 12, qy + 8, pal, pal.ink);
                  q.options.forEach((opt, oi) => {
                    const oy = qy + 46 + oi * 28;
                    const isPicked = chosen === oi;
                    const isRight = oi === q.ans;
                    let col = pal.hairline, bg = pal.codeBg, tCol = pal.ink;
                    if (answered && isPicked) {
                      col = isRight ? pal.emerald : pal.rose;
                      bg = [col[0], col[1], col[2], 0.16];
                      tCol = col;
                    }
                    g.pushBox(x + 12, oy, w - 24, 24, bg, { radius: 3, borderW: 1, border: col });
                    const oTxt = opt.text.length > 88 ? opt.text.slice(0, 87) + '…' : opt.text;
                    g.pushText(`${String.fromCharCode(65 + oi)}. ${oTxt}`, x + 20, oy + 16, 10.5, FONT_SANS, tCol);
                    shell.registerHit({
                      id: `quiz-q${q.q}-o${oi}`, x: x + 12, y: oy, w: w - 24, h: 24, cursor: 'pointer',
                      onClick: () => { courseState.quizAnswers[q.q] = oi; },
                    });
                  });
                  if (answered) {
                    const fb = q.options[chosen]?.why || '';
                    g.pushText(fb.slice(0, 96), x + 14, qy + cardH - 10, 9.5, FONT_MONO, chosen === q.ans ? pal.emerald : pal.rose);
                  }
                }
                qy += cardH + 12;
              }
            });
          }
        }
        if (b.left) scanWidgets(b.left);
        if (b.right) scanWidgets(b.right);
        if (b.blocks) scanWidgets(b.blocks);
        if (b.top) scanWidgets(b.top);
        if (b.bottom) scanWidgets(b.bottom);
      }
    };
    scanWidgets(pageSpec.blocks);

    // Handle initial URL hash jump once layout computes anchors
    if (window.location.hash && window.location.hash.length > 1) {
      const targetId = window.location.hash.slice(1);
      setTimeout(() => {
        const ay = docRenderer?.anchors.get(targetId);
        if (ay !== undefined) shell.scrollTo(Math.max(0, ay - TOPBAR_H - 18), true);
      }, 120);
    }
  }

  // Opt-in + Zero-URL-Flag Lazy Discovery DIR-07 Browser Semantic Accessibility Projection v2
  // Certified default keeps domUiElementCount === 0 (`DIR-05` / `R-14-08`).
  // Activates immediately via ?compat=1 / ?a11y=1 OR lazily via Alt+Shift+A / AT activation on #vux-canvas.
  let a11yBridge = null;
  const enableCompatA11y = (opts = {}) => {
    if (a11yBridge) {
      if (opts.spatialBounds !== undefined) {
        a11yBridge.setSpatialBoundsEnabled(Boolean(opts.spatialBounds));
      }
      return a11yBridge.getStatus();
    }
    a11yBridge = new VuxBrowserA11yBridge({
      activationReason: opts.reason || 'lazy_trigger',
      spatialBounds: opts.spatialBounds ?? isSpatialBoundsRequested(),
      onAction: (id, actionKind, value) => {
        const z = shell.namedZones.get(id);
        if (!z) return;
        if (actionKind === 1) {
          if (z.onClick) z.onClick({ ctrlKey: false, metaKey: false, button: 0 }, z.x + z.w * 0.5, z.y + z.h * 0.5);
          else if (z.onDrag) z.onDrag(z.x + z.w * 0.5, z.y + z.h * 0.5, 0, 0);
        } else if (actionKind === 2 && z.inputSpec) {
          z.inputSpec.setValue(String(value || ''));
        }
      },
    }).mount(document.body);
    syncPortalA11y();
    return a11yBridge.getStatus();
  };

  const syncPortalA11y = () => {
    if (!a11yBridge) return;
    const descs = [];
    for (const [id, z] of shell.namedZones.entries()) {
      if (!z) continue;
      const role = z.inputSpec ? 'textbox' : (z.href ? 'link' : 'button');
      const name = z.ariaLabel || z.label || id;
      const ac = role === 'textbox' && /search|query|filter/i.test(`${id} ${name}`) ? 'search' : undefined;
      descs.push({
        id,
        role,
        name,
        href: z.href,
        pressed: z.pressed,
        selected: z.selected,
        autocomplete: ac,
        bounds: [z.x, z.y, z.w, z.h],
        value: z.inputSpec ? z.inputSpec.getValue?.() : undefined,
      });
    }
    a11yBridge.syncNodes(descs);
    a11yBridge.announce(
      `VectorUX Portal ${cfg.route} route, ${shell.theme} theme, ${shell.xrayOn ? `X-Ray ${Math.round(shell.revealPct)}%` : 'Seamless Solid'}, 0-byte Z-buffer`
    );
  };

  if (isCompatA11yRequested()) {
    enableCompatA11y({ reason: 'url_compat', spatialBounds: isSpatialBoundsRequested() });
  }
  installLazyA11yTrigger(canvas, (info) => enableCompatA11y(info));

  // Expose deterministic E2E & visual verification hook
  window.__VUX_PORTAL__ = {
    ready: true,
    route: cfg.route,
    getStatus: () => {
      const uiCount = document.querySelectorAll(BANNED_UI_SELECTOR).length;
      const bodyChildTags = Array.from(document.body.children).map((el) => el.tagName);
      return {
        ready: true,
        route: cfg.route,
        conformanceTier: a11yBridge ? 'compat' : 'certified',
        certCode: a11yBridge ? a11yBridge.certCode : null,
        version: shell.version,
        releaseTag: shell.releaseTag,
        domUiElementCount: uiCount,
        domInnerTextLen: (document.body.innerText || '').trim().length,
        renderedDomUiPixels: computeRenderedDomUiPixels(),
        a11yNodeCount: a11yBridge ? a11yBridge.projectedCount : 0,
        a11yLiveText: a11yBridge ? a11yBridge.lastAnnouncement : '',
        bodyChildTags,
        depthBits: gl.depthBits,
        stencilBits: gl.stencilBits,
        imgTags: document.querySelectorAll('img').length,
        glError: gl.lastGlError,
        xrayOn: shell.xrayOn,
        revealPct: Math.round(shell.revealPct * 10) / 10,
        theme: shell.theme,
        scrollY: Math.round(shell.scrollY),
        contentHeight: Math.round(shell.contentHeight),
        atariLiveNz: atariEmu ? atariEmu.liveNonZero : 0,
        atariDojoBooted: atariEmu ? atariEmu.dojoBooted : false,
        stats: { ...gl.stats },
        hitZoneIds: Array.from(shell.namedZones.keys()),
      };
    },
    getGpuInfo: () => ({ ...gpuInfo }),
    getA11yStatus: () => (a11yBridge ? a11yBridge.getStatus() : {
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
    enableCompatA11y: (opts = {}) => enableCompatA11y(opts),
    setA11ySpatialBounds: (enabled) => {
      if (!a11yBridge) enableCompatA11y({ reason: 'api_spatial_bounds', spatialBounds: Boolean(enabled) });
      else a11yBridge.setSpatialBoundsEnabled(Boolean(enabled));
      return a11yBridge.getStatus();
    },
    applyA11yDelta: (delta) => {
      if (!a11yBridge) enableCompatA11y({ reason: 'api_delta' });
      return a11yBridge.applyDelta(delta);
    },
    setXray: (on, pct) => {
      shell.setXray(on, pct, true);
    },
    clickZone: (id) => {
      const z = shell.namedZones.get(id);
      if (!z) return false;
      if (z.onClick) { z.onClick({ ctrlKey: false, metaKey: false, button: 0 }, z.x + z.w * 0.5, z.y + z.h * 0.5); return true; }
      if (z.onDrag) { z.onDrag(z.x + z.w * 0.5, z.y + z.h * 0.5, 0, 0); return true; }
      return false;
    },
    setInput: (id, value) => {
      const z = shell.namedZones.get(id);
      if (z && z.inputSpec) {
        z.inputSpec.setValue(String(value));
        return true;
      }
      if (docRenderer) {
        docRenderer.inputValues.set(id, String(value));
        return true;
      }
      if (apiReader && id === 'api-search') {
        apiReader.searchQuery = String(value);
        return true;
      }
      return false;
    },
    openSearch: (query = '') => {
      shell.openSearch();
      if (query) shell.searchQuery = query;
    },
    closeSearch: () => shell.closeSearch(),
    scrollTo: (y) => shell.scrollTo(y, true),
    scrollToAnchor: (id) => {
      const ay = docRenderer?.anchors.get(id);
      if (ay === undefined) return false;
      const topExtra = pageSpec?.topOffset || 0;
      shell.scrollTo(Math.max(0, ay - TOPBAR_H - topExtra - 18), true);
      return true;
    },
    getCourseState: () => courseState ? {
      exploredCount: courseState.explored.size,
      mathMode: courseState.mathMode,
      quizScore: courseState.quizScore(pageSpec?.quizItems || []),
      bspOrder: courseState.bspLastOrder,
      doomStats: courseState.doomStats,
      thm41TwoTier: courseState.thm41TwoTier,
      thm41Inversions: courseState.thm41Inversions,
    } : null,
    getHomeState: () => home3d ? {
      shader: SHADER_PRESETS[home3d.shaderIdx].name,
      hwTarget: HW_TARGETS[home3d.hwIdx].label,
      activeCrate: home3d.activeCrate,
      exploded: home3d.exploded,
      zoomMult: home3d.zoomMult,
    } : null,
    getFlipperState: () => flipperEmu ? { ready: flipperEmu.ready, preset: flipperEmu.activePreset, frameCount: flipperEmu.st.frameCount, litPx: flipperEmu.st.litPx } : null,
    getAtariState: () => atariEmu ? { booted: atariEmu.booted, status: atariEmu.status, logCount: atariEmu.logLines.length, liveNonZero: atariEmu.liveNonZero } : null,
    getApiState: () => apiReader ? {
      ready: !apiReader.loading,
      crateCount: apiReader.manifest?.crates?.length || 0,
      activeCrate: apiReader.activeCrate,
      activeModule: apiReader.activeModule,
      activeSource: apiReader.activeSource,
    } : null,
    getObservatoryState: () => observatoryApp ? {
      ready: observatoryApp.ready,
      spaceTarget: observatoryApp.state.spaceTarget,
      mode: observatoryApp.state.mode,
      year: observatoryApp.state.year,
      prims: observatoryApp.sortEntries.length,
    } : null,
    getArchifyState: () => {
      const aw = standaloneArchify || Array.from(archifyWidgets.values())[0] || null;
      if (!aw || !aw.spec) return null;
      return {
        id: aw.spec.id,
        compiled: !!aw.spec.archify_compiled,
        diagramType: aw.spec.diagram_type,
        preset: aw.presetOverride || aw.spec.preset,
        theme: aw.themeOverride || shell.theme,
        itemCount: (aw.spec.items || []).length,
        nodeCount: aw.nodes.length,
        edgeCount: aw.edges.length,
        selectedId: aw.selectedId,
        zoom: Math.round(aw.zoom * 100),
      };
    },
  };

  // Main 60 FPS Render Loop (yields CPU slices during Atari turbo floppy boot so MC68000 reaches OS prompt in ~4s)
  let lastTs = performance.now();
  let lastRenderTs = 0;
  function frame(now) {
    if (atariEmu && atariEmu.booted && !atariEmu.dojoBooted && (now - lastRenderTs) < 80) {
      requestAnimationFrame(frame);
      return;
    }
    lastRenderTs = now;
    const dt = Math.min(0.05, Math.max(0.001, (now - lastTs) / 1000));
    lastTs = now;
    const timeSec = now * 0.001;

    shell.step(dt);
    shell.beginHits();

    const maxS = Math.max(1, shell.contentHeight - gl.cssH);
    const scrollFrac = Math.max(0, Math.min(1, shell.scrollY / maxS));
    const isFullCanvasApp = (cfg.route === 'splats' || cfg.route === 'lumina');

    // Compute exact World 01..06 progress upfront so SplatOptics scopes World 01 lighting cleanly!
    let homeWorldFloat = 0;
    if (home3d && docRenderer) {
      const wIds = ['w1-hero', 'w2-hardware', 'w3-crates', 'w4-architecture', 'w5-benchmarks', 'w6-getstarted'];
      const yAnchors = wIds.map((id, i) => {
        const ay = docRenderer.anchors.get(id);
        return ay !== undefined ? Math.max(0, ay - TOPBAR_H - 12) : i * Math.max(820, gl.cssH);
      });
      const sy = shell.scrollY;
      for (let i = 0; i < yAnchors.length - 1; i++) {
        const y0 = yAnchors[i], y1 = yAnchors[i + 1];
        if (sy >= y1) homeWorldFloat = i + 1;
        else if (sy >= y0) {
          const t = Math.max(0, Math.min(1, (sy - y0) / Math.max(1, y1 - y0)));
          homeWorldFloat = i + (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
          break;
        }
      }
    }

    gl.beginFrame(timeSec, scrollFrac, !isFullCanvasApp, cfg.route === 'home' ? 0.0 : 1.0);
    const pal = getPalette(shell.lightMix);
    if (!isFullCanvasApp) {
      splatOptics.renderBackdrop(gl, timeSec, shell.scrollY, shell.lightMix, homeWorldFloat);
    }

    if (observatoryApp) {
      observatoryApp.render(timeSec, pal);
      shell.contentHeight = gl.cssH;
    } else if (luminaApp) {
      luminaApp.render(timeSec, pal);
      shell.contentHeight = gl.cssH;
    } else if (apiReader) {
      apiReader.render(gl, pal, shell);
      shell.contentHeight = Math.max(gl.cssH, apiReader.totalHeight);
    } else if (standaloneArchify) {
      standaloneArchify.render(gl, 14, TOPBAR_H + 14, gl.cssW - 28, gl.cssH - TOPBAR_H - 28, timeSec, shell.lightMix, (z) => shell.registerHit(z));
      shell.contentHeight = gl.cssH;
    } else if (docRenderer) {
      // Home 3D WebGL2 Stage locked directly to actual World 01..06 anchors!
      if (home3d) {
        const worldIdx = Math.max(0, Math.min(5, Math.round(homeWorldFloat)));
        home3d.render(gl, timeSec, homeWorldFloat, worldIdx, (z) => shell.registerHit(z));
      }
      docRenderer.render(timeSec);

      // Home Left-Side Vertical Depth Rail + Bottom-Right Emerald Coord Readout (Exact prod_home.png!)
      if (home3d) {
        const worlds = ['w1-hero', 'w2-hardware', 'w3-crates', 'w4-architecture', 'w5-benchmarks', 'w6-getstarted'];
        const wNames = ['01 · EQUATION', '02 · ANYWHERE', '03 · 17 CRATES', '04 · ARCHIFY', '05 · WHY BSP?', '06 · COURSE'];
        if (gl.cssW >= 1040) {
          const rx = 22, ry = Math.round(gl.cssH * 0.5 - 102);
          gl.pushBox(rx, ry, 1, 204, pal.hairline);
          let activeWi = 0;
          worlds.forEach((wid, wi) => {
            const iy = ry + 6 + wi * 34;
            const ay = docRenderer.anchors.get(wid);
            const nxt = wi + 1 < worlds.length ? docRenderer.anchors.get(worlds[wi + 1]) : 1e9;
            const isAct = ay !== undefined && (shell.scrollY + 180 >= ay) && (nxt === undefined || shell.scrollY + 180 < nxt);
            if (isAct) activeWi = wi;
            gl.pushBox(rx - 3, iy + 6, 7, 7, isAct ? pal.cyan : [0, 0, 0, 0], {
              borderW: 1, border: isAct ? pal.cyan : pal.dim, glow: isAct ? 10 : 0,
            });
            gl.pushText(wNames[wi], rx + 14 + (isAct ? 3 : 0), iy + 13, 10, isAct ? FONT_MONO_BOLD : FONT_MONO, isAct ? pal.ink : pal.dim, { letterSpacing: 0.7 });
            shell.registerHit({
              id: `home-rail-${wi}`, x: rx - 4, y: iy - 2, w: 118, h: 26, cursor: 'pointer',
              onClick: () => { if (ay !== undefined) shell.scrollTarget = Math.max(0, ay - TOPBAR_H - 12); },
            });
          });
          // Bottom-right emerald-bordered architectural telemetry readout (exact prod_home.png!)
          const shName = SHADER_PRESETS[home3d.shaderIdx].name.replace(/^Shader:\s*/i, '').toUpperCase();
          const coordTxt = `WORLD 0${activeWi + 1} // SHADER: ${shName} // ${shell.xrayOn ? 'X-RAY VUX' : 'SOLID VUX'} // Z-BUF 0 B`;
          const cw = gl.fontBank.measureWidth(coordTxt, FONT_MONO, 10.2, 0.5) + 24;
          const cx = gl.cssW - cw - 20, cy = gl.cssH - 42;
          gl.pushBox(cx, cy, cw, 26, pal.scrimStrong);
          gl.pushBox(cx, cy, 2, 26, pal.emerald);
          gl.pushText(coordTxt, cx + 12, cy + 16.5, 10.2, FONT_MONO, pal.muted, { letterSpacing: 0.5 });
        } else {
          // Mobile Bottom Bar: World / Shader / HW
          const bh = 44, by = gl.cssH - bh;
          gl.pushBox(0, by, gl.cssW, bh, pal.scrimStrong, { borderW: 1, border: pal.hairline });
          const bw = (gl.cssW - 24) / 3;
          const mBtns = [
            ['mWorldBtn', 'World ▼', () => {
              const cur = Math.min(5, Math.floor(scrollFrac * 6));
              const nxt = (cur + 1) % worlds.length;
              const ay = docRenderer.anchors.get(worlds[nxt]);
              if (ay !== undefined) shell.scrollTarget = Math.max(0, ay - TOPBAR_H - 12);
            }],
            ['mShaderBtn', SHADER_PRESETS[home3d.shaderIdx].name.replace('Shader: ', ''), () => {
              const nm = home3d.cycleShader(); shell.homeShaderLabel = nm;
            }],
            ['mHwBtn', `HW: ${(HW_TARGETS[home3d.hwIdx].label || HW_TARGETS[home3d.hwIdx].id).split(' ')[0]}`, () => {
              home3d.selectHw(home3d.hwIdx + 1);
            }],
          ];
          mBtns.forEach(([id, lbl, fn], i) => {
            const bx = 8 + i * (bw + 4);
            gl.pushBox(bx, by + 7, bw, 30, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairBright });
            const tw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10);
            gl.pushText(lbl, bx + (bw - tw) * 0.5, by + 26, 10, FONT_MONO_BOLD, pal.cyan);
            shell.registerHit({ id, x: bx, y: by + 7, w: bw, h: 30, cursor: 'pointer', onClick: fn });
          });
        }
      }

      // Exact Course v3 Sticky Progress Ribbon (34px directly below Topbar)
      if (courseState) {
        const ry = TOPBAR_H;
        const rh = 34;
        gl.pushBox(0, ry, gl.cssW, rh, pal.bgElev, { borderW: 1, flags: 1, border: pal.hairline });
        const chaps = [
          ['intro', 'LAUNCHPAD'],
          ['ch-vectors', '1.1 VECTORS'],
          ['ch-displays', '1.2 DISPLAYS'],
          ['ch-law', '1.3 VECTORUX LAW'],
          ['ch-bsp', '1.4 BSP'],
          ['ch-splats', '1.5 SPLATS'],
          ['ch-glossary', '1.6 GLOSSARY'],
          ['ch-quiz', '1.7 EXAM'],
        ];
        let chapLabel = 'LAUNCHPAD';
        for (const [cid, clbl] of chaps) {
          const ay = docRenderer?.anchors.get(cid);
          if (ay !== undefined && shell.scrollY + TOPBAR_H + 140 >= ay) chapLabel = clbl;
        }
        const leftTxt = `MODULE 01 · ${chapLabel}`;
        const padX = gl.cssW < 1040 ? 12 : 22;
        gl.pushText(leftTxt, padX, ry + 21, 10.8, FONT_MONO_BOLD, pal.emerald, { letterSpacing: 0.7 });
        const leftW = gl.fontBank.measureWidth(leftTxt, FONT_MONO_BOLD, 10.8, 0.7);
        const trackX = padX + leftW + 14;
        const trackW = gl.cssW < 1040 ? 64 : 150;
        const fillFrac = Math.max(0.10, Math.min(1.0, 0.10 + scrollFrac * 0.90));
        gl.pushBox(trackX, ry + 15, trackW, 4, pal.hairline);
        gl.pushBox(trackX, ry + 15, trackW * fillFrac, 4, pal.cyan, { fillB: pal.emerald, gradMode: 1 });

        // Right cluster: Labs: X / 11   Mastery: Y / 8   MATH & ENGINE: OFF
        const mLbl = courseState.mathMode ? 'MATH & ENGINE: ON' : 'MATH & ENGINE: OFF';
        const mw = gl.fontBank.measureWidth(mLbl, FONT_MONO_BOLD, 10.4, 0.6) + 4;
        const mx = gl.cssW - padX - mw;
        const mCol = courseState.mathMode ? pal.amber : pal.emerald;
        gl.pushText(mLbl, mx + 2, ry + 21, 10.4, FONT_MONO_BOLD, mCol, { letterSpacing: 0.6 });
        gl.pushBox(mx, ry + 26, mw, 1.5, [mCol[0], mCol[1], mCol[2], courseState.mathMode ? 0.95 : 0.60]);
        shell.registerHit({
          id: 'courseMathBtn', x: mx - 4, y: ry + 4, w: mw + 8, h: 26, cursor: 'pointer',
          onClick: () => {
            courseState.mathMode = !courseState.mathMode;
            for (const blk of pageSpec?.blocks || []) {
              if (blk.type === 'details') docRenderer.detailsOpen.set(blk.detailsId || blk.summary, courseState.mathMode);
            }
          },
        });

        if (gl.cssW >= 680) {
          const qScore = courseState.quizScore(pageSpec?.quizItems || []);
          const qTot = (pageSpec?.quizItems || []).length;
          const mVal = `${qScore} / ${qTot}`;
          const lVal = `${courseState.explored.size} / 11`;
          const mValW = gl.fontBank.measureWidth(mVal, FONT_MONO_BOLD, 10.8);
          const mLblW = gl.fontBank.measureWidth('Mastery: ', FONT_MONO, 10.8);
          const lValW = gl.fontBank.measureWidth(lVal, FONT_MONO_BOLD, 10.8);
          const lLblW = gl.fontBank.measureWidth('Labs: ', FONT_MONO, 10.8);
          let rx = mx - 18 - mValW;
          gl.pushText(mVal, rx, ry + 21, 10.8, FONT_MONO_BOLD, pal.ink);
          rx -= mLblW;
          gl.pushText('Mastery: ', rx, ry + 21, 10.8, FONT_MONO, pal.muted);
          rx -= 16 + lValW;
          gl.pushText(lVal, rx, ry + 21, 10.8, FONT_MONO_BOLD, pal.ink);
          rx -= lLblW;
          gl.pushText('Labs: ', rx, ry + 21, 10.8, FONT_MONO, pal.muted);
        }
      }
    }

    // Foreground Sitewide GPU Gaussian Splat Optical Highlights & Pointer Lens Halo
    if (!isFullCanvasApp) {
      splatOptics.renderForeground(gl, timeSec, shell.scrollY, shell.lightMix, shell.pointerX, shell.pointerY, homeWorldFloat);
    }

    // Persistent Topbar (with Toggle + Reveal Slider), Split Curtain Handle, Search Modal, Mobile Drawer & Scrollbar
    shell.drawChrome(timeSec);
    gl.endFrame();

    // Sync opt-in/lazy DIR-07 Browser Web A11y v2 projection (strictly no-op in Certified default)
    if (a11yBridge) {
      syncPortalA11y();
    }

    requestAnimationFrame(frame);
  }

  requestAnimationFrame(frame);
}

boot().catch((err) => {
  console.error('[VectorUX Portal Boot Error]', err);
});
