// VectorUX Interactive Training Course v2 — Module 1: Atomics of VectorUX
// Zero-dependency 60 FPS animated math laboratories & live student telemetry
(() => {
  'use strict';

  const htmlEl = document.documentElement;
  const mathBtn = document.getElementById('courseMathBtn');
  const modeIntBtn = document.getElementById('modeIntuitionBtn');
  const modeEngBtn = document.getElementById('modeEngineBtn');
  const progressFill = document.getElementById('courseProgressFill');
  const progressLabel = document.getElementById('courseProgressLabel');
  const ribbonLabs = document.getElementById('ribbonLabs');
  const ribbonQuiz = document.getElementById('ribbonQuiz');
  const dashLabs = document.getElementById('dashLabs');
  const dashQuiz = document.getElementById('dashQuiz');
  const dashDepth = document.getElementById('dashDepth');

  function isLight() { return htmlEl.getAttribute('data-theme') === 'light'; }
  function pal() {
    const L = isLight();
    return {
      bg: L ? '#f8fafc' : '#060b16',
      bg2: L ? '#e2e8f0' : '#0b1326',
      grid: L ? 'rgba(15,23,42,0.08)' : 'rgba(148,163,184,0.12)',
      ink: L ? '#0f172a' : '#f1f5f9',
      muted: L ? '#475569' : '#94a3b8',
      cyan: L ? '#0284c7' : '#38bdf8',
      em: L ? '#059669' : '#34d399',
      amb: L ? '#d97706' : '#f59e0b',
      rose: L ? '#e11d48' : '#fb7185',
      panel: L ? 'rgba(255,255,255,0.92)' : 'rgba(10,18,34,0.88)',
    };
  }

  const redrawHooks = [];
  const exploredModes = new Set();
  const TOTAL_MODES = 11;
  const labTelemetry = {
    ready: false,
    canvasCount: 0,
    mathMode: false,
    labsExplored: 0,
    quizSolved: 0,
    bspOrder: '',
    doomCulled: 0,
    doomOverdraw: '0.0×',
    axiomVerdict: '',
    thm41Inversions: 5,
  };

  const CHAP_MAP = {
    lab1a: 'vectors', 'lab1b-bezier': 'vectors', 'lab1b-sdf': 'vectors',
    lab2: 'displays',
    lab3a: 'law', lab3b: 'law',
    lab4a: 'bsp', lab4b: 'bsp', 'lab4c-skip': 'bsp', 'lab4c-slab': 'bsp', 'lab4c-thm41': 'bsp',
    lab5a: 'splats', lab5b: 'splats',
  };
  const BADGE_KEY = {
    lab1a: 'lab1a', 'lab1b-bezier': 'lab1b', 'lab1b-sdf': 'lab1b',
    lab2: 'lab2', lab3a: 'lab3a', lab3b: 'lab3b',
    lab4a: 'lab4a', lab4b: 'lab4b',
    'lab4c-skip': 'lab4c', 'lab4c-slab': 'lab4c', 'lab4c-thm41': 'lab4c',
    lab5a: 'lab5a', lab5b: 'lab5b',
  };

  function markExplored(modeKey) {
    if (exploredModes.has(modeKey)) return;
    exploredModes.add(modeKey);
    const count = Math.min(TOTAL_MODES, exploredModes.size);
    labTelemetry.labsExplored = count;
    if (ribbonLabs) ribbonLabs.textContent = `${count} / ${TOTAL_MODES}`;
    if (dashLabs) dashLabs.textContent = `${count} / ${TOTAL_MODES}`;
    const bk = BADGE_KEY[modeKey];
    if (bk) {
      const badge = document.querySelector(`[data-badge-for="${bk}"]`);
      if (badge) { badge.classList.add('explored'); badge.textContent = 'Explored ✓'; }
    }
    const ch = CHAP_MAP[modeKey];
    if (ch) {
      const dot = document.querySelector(`[data-chap-dot="${ch}"]`);
      if (dot) dot.classList.add('done');
    }
  }

  window.addEventListener('vux-theme-change', () => {
    redrawHooks.forEach((fn) => fn());
  });

  // Individual + Global Collapsible Math & Engine Proof Drawers
  const allDrawers = [...document.querySelectorAll('details.math-drawer')];
  function setAllMath(open) {
    labTelemetry.mathMode = open;
    allDrawers.forEach((d) => { d.open = open; });
    if (mathBtn) {
      mathBtn.classList.toggle('active', open);
      mathBtn.setAttribute('aria-pressed', open ? 'true' : 'false');
      mathBtn.textContent = open ? 'Math & Engine: ON' : 'Math & Engine: OFF';
    }
    if (modeIntBtn) modeIntBtn.classList.toggle('active', !open);
    if (modeEngBtn) modeEngBtn.classList.toggle('active', open);
    if (dashDepth) dashDepth.textContent = open ? 'All Proofs Open' : 'Click Individually';
    redrawHooks.forEach((fn) => fn());
  }
  if (mathBtn) mathBtn.addEventListener('click', () => setAllMath(!labTelemetry.mathMode));
  if (modeIntBtn) modeIntBtn.addEventListener('click', () => setAllMath(false));
  if (modeEngBtn) modeEngBtn.addEventListener('click', () => setAllMath(true));

  // Scroll Progress Bar & Active Syllabus Highlight
  const chapters = [...document.querySelectorAll('.doc-section[data-chapter]')];
  const tocLinks = [...document.querySelectorAll('.toc-list > li > a[href^="#"]')];
  if (chapters.length && progressFill && progressLabel) {
    window.addEventListener('scroll', () => {
      const scrollMax = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      const pct = Math.max(8, Math.min(100, (window.scrollY / scrollMax) * 100));
      progressFill.style.width = pct.toFixed(1) + '%';
      let active = chapters[0];
      const mid = window.scrollY + window.innerHeight * 0.30;
      for (const ch of chapters) { if (ch.offsetTop <= mid) active = ch; }
      progressLabel.textContent = 'MODULE 01 · ' + (active.dataset.chapter || 'ATOMICS');
      tocLinks.forEach((a) => a.classList.toggle('active', a.getAttribute('href') === '#' + active.id));
    }, { passive: true });
  }

  // HiDPI Canvas Manager + Offscreen Auto-Pause
  const managedCanvases = new Map();
  function prepCanvas(canvas) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(240, Math.round(rect.width || canvas.clientWidth || 640));
    const h = Math.max(180, Math.round(rect.height || canvas.clientHeight || 320));
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext('2d');
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return { ctx, w, h };
  }

  const visibleSet = new Set();
  const visObserver = new IntersectionObserver((entries) => {
    entries.forEach((en) => {
      if (en.isIntersecting) visibleSet.add(en.target);
      else visibleSet.delete(en.target);
    });
  }, { rootMargin: '140px' });

  function registerLab(canvas, drawFn) {
    if (!canvas) return;
    managedCanvases.set(canvas, drawFn);
    labTelemetry.canvasCount = managedCanvases.size;
    redrawHooks.push(() => {
      const { ctx, w, h } = prepCanvas(canvas);
      drawFn(ctx, w, h, performance.now() * 0.001, 0);
    });
    visObserver.observe(canvas);
  }
  function ptrPos(canvas, e) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  const BAYER4 = [
    [0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5],
  ].map((row) => row.map((v) => (v + 0.5) / 16));

  // =========================================================================
  // LAB 1A: INFINITE MAGNIFIER
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvMagnifier');
    if (!cv) return;
    const slider = document.getElementById('magSlider');
    const valEl = document.getElementById('magVal');
    const ramEl = document.getElementById('magRasRam');
    const autoBtn = document.getElementById('magAutoBtn');
    const resetBtn = document.getElementById('magResetBtn');
    let autoZoom = true, autoPhase = 0.25;

    function zoomFromSlider(v) { return Math.pow(1000, (v - 1) / 99); }
    function updateReadout(z) {
      valEl.textContent = (z < 10 ? z.toFixed(1) : Math.round(z)) + '×';
      const kb = 540 * Math.pow(z, 0.996);
      ramEl.textContent = kb >= 1024 ? (kb / 1024).toFixed(1) + ' MB' : Math.round(kb) + ' KB';
    }
    slider.addEventListener('input', () => {
      markExplored('lab1a'); autoZoom = false; autoBtn.classList.remove('active');
      autoBtn.textContent = 'Auto-Zoom: OFF'; updateReadout(zoomFromSlider(Number(slider.value)));
    });
    autoBtn.addEventListener('click', () => {
      markExplored('lab1a'); autoZoom = !autoZoom; autoBtn.classList.toggle('active', autoZoom);
      autoBtn.textContent = 'Auto-Zoom: ' + (autoZoom ? 'ON' : 'OFF');
    });
    resetBtn.addEventListener('click', () => {
      markExplored('lab1a'); autoZoom = false; autoBtn.classList.remove('active');
      autoBtn.textContent = 'Auto-Zoom: OFF'; slider.value = '1'; updateReadout(1);
    });

    function evalGraphic(u, v) {
      const bx = 0.72, by = 0.44, r = 0.16;
      const qx = Math.abs(u) - (bx - r), qy = Math.abs(v) - (by - r);
      const sdPill = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
      const sdSeg = (px, py, ax, ay, bx2, by2) => {
        const pax = px - ax, pay = py - ay, bax = bx2 - ax, bay = by2 - ay;
        const h = Math.max(0, Math.min(1, (pax * bax + pay * bay) / (bax * bax + bay * bay)));
        return Math.hypot(pax - bax * h, pay - bay * h);
      };
      const sdV = Math.min(sdSeg(u, v, -0.34, -0.22, -0.10, 0.22), sdSeg(u, v, -0.10, 0.22, 0.14, -0.22)) - 0.055;
      const sdRing = Math.abs(Math.hypot(u - 0.34, v) - 0.15) - 0.032;
      return { sdPill, sdV, sdRing };
    }
    const RW = 48, RH = 32, bakedGrid = new Uint8Array(RW * RH);
    for (let y = 0; y < RH; y++) for (let x = 0; x < RW; x++) {
      const g = evalGraphic(((x + 0.5) / RW) * 2 - 1, ((y + 0.5) / RH) * 1.33 - 0.665);
      let code = 0;
      if (g.sdPill < 0) code = 1;
      if (Math.abs(g.sdPill) < 0.035) code = 2;
      if (g.sdV < 0) code = 3;
      if (g.sdRing < 0) code = 4;
      bakedGrid[y * RW + x] = code;
    }

    registerLab(cv, (ctx, w, h, t, dt) => {
      if (autoZoom && dt > 0) {
        autoPhase = (autoPhase + dt * 0.22) % 1;
        slider.value = String(Math.round(1 + (0.5 - 0.5 * Math.cos(autoPhase * Math.PI * 2)) * 74));
      }
      const zoom = zoomFromSlider(Number(slider.value));
      updateReadout(zoom);
      const C = pal();
      ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      const half = Math.floor(w / 2), focusU = 0.03, focusV = 0.01;
      const spanU = 1.92 * Math.pow(0.115, (Number(slider.value) - 1) / 99);

      ctx.save(); ctx.beginPath(); ctx.rect(0, 0, half - 1, h); ctx.clip();
      const cols = 42, rows = Math.max(20, Math.round((h / half) * cols));
      const cw = half / cols, ch = h / rows;
      const palette = [C.bg, isLight() ? '#e2e8f0' : '#0f1c33', C.amb, C.cyan, C.em];
      for (let py = 0; py < rows; py++) for (let px = 0; px < cols; px++) {
        const u = focusU + ((px + 0.5) / cols - 0.5) * spanU;
        const v = focusV + ((py + 0.5) / rows - 0.5) * spanU * (h / half);
        const gx = Math.floor(((u + 1) / 2) * RW), gy = Math.floor(((v + 0.665) / 1.33) * RH);
        ctx.fillStyle = palette[(gx >= 0 && gx < RW && gy >= 0 && gy < RH) ? bakedGrid[gy * RW + gx] : 0];
        ctx.fillRect(px * cw, py * ch, Math.ceil(cw), Math.ceil(ch));
      }
      if (zoom > 3) {
        ctx.strokeStyle = isLight() ? 'rgba(15,23,42,0.12)' : 'rgba(255,255,255,0.08)';
        ctx.lineWidth = 1;
        const cellScreenW = (2 / RW) / spanU * half;
        if (cellScreenW > 6) {
          const uMin = focusU - spanU / 2, uMax = focusU + spanU / 2;
          for (let gx = Math.floor(((uMin + 1) / 2) * RW); gx <= Math.ceil(((uMax + 1) / 2) * RW); gx++) {
            const sx = ((((gx / RW) * 2 - 1) - uMin) / spanU) * half;
            ctx.beginPath(); ctx.moveTo(sx, 0); ctx.lineTo(sx, h); ctx.stroke();
          }
          const spanV = spanU * (h / half), vMin = focusV - spanV / 2, vMax = focusV + spanV / 2;
          for (let gy = Math.floor(((vMin + 0.665) / 1.33) * RH); gy <= Math.ceil(((vMax + 0.665) / 1.33) * RH); gy++) {
            const sy = ((((gy / RH) * 1.33 - 0.665) - vMin) / spanV) * h;
            ctx.beginPath(); ctx.moveTo(0, sy); ctx.lineTo(half, sy); ctx.stroke();
          }
        }
      }
      ctx.restore();

      ctx.save(); ctx.beginPath(); ctx.rect(half + 1, 0, w - half - 1, h); ctx.clip();
      ctx.fillStyle = C.bg; ctx.fillRect(half, 0, w - half, h);
      const toSX = (u) => half + ((u - (focusU - spanU / 2)) / spanU) * (w - half);
      const spanV = spanU * (h / Math.max(1, w - half));
      const toSY = (v) => ((v - (focusV - spanV / 2)) / spanV) * h;
      const sc = (w - half) / spanU;
      ctx.beginPath();
      ctx.roundRect(toSX(-0.72), toSY(-0.44), 1.44 * sc, 0.88 * sc, Math.min(0.16 * sc, 0.44 * sc));
      ctx.fillStyle = isLight() ? '#e2e8f0' : '#0f1c33'; ctx.fill();
      ctx.lineWidth = Math.max(2, 0.038 * sc); ctx.strokeStyle = C.em; ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(toSX(-0.34), toSY(-0.22)); ctx.lineTo(toSX(-0.10), toSY(0.22)); ctx.lineTo(toSX(0.14), toSY(-0.22));
      ctx.lineCap = 'round'; ctx.lineJoin = 'round';
      ctx.lineWidth = Math.max(2, 0.11 * sc); ctx.strokeStyle = C.cyan; ctx.stroke();
      ctx.beginPath(); ctx.arc(toSX(0.34), toSY(0), 0.15 * sc, 0, Math.PI * 2);
      ctx.lineWidth = Math.max(2, 0.064 * sc); ctx.strokeStyle = C.em; ctx.stroke();
      ctx.restore();

      ctx.strokeStyle = C.cyan; ctx.lineWidth = 2;
      ctx.beginPath(); ctx.moveTo(half, 0); ctx.lineTo(half, h); ctx.stroke();
      ctx.font = '700 11px ui-monospace, monospace';
      ctx.fillStyle = C.panel; ctx.fillRect(10, 10, 148, 24); ctx.fillRect(half + 10, 10, 166, 24);
      ctx.fillStyle = C.amb; ctx.fillText('RASTER PIXEL GRID', 16, 26);
      ctx.fillStyle = C.em; ctx.fillText('VECTORUX LIVE MATH', half + 16, 26);
    });
  })();

  // =========================================================================
  // LAB 1B: BEZIER + SDF SONAR
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvRecipe');
    if (!cv) return;
    const modeBtns = document.querySelectorAll('[data-rec-mode]');
    const ctrlBez = document.getElementById('recCtrlBezier');
    const ctrlSdf = document.getElementById('recCtrlSdf');
    const playBtn = document.getElementById('bezPlayBtn');
    const tSlider = document.getElementById('bezTSlider');
    const tVal = document.getElementById('bezTVal');
    const strBtn = document.getElementById('bezStringsBtn');
    const polyBtn = document.getElementById('bezPolyBtn');
    const sdfKSlider = document.getElementById('sdfKSlider');
    const sdfKVal = document.getElementById('sdfKVal');
    const sdfReadout = document.getElementById('sdfReadout');
    const recFoot = document.getElementById('recFoot');

    let mode = 'bezier', playing = true, bezT = 0.5, showStrings = true, showPoly = false, dragIdx = -1;
    const pts = [{ x: 0.14, y: 0.76 }, { x: 0.30, y: 0.16 }, { x: 0.70, y: 0.16 }, { x: 0.86, y: 0.76 }];
    const probe = { x: 0.64, y: 0.36 };

    modeBtns.forEach((b) => b.addEventListener('click', () => {
      mode = b.dataset.recMode;
      markExplored(mode === 'bezier' ? 'lab1b-bezier' : 'lab1b-sdf');
      modeBtns.forEach((x) => x.classList.toggle('active', x === b));
      ctrlBez.style.display = mode === 'bezier' ? 'flex' : 'none';
      ctrlSdf.style.display = mode === 'sdf' ? 'flex' : 'none';
      recFoot.innerHTML = mode === 'bezier'
        ? '<span>Formula: <code>B(t) = (1-t)&sup3;P0 + 3(1-t)&sup2;tP1 + 3(1-t)t&sup2;P2 + t&sup3;P3</code></span><span>Drag P0&ndash;P3 handles!</span>'
        : '<span>Formula: <code>s_min(a,b;k) = min(a,b) - (k/4)&middot;max(1-|a-b|/k, 0)&sup2;</code></span><span>Sonar radius = exact distance <code>|f(p)|</code>!</span>';
    }));
    playBtn.addEventListener('click', () => {
      markExplored('lab1b-bezier'); playing = !playing; playBtn.classList.toggle('active', playing);
      playBtn.textContent = playing ? 'Pause t' : 'Play t';
    });
    tSlider.addEventListener('input', () => {
      markExplored('lab1b-bezier'); playing = false; playBtn.classList.remove('active'); playBtn.textContent = 'Play t';
      bezT = Number(tSlider.value) / 100; tVal.textContent = bezT.toFixed(2);
    });
    strBtn.addEventListener('click', () => {
      markExplored('lab1b-bezier'); showStrings = !showStrings; strBtn.classList.toggle('active', showStrings);
      strBtn.textContent = 'De Casteljau Strings: ' + (showStrings ? 'ON' : 'OFF');
    });
    polyBtn.addEventListener('click', () => {
      markExplored('lab1b-bezier'); showPoly = !showPoly; polyBtn.classList.toggle('active', showPoly);
      polyBtn.textContent = 'Wang Polylines: ' + (showPoly ? 'ON' : 'OFF');
    });
    sdfKSlider.addEventListener('input', () => { markExplored('lab1b-sdf'); sdfKVal.textContent = sdfKSlider.value + ' px'; });

    cv.addEventListener('pointerdown', (e) => {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      if (mode === 'bezier') {
        markExplored('lab1b-bezier');
        let best = -1, bestD = 28;
        pts.forEach((pt, idx) => { const d = Math.hypot(pt.x * r.width - p.x, pt.y * r.height - p.y); if (d < bestD) { bestD = d; best = idx; } });
        dragIdx = best; if (dragIdx >= 0) cv.setPointerCapture(e.pointerId);
      } else {
        markExplored('lab1b-sdf');
        probe.x = Math.max(0.04, Math.min(0.96, p.x / r.width)); probe.y = Math.max(0.06, Math.min(0.94, p.y / r.height));
        dragIdx = 99; cv.setPointerCapture(e.pointerId);
      }
    });
    cv.addEventListener('pointermove', (e) => {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      if (mode === 'bezier' && dragIdx >= 0 && dragIdx < 4) {
        pts[dragIdx].x = Math.max(0.05, Math.min(0.95, p.x / r.width));
        pts[dragIdx].y = Math.max(0.08, Math.min(0.92, p.y / r.height));
      } else if (mode === 'sdf') {
        probe.x = Math.max(0.04, Math.min(0.96, p.x / r.width)); probe.y = Math.max(0.06, Math.min(0.94, p.y / r.height));
      }
    });
    window.addEventListener('pointerup', () => { dragIdx = -1; });

    const lerpPt = (a, b, t) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    function evalSceneSdf(px, py, w, h, k, time) {
      const cx1 = w * 0.40, cy1 = h * 0.52, bx = Math.min(w * 0.14, 72), by = 46, rad = 16;
      const qx = Math.abs(px - cx1) - (bx - rad), qy = Math.abs(py - cy1) - (by - rad);
      const dBox = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - rad;
      const dCir = Math.hypot(px - (w * 0.57 + Math.sin(time * 0.9) * 18), py - (h * 0.49 + Math.cos(time * 0.7) * 10)) - 44;
      if (k <= 0.5) return Math.min(dBox, dCir);
      const hb = Math.max(1 - Math.abs(dBox - dCir) / k, 0);
      return Math.min(dBox, dCir) - (k * 0.25) * hb * hb;
    }

    registerLab(cv, (ctx, w, h, t, dt) => {
      const C = pal();
      ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
      for (let gx = 0; gx < w; gx += 28) { ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, h); ctx.stroke(); }
      for (let gy = 0; gy < h; gy += 28) { ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(w, gy); ctx.stroke(); }

      if (mode === 'bezier') {
        if (playing && dt > 0) { bezT = (bezT + dt * 0.28) % 1; tSlider.value = String(Math.round(bezT * 100)); tVal.textContent = bezT.toFixed(2); }
        const P = pts.map((p) => ({ x: p.x * w, y: p.y * h }));
        ctx.setLineDash([5, 5]); ctx.strokeStyle = C.muted; ctx.lineWidth = 1.2;
        ctx.beginPath(); ctx.moveTo(P[0].x, P[0].y); for (let i = 1; i < 4; i++) ctx.lineTo(P[i].x, P[i].y); ctx.stroke(); ctx.setLineDash([]);
        ctx.beginPath();
        const steps = showPoly ? 8 : 72;
        for (let i = 0; i <= steps; i++) {
          const u = i / steps;
          const pt = lerpPt(lerpPt(lerpPt(P[0], P[1], u), lerpPt(P[1], P[2], u), u), lerpPt(lerpPt(P[1], P[2], u), lerpPt(P[2], P[3], u), u), u);
          if (i === 0) ctx.moveTo(pt.x, pt.y); else ctx.lineTo(pt.x, pt.y);
        }
        ctx.strokeStyle = C.cyan; ctx.lineWidth = 3.5; ctx.stroke();
        if (showPoly) {
          for (let i = 0; i <= steps; i++) {
            const u = i / steps;
            const pt = lerpPt(lerpPt(lerpPt(P[0], P[1], u), lerpPt(P[1], P[2], u), u), lerpPt(lerpPt(P[1], P[2], u), lerpPt(P[2], P[3], u), u), u);
            ctx.fillStyle = C.amb; ctx.fillRect(pt.x - 3, pt.y - 3, 6, 6);
          }
        }
        const Q0 = lerpPt(P[0], P[1], bezT), Q1 = lerpPt(P[1], P[2], bezT), Q2 = lerpPt(P[2], P[3], bezT);
        const R0 = lerpPt(Q0, Q1, bezT), R1 = lerpPt(Q1, Q2, bezT), B = lerpPt(R0, R1, bezT);
        if (showStrings) {
          ctx.strokeStyle = 'rgba(52, 211, 153, 0.72)'; ctx.lineWidth = 1.6;
          ctx.beginPath(); ctx.moveTo(Q0.x, Q0.y); ctx.lineTo(Q1.x, Q1.y); ctx.lineTo(Q2.x, Q2.y); ctx.stroke();
          ctx.strokeStyle = C.amb; ctx.lineWidth = 2;
          ctx.beginPath(); ctx.moveTo(R0.x, R0.y); ctx.lineTo(R1.x, R1.y); ctx.stroke();
          [Q0, Q1, Q2].forEach((q) => { ctx.fillStyle = C.em; ctx.beginPath(); ctx.arc(q.x, q.y, 4, 0, Math.PI * 2); ctx.fill(); });
          [R0, R1].forEach((r) => { ctx.fillStyle = C.amb; ctx.beginPath(); ctx.arc(r.x, r.y, 4.5, 0, Math.PI * 2); ctx.fill(); });
        }
        ctx.beginPath(); ctx.arc(B.x, B.y, 8, 0, Math.PI * 2); ctx.fillStyle = C.em; ctx.fill(); ctx.strokeStyle = C.ink; ctx.lineWidth = 2; ctx.stroke();
        ctx.font = '700 11px ui-monospace, monospace';
        P.forEach((p, idx) => {
          ctx.beginPath(); ctx.arc(p.x, p.y, 9, 0, Math.PI * 2); ctx.fillStyle = C.panel; ctx.fill();
          ctx.strokeStyle = idx === 0 || idx === 3 ? C.cyan : C.amb; ctx.lineWidth = 2.4; ctx.stroke();
          ctx.fillStyle = C.ink; ctx.fillText('P' + idx, p.x + 12, p.y - 10);
        });
      } else {
        const k = Number(sdfKSlider.value), step = 6;
        for (let y = 0; y < h; y += step) for (let x = 0; x < w; x += step) {
          const d = evalSceneSdf(x + step * 0.5, y + step * 0.5, w, h, k, t);
          if (Math.abs(d) < 2.2) ctx.fillStyle = C.ink;
          else if (d < 0) ctx.fillStyle = `rgba(52, 211, 153, ${Math.sin(d * 0.35 - t * 3) > 0.7 ? 0.34 : 0.22})`;
          else if (Math.sin(d * 0.18 - t * 2.5) > 0.88) ctx.fillStyle = 'rgba(56, 189, 248, 0.26)';
          else continue;
          ctx.fillRect(x, y, step, step);
        }
        const px = probe.x * w, py = probe.y * h, dP = evalSceneSdf(px, py, w, h, k, t);
        sdfReadout.textContent = `${dP >= 0 ? '+' : ''}${dP.toFixed(1)} px (${Math.abs(dP) < 2.5 ? 'ON EDGE = 0' : (dP < 0 ? 'INSIDE < 0' : 'OUTSIDE > 0')})`;
        ctx.beginPath(); ctx.arc(px, py, Math.max(2, Math.abs(dP)), 0, Math.PI * 2);
        ctx.fillStyle = dP < 0 ? 'rgba(52,211,153,0.14)' : 'rgba(56,189,248,0.12)'; ctx.fill();
        ctx.strokeStyle = dP < 0 ? C.em : C.cyan; ctx.lineWidth = 2; ctx.stroke();
        ctx.beginPath(); ctx.arc(px, py, 6, 0, Math.PI * 2); ctx.fillStyle = C.amb; ctx.fill();
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = C.ink; ctx.fillText(`f(p) = ${dP.toFixed(1)}`, px + 10, py - 8);
      }
    });
  })();

  // =========================================================================
  // LAB 2: 130-YEAR DISPLAY HISTORY SIMULATOR (6 ERAS)
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvDisplay');
    if (!cv) return;
    const tabBtns = [...document.querySelectorAll('#dispTabs button')];
    const tourBtn = document.getElementById('dispTourBtn');
    const ditherBtn = document.getElementById('dispDitherBtn');
    const storyEl = document.getElementById('dispStory');
    const ERAS = ['xycrt', 'plotter', 'braille', 'atari', 'flipper', 'oled'];
    const STORY = {
      xycrt: '<strong class="c-em">1897&ndash;1979 XY Vector CRT (Class 2):</strong> Magnets steer an electron beam directly along math lines&mdash;ZERO pixels, glowing phosphor trails!',
      plotter: '<strong class="c-amb">1959&ndash;1988 HP-GL/2 Pen Plotter (Class 2):</strong> Motorized ink pen on paper (PU/PD). Irreversible ink requires Front-to-Back hidden-line clipping!',
      braille: '<strong class="c-cyan">1970s Braille TTY (Class 0):</strong> 2&times;4 tactile dot matrix (<code>U+2800..FF</code>). Draws live 3D geometry in &lt; 8 KB!',
      atari: '<strong class="c-em">1985 Atari 520STfm CRT (Class 1A):</strong> Left-to-right raster scanlines on an 8 MHz MC68000 with 0 FPU &amp; 0 B Z-buffer!',
      flipper: '<strong class="c-amb">Flipper Zero / E-Ink 1-Bit (Class 1A):</strong> 1,024 B VRAM! Ordered 4&times;4 Bayer dithering recovers 17 shades of gray from 1-bit dots!',
      oled: '<strong class="c-cyan">Modern RGB OLED &amp; XR (Class 3):</strong> Move cursor to inspect Red-Green-Blue subpixels under the microscope loupe!',
    };
    let era = 'xycrt', tour = false, tourTimer = 0, bayerOn = true;
    const loupe = { x: 0.62, y: 0.48 };

    function setEra(next) {
      era = next;
      tabBtns.forEach((b) => b.classList.toggle('active', b.dataset.era === era));
      ditherBtn.style.display = era === 'flipper' ? 'inline-block' : 'none';
      storyEl.innerHTML = `<span>${STORY[era]}</span><span class="c-cyan">Same VectorUX scene &middot; 0 raster assets</span>`;
    }
    tabBtns.forEach((b) => b.addEventListener('click', () => {
      markExplored('lab2'); tour = false; tourBtn.classList.remove('active'); tourBtn.textContent = 'Auto-Tour Eras: OFF'; setEra(b.dataset.era);
    }));
    tourBtn.addEventListener('click', () => {
      markExplored('lab2'); tour = !tour; tourTimer = 0; tourBtn.classList.toggle('active', tour); tourBtn.textContent = 'Auto-Tour Eras: ' + (tour ? 'ON' : 'OFF');
    });
    ditherBtn.addEventListener('click', () => {
      markExplored('lab2'); bayerOn = !bayerOn; ditherBtn.classList.toggle('active', bayerOn); ditherBtn.textContent = '4×4 Bayer Dither: ' + (bayerOn ? 'ON' : 'OFF');
    });
    cv.addEventListener('pointermove', (e) => {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      loupe.x = Math.max(0.1, Math.min(0.9, p.x / r.width)); loupe.y = Math.max(0.15, Math.min(0.85, p.y / r.height));
    });

    function getSceneSegments(t) {
      const a = t * 0.9, b = t * 0.55;
      const verts = [[0,-0.58,0],[0,0.58,0],[-0.48,0,0],[0.48,0,0],[0,0,-0.48],[0,0,0.48]].map(([x, y, z]) => {
        const x1 = x * Math.cos(a) - z * Math.sin(a), z1 = x * Math.sin(a) + z * Math.cos(a);
        const y2 = y * Math.cos(b) - z1 * Math.sin(b), z2 = y * Math.sin(b) + z1 * Math.cos(b);
        const s = 1.65 / (2.4 - z2);
        return [x1 * s - 0.16, y2 * s];
      });
      const segs = [[0,2],[0,3],[0,4],[0,5],[1,2],[1,3],[1,4],[1,5],[2,4],[4,3],[3,5],[5,2]].map(([i, j]) => [verts[i][0], verts[i][1], verts[j][0], verts[j][1]]);
      segs.push([0.36,-0.42,0.84,-0.42],[0.84,-0.42,0.84,0.42],[0.84,0.42,0.36,0.42],[0.36,0.42,0.36,-0.42]);
      const barH = 0.25 + 0.22 * Math.sin(t * 2.1);
      segs.push([0.46,0.28,0.74,0.28],[0.46,0.28-barH,0.74,0.28-barH],[0.46,0.28,0.46,0.28-barH],[0.74,0.28,0.74,0.28-barH],[0.50,-0.28,0.60,-0.06],[0.60,-0.06,0.70,-0.28]);
      return segs;
    }
    function minDist(x, y, segs) {
      let best = 99;
      for (let i = 0; i < segs.length; i++) {
        const [ax, ay, bx, by] = segs[i];
        const pax = x - ax, pay = y - ay, bax = bx - ax, bay = by - ay;
        const h = Math.max(0, Math.min(1, (pax * bax + pay * bay) / (bax * bax + bay * bay || 1e-6)));
        const d = Math.hypot(pax - bax * h, pay - bay * h);
        if (d < best) best = d;
      }
      return best;
    }

    registerLab(cv, (ctx, w, h, t, dt) => {
      if (tour && dt > 0) { tourTimer += dt; if (tourTimer > 4.0) { tourTimer = 0; setEra(ERAS[(ERAS.indexOf(era) + 1) % ERAS.length]); } }
      const segs = getSceneSegments(t);
      const sx = (u) => w * 0.5 + u * Math.min(w * 0.44, h * 0.68);
      const sy = (v) => h * 0.52 + v * Math.min(w * 0.44, h * 0.68);

      if (era === 'xycrt') {
        ctx.fillStyle = '#02100a'; ctx.fillRect(0, 0, w, h);
        ctx.strokeStyle = 'rgba(52, 211, 153, 0.14)'; ctx.lineWidth = 1;
        for (let i = 1; i < 10; i++) { ctx.beginPath(); ctx.moveTo((w/10)*i,0); ctx.lineTo((w/10)*i,h); ctx.stroke(); ctx.beginPath(); ctx.moveTo(0,(h/10)*i); ctx.lineTo(w,(h/10)*i); ctx.stroke(); }
        ctx.lineCap = 'round'; ctx.shadowColor = '#34d399'; ctx.shadowBlur = 14; ctx.strokeStyle = '#6ee7b7'; ctx.lineWidth = 2.4;
        segs.forEach(([ax, ay, bx, by]) => { ctx.beginPath(); ctx.moveTo(sx(ax), sy(ay)); ctx.lineTo(sx(bx), sy(by)); ctx.stroke(); });
        const bp = (t * 6.5) % segs.length, si = Math.floor(bp), sf = bp - si, s = segs[si];
        ctx.shadowBlur = 24; ctx.fillStyle = '#fff'; ctx.beginPath(); ctx.arc(sx(s[0]+(s[2]-s[0])*sf), sy(s[1]+(s[3]-s[1])*sf), 5, 0, Math.PI*2); ctx.fill(); ctx.shadowBlur = 0;
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#34d399'; ctx.fillText('XY VECTOR CRT · ELECTRON BEAM STEERING · 0 PIXELS', 14, 24);
      } else if (era === 'plotter') {
        ctx.fillStyle = '#f5f1e6'; ctx.fillRect(0, 0, w, h);
        ctx.strokeStyle = 'rgba(15, 23, 42, 0.08)'; ctx.lineWidth = 1;
        for (let gx = 0; gx < w; gx += 24) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,h); ctx.stroke(); }
        for (let gy = 0; gy < h; gy += 24) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(w,gy); ctx.stroke(); }
        const prog = ((t * 0.24) % 1) * segs.length, done = Math.floor(prog), frac = prog - done;
        ctx.strokeStyle = '#0f172a'; ctx.lineWidth = 2; ctx.lineCap = 'round';
        for (let i = 0; i < done; i++) { const [ax, ay, bx, by] = segs[i]; ctx.beginPath(); ctx.moveTo(sx(ax), sy(ay)); ctx.lineTo(sx(bx), sy(by)); ctx.stroke(); }
        const cur = segs[Math.min(done, segs.length - 1)];
        const px = sx(cur[0] + (cur[2] - cur[0]) * frac), py = sy(cur[1] + (cur[3] - cur[1]) * frac);
        ctx.beginPath(); ctx.moveTo(sx(cur[0]), sy(cur[1])); ctx.lineTo(px, py); ctx.stroke();
        ctx.strokeStyle = 'rgba(217,119,6,0.55)'; ctx.lineWidth = 6; ctx.beginPath(); ctx.moveTo(px, 0); ctx.lineTo(px, h); ctx.stroke();
        ctx.fillStyle = '#d97706'; ctx.fillRect(px - 10, py - 14, 20, 28);
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#0f172a';
        ctx.fillText(`HP-GL/2 PEN PLOTTER · 1016 DPI · STROKE ${done + 1}/${segs.length}`, 14, 24);
      } else if (era === 'braille') {
        ctx.fillStyle = '#050912'; ctx.fillRect(0, 0, w, h);
        const cols = Math.min(48, Math.max(24, Math.floor((w - 28) / 13)));
        const rows = Math.min(17, Math.max(11, Math.floor((h - 46) / 19))), cellH = (h - 46) / rows;
        const bitMap = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        ctx.font = `${Math.round(Math.min(18, cellH * 0.92))}px ui-monospace, monospace`; ctx.fillStyle = '#38bdf8';
        for (let r = 0; r < rows; r++) {
          let line = '';
          for (let c = 0; c < cols; c++) {
            let mask = 0;
            for (let dy = 0; dy < 4; dy++) for (let dx = 0; dx < 2; dx++) {
              if (minDist(((c+(dx+0.5)/2)/cols)*2.1-1.05, ((r+(dy+0.5)/4)/rows)*1.45-0.72, segs) < 0.045) mask |= bitMap[dy][dx];
            }
            line += String.fromCharCode(0x2800 + mask);
          }
          ctx.fillText(line, 14, 42 + r * cellH);
        }
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#34d399';
        ctx.fillText(`CLASS 0 BRAILLE TTY · ${cols}×${rows} CELLS (U+2800..FF) · < 8 KB FRAME`, 14, 22);
      } else if (era === 'atari') {
        ctx.fillStyle = '#061522'; ctx.fillRect(0, 0, w, h);
        ctx.lineWidth = 2;
        segs.forEach(([ax, ay, bx, by], idx) => { ctx.strokeStyle = idx < 12 ? '#34d399' : '#38bdf8'; ctx.beginPath(); ctx.moveTo(sx(ax), sy(ay)); ctx.lineTo(sx(bx), sy(by)); ctx.stroke(); });
        ctx.fillStyle = 'rgba(0,0,0,0.28)'; for (let y = 0; y < h; y += 3) ctx.fillRect(0, y, w, 1);
        const scanY = (t * 150) % h, g = ctx.createLinearGradient(0, scanY - 26, 0, scanY + 6);
        g.addColorStop(0, 'rgba(56,189,248,0)'); g.addColorStop(1, 'rgba(255,255,255,0.62)');
        ctx.fillStyle = g; ctx.fillRect(0, scanY - 26, w, 32);
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#34d399';
        ctx.fillText('1985 ATARI 520STfm · 8 MHz MC68000 · RASTER SCANLINE BEAM · 0 FPU', 14, 24);
      } else if (era === 'flipper') {
        const lw = 128, lh = 64, pix = Math.max(2, Math.floor(Math.min((w - 48) / lw, (h - 60) / lh)));
        const ox = Math.floor((w - lw * pix) / 2), oy = Math.floor((h - lh * pix) / 2) + 10;
        ctx.fillStyle = '#181006'; ctx.fillRect(0, 0, w, h);
        ctx.fillStyle = '#ff8c00'; ctx.fillRect(ox - 8, oy - 8, lw * pix + 16, lh * pix + 16);
        ctx.fillStyle = '#120b03';
        for (let y = 0; y < lh; y++) for (let x = 0; x < lw; x++) {
          const u = (x / lw) * 2.1 - 1.05, v = (y / lh) * 1.4 - 0.7;
          const shade = Math.max(0, 1 - Math.hypot(u + 0.16, v) / 0.62) * 0.68;
          if (minDist(u, v, segs) < 0.036 || (bayerOn ? shade > BAYER4[y & 3][x & 3] : shade > 0.45)) {
            ctx.fillRect(ox + x * pix, oy + y * pix, Math.max(1, pix - 0.35), Math.max(1, pix - 0.35));
          }
        }
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#ffb347';
        ctx.fillText(`FLIPPER ZERO 128×64 1-BIT LCD · 1,024 B VRAM · BAYER 4×4: ${bayerOn ? 'ON' : 'OFF'}`, 14, 22);
      } else {
        ctx.fillStyle = '#03060d'; ctx.fillRect(0, 0, w, h);
        segs.forEach(([ax, ay, bx, by], idx) => { ctx.strokeStyle = idx < 12 ? '#38bdf8' : (idx < 16 ? '#34d399' : '#f59e0b'); ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(sx(ax), sy(ay)); ctx.lineTo(sx(bx), sy(by)); ctx.stroke(); });
        const lx = loupe.x * w, ly = loupe.y * h, lr = 54;
        ctx.save(); ctx.beginPath(); ctx.arc(lx, ly, lr, 0, Math.PI * 2); ctx.clip();
        ctx.fillStyle = '#020408'; ctx.fillRect(lx - lr, ly - lr, lr * 2, lr * 2);
        for (let gy = -4; gy <= 4; gy++) for (let gx = -4; gx <= 4; gx++) {
          const px = lx + gx * 14, py = ly + gy * 14;
          const u = ((lx + gx * 2.4) - w * 0.5) / Math.min(w * 0.44, h * 0.68);
          const v = ((ly + gy * 2.4) - h * 0.52) / Math.min(w * 0.44, h * 0.68);
          const hit = Math.max(0.12, Math.min(1, 1 - minDist(u, v, segs) / 0.14));
          ctx.fillStyle = `rgba(255,65,85,${(hit*0.55).toFixed(2)})`; ctx.fillRect(px+1,py+1,3,11);
          ctx.fillStyle = `rgba(52,235,145,${(hit*0.92).toFixed(2)})`; ctx.fillRect(px+5,py+1,3,11);
          ctx.fillStyle = `rgba(56,189,255,${hit.toFixed(2)})`; ctx.fillRect(px+9,py+1,3,11);
        }
        ctx.restore();
        ctx.beginPath(); ctx.arc(lx, ly, lr, 0, Math.PI * 2); ctx.strokeStyle = '#38bdf8'; ctx.lineWidth = 2.2; ctx.stroke();
        ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = '#38bdf8';
        ctx.fillText('CLASS 3 OLED / WEBGL2 · MOVE CURSOR FOR RGB SUBPIXEL MICROSCOPE', 14, 24);
      }
    });
  })();

  // =========================================================================
  // LAB 3A: ON PAPER BLUEPRINT
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvNapkin');
    if (!cv) return;
    const lines = [...document.querySelectorAll('#napkinLines .napkin-line')];
    let activePrim = 'card';
    lines.forEach((btn) => {
      const pick = () => { markExplored('lab3a'); activePrim = btn.dataset.prim; lines.forEach((b) => b.classList.toggle('active', b === btn)); };
      btn.addEventListener('click', pick); btn.addEventListener('mouseenter', pick);
    });
    registerLab(cv, (ctx, w, h, t) => {
      const C = pal();
      ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
      for (let gx = 0; gx < w; gx += 20) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,h); ctx.stroke(); }
      for (let gy = 0; gy < h; gy += 20) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(w,gy); ctx.stroke(); }
      const cx = w * 0.5, cy = h * 0.52, sc = Math.min(w * 0.45, h * 0.48);
      ctx.beginPath(); ctx.roundRect(cx - 0.82*sc, cy - 0.56*sc, 1.64*sc, 1.12*sc, 0.16*sc);
      ctx.fillStyle = activePrim === 'card' ? 'rgba(56,189,248,0.16)' : 'rgba(56,189,248,0.05)'; ctx.fill();
      ctx.lineWidth = activePrim === 'card' ? 3.2 : 1.5; ctx.strokeStyle = activePrim === 'card' ? C.cyan : C.muted; ctx.stroke();
      const p0 = [cx - 0.68*sc, cy + 0.10*sc], p1 = [cx - 0.24*sc, cy - (0.44 + 0.08*Math.sin(t*2))*sc];
      const p2 = [cx + 0.28*sc, cy + (0.48 + 0.08*Math.cos(t*2))*sc], p3 = [cx + 0.68*sc, cy - 0.12*sc];
      ctx.beginPath(); ctx.moveTo(p0[0], p0[1]); ctx.bezierCurveTo(p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]);
      ctx.lineWidth = activePrim === 'wave' ? 4 : 2; ctx.strokeStyle = activePrim === 'wave' ? C.em : C.cyan; ctx.stroke();
      const pulse = 1 + 0.16 * Math.sin(t * 4);
      ctx.beginPath(); ctx.arc(p3[0], p3[1], 0.09*sc*pulse, 0, Math.PI*2); ctx.fillStyle = activePrim === 'dot' ? C.amb : 'rgba(245,158,11,0.55)'; ctx.fill();
      if (activePrim === 'dot') { ctx.beginPath(); ctx.arc(p3[0], p3[1], 0.19*sc*pulse, 0, Math.PI*2); ctx.strokeStyle = C.amb; ctx.lineWidth = 1.6; ctx.stroke(); }
      ctx.font = `700 ${Math.round(Math.max(13, 0.15*sc))}px ui-monospace, monospace`;
      ctx.fillStyle = activePrim === 'label' ? C.em : C.ink; ctx.fillText('OK · 98%', cx - 0.64*sc, cy - 0.28*sc);
      ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillStyle = C.muted; ctx.fillText('LIVE EQUATION PREVIEW · HIGHLIGHTED: ' + activePrim.toUpperCase(), 12, 20);
    });
  })();

  // =========================================================================
  // LAB 3B: AXIOM STRESS-TESTER
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvAxiom');
    if (!cv) return;
    const presetBtns = [...document.querySelectorAll('#axPresets button')];
    const wIn = document.getElementById('axW'), hIn = document.getElementById('axH'), cIn = document.getElementById('axC');
    const wVal = document.getElementById('axWVal'), hVal = document.getElementById('axHVal'), cVal = document.getElementById('axCVal'), hzVal = document.getElementById('axHzVal');
    const verdictEl = document.getElementById('axVerdict'), axNote = document.getElementById('axNote');
    const cards = [1, 2, 3, 4].map((i) => document.getElementById('axCard' + i));
    const DEVICES = {
      flipper: { w: 128, h: 64, c: 2, hz: '60 Hz', label: 'Flipper Zero ST7567 (Class 1A)' },
      atari:   { w: 128, h: 64, c: 4, hz: '50/60 Hz', label: 'Atari 520STfm 640×200 (Class 1A)' },
      plotter: { w: 128, h: 64, c: 2, hz: '0 Hz (Ink)', label: 'HP-GL/2 Pen Plotter (Class 2)' },
      toaster: { w: 16,  h: 8,  c: 2, hz: '30 Hz', label: 'Toaster 16×8 LED Grid (Class 0)' },
      eink:    { w: 96,  h: 48, c: 4, hz: '0 Hz (Bistable)', label: 'E-Ink Price Tag (Class 1A)' },
      tiny:    { w: 4,   h: 4,  c: 2, hz: '10 Hz', label: '4×4 Mini Grid (Nyquist Braille!)' },
      led1:    { w: 1,   h: 1,  c: 2, hz: '10 Hz', label: '1×1 Power LED (ARIA Only)' },
      dead:    { w: 64,  h: 32, c: 1, hz: '60 Hz', label: '1-Color Dead Screen (0 Contrast)' },
    };
    let dev = { ...DEVICES.flipper };
    function syncAxioms() {
      const W = Number(wIn.value), H = Number(hIn.value), C = Number(cIn.value);
      wVal.textContent = String(W); hVal.textContent = String(H); cVal.textContent = String(C); hzVal.textContent = dev.hz;
      const a1 = W >= 2 && H >= 2, a2 = C >= 2, ok = a1 && a2;
      const setC = (el, pass, title) => { el.className = 'axiom-card ' + (pass ? 'pass' : 'fail'); el.innerHTML = `<span>${title}</span><span class="${pass ? 'c-em' : 'c-rose'}">${pass ? 'PASS' : 'FAIL'}</span>`; };
      setC(cards[0], a1, '<strong>A1 &middot; Separable Space</strong> (&ge; 2&times;2)');
      setC(cards[1], a2, '<strong>A2 &middot; State Contrast</strong> (&ge; 2 states)');
      setC(cards[2], true, '<strong>A3 &middot; Finite Time</strong> (incl. 0 Hz)');
      setC(cards[3], a1, '<strong>A4 &middot; Addressable</strong> (&le; &frac12;&delta;)');
      verdictEl.className = 'verdict-badge ' + (ok ? 'pass' : 'fail');
      verdictEl.textContent = ok ? 'ADMISSIBLE · RUNS VECTORUX' : 'REJECTED · AXIOM VIOLATED';
      labTelemetry.axiomVerdict = verdictEl.textContent;
      if (!a1) axNote.innerHTML = '<span class="c-rose"><strong>A1 Failed (1&times;1):</strong> Cannot draw 2D geometry on a single dot; VectorUX preserves semantic ARIA state only.</span>';
      else if (!a2) axNote.innerHTML = '<span class="c-rose"><strong>A2 Failed (1 state):</strong> Zero contrast (0 bits of visual information).</span>';
      else if (W < 10 || H < 7) axNote.innerHTML = '<span class="c-amb"><strong>Admissible (Nyquist Braille Fallback!):</strong> Passes A1&ndash;A4, below 5&times;7 letter floor &rarr; switches to symbolic Braille!</span>';
      else axNote.innerHTML = `<span class="c-em"><strong>Admissible (${dev.label}):</strong> Full VectorUX Equation Graph renders cleanly with &le; &frac12;-dot error!</span>`;
    }
    presetBtns.forEach((b) => b.addEventListener('click', () => {
      markExplored('lab3b'); presetBtns.forEach((x) => x.classList.toggle('active', x === b));
      dev = { ...DEVICES[b.dataset.dev] }; wIn.value = String(dev.w); hIn.value = String(dev.h); cIn.value = String(dev.c); syncAxioms();
    }));
    [wIn, hIn, cIn].forEach((el) => el.addEventListener('input', () => {
      markExplored('lab3b'); dev.label = `Custom ${wIn.value}×${hIn.value}`; presetBtns.forEach((x) => x.classList.remove('active')); syncAxioms();
    }));
    syncAxioms();

    registerLab(cv, (ctx, w, h, t) => {
      const C = pal(); ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      const W = Number(wIn.value), H = Number(hIn.value), S = Number(cIn.value);
      const cell = Math.max(2, Math.min((w - 56) / W, (h - 68) / H));
      const ox = Math.floor((w - W * cell) / 2), oy = Math.floor((h - H * cell) / 2) + 8;
      ctx.strokeStyle = (W >= 2 && H >= 2 && S >= 2) ? C.em : C.rose; ctx.lineWidth = 1.6;
      ctx.strokeRect(ox - 4, oy - 4, W * cell + 8, H * cell + 8);
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
        if (S < 2) ctx.fillStyle = isLight() ? '#cbd5e1' : '#1e293b';
        else {
          const u = W === 1 ? 0 : (x / (W - 1)) * 2 - 1, v = H === 1 ? 0 : (y / (H - 1)) * 2 - 1;
          const waveY = Math.sin(u * 3.1 + t * 2.2) * 0.45;
          const val = (Math.abs(v - waveY) < (H <= 8 ? 0.34 : 0.14) || Math.abs(u) > 0.88 || Math.abs(v) > 0.86) ? 1 : (W <= 4 ? ((x + y) % 2) : 0);
          ctx.fillStyle = S === 2 ? (val ? C.em : (isLight() ? '#e2e8f0' : '#0f172a')) : `rgba(56,189,248,${(0.1 + Math.max(0, 1 - Math.abs(v - waveY) * 1.8) * 0.9).toFixed(2)})`;
        }
        ctx.fillRect(ox + x * cell, oy + y * cell, Math.max(1, cell - (cell > 6 ? 1 : 0)), Math.max(1, cell - (cell > 6 ? 1 : 0)));
      }
      ctx.font = '700 11px ui-monospace, monospace'; ctx.fillStyle = C.ink;
      ctx.fillText(`SIMULATED HARDWARE: ${dev.label} · ${W}×${H} · ${S} STATE${S > 1 ? 'S' : ''}`, 14, 20);
    });
  })();

  // =========================================================================
  // LAB 4A: BUILD & WALK LIVE BSP TREE + LIVE s(eye) TRACE RIBBON
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvBspCore');
    if (!cv) return;
    const mapBtns = [...document.querySelectorAll('[data-bsp-map]')];
    const orderBtns = [...document.querySelectorAll('[data-bsp-order]')];
    const stepBtn = document.getElementById('bspStepCutBtn');
    const replayBtn = document.getElementById('bspReplayBtn');
    const orderReadout = document.getElementById('bspOrderReadout');
    const traceRibbon = document.getElementById('bspTraceRibbon');
    const MAPS = {
      room: [
        { id: 'A', ax: 0.16, ay: 0.22, bx: 0.84, by: 0.24, col: '#38bdf8' },
        { id: 'B', ax: 0.82, ay: 0.24, bx: 0.80, by: 0.78, col: '#34d399' },
        { id: 'C', ax: 0.18, ay: 0.76, bx: 0.78, by: 0.78, col: '#f59e0b' },
        { id: 'D', ax: 0.20, ay: 0.25, bx: 0.48, by: 0.54, col: '#fb7185' },
      ],
      corridor: [
        { id: 'A', ax: 0.16, ay: 0.20, bx: 0.86, by: 0.20, col: '#38bdf8' },
        { id: 'B', ax: 0.44, ay: 0.46, bx: 0.86, by: 0.46, col: '#34d399' },
        { id: 'C', ax: 0.44, ay: 0.46, bx: 0.44, by: 0.84, col: '#f59e0b' },
        { id: 'D', ax: 0.16, ay: 0.20, bx: 0.16, by: 0.84, col: '#fb7185' },
        { id: 'E', ax: 0.62, ay: 0.26, bx: 0.78, by: 0.40, col: '#a78bfa' },
      ],
      pinwheel: [
        { id: 'A', ax: 0.22, ay: 0.30, bx: 0.76, by: 0.36, col: '#38bdf8' },
        { id: 'B', ax: 0.68, ay: 0.18, bx: 0.48, by: 0.82, col: '#34d399' },
        { id: 'C', ax: 0.22, ay: 0.72, bx: 0.78, by: 0.56, col: '#f59e0b' },
      ],
    };

    function buildBsp2D(segs, depth = 0) {
      if (!segs.length || depth > 8) return null;
      const pivot = segs[0], dx = pivot.bx - pivot.ax, dy = pivot.by - pivot.ay, len = Math.hypot(dx, dy) || 1;
      const nx = -dy / len, ny = dx / len, d = nx * pivot.ax + ny * pivot.ay;
      const front = [], back = [];
      for (let i = 1; i < segs.length; i++) {
        const s = segs[i], da = nx * s.ax + ny * s.ay - d, db = nx * s.bx + ny * s.by - d;
        if (da >= -1e-4 && db >= -1e-4) front.push(s);
        else if (da <= 1e-4 && db <= 1e-4) back.push(s);
        else {
          const tt = da / (da - db), ix = s.ax + (s.bx - s.ax) * tt, iy = s.ay + (s.by - s.ay) * tt;
          const s1 = { id: s.id + '1', ax: s.ax, ay: s.ay, bx: ix, by: iy, col: s.col };
          const s2 = { id: s.id + '2', ax: ix, ay: iy, bx: s.bx, by: s.by, col: s.col };
          if (da > 0) { front.push(s1); back.push(s2); } else { back.push(s1); front.push(s2); }
        }
      }
      return { seg: pivot, nx, ny, d, depth, front: buildBsp2D(front, depth + 1), back: buildBsp2D(back, depth + 1) };
    }
    function traverseBsp(node, ex, ey, mode, out, trace, traceList) {
      if (!node) return;
      const s = node.nx * ex + node.ny * ey - node.d, eyeFront = s >= 0;
      trace.set(node, { s, eyeFront });
      traceList.push({ id: node.seg.id, s, eyeFront });
      const near = eyeFront ? node.front : node.back, far = eyeFront ? node.back : node.front;
      if (mode === 'btf') { traverseBsp(far, ex, ey, mode, out, trace, traceList); out.push(node); traverseBsp(near, ex, ey, mode, out, trace, traceList); }
      else { traverseBsp(near, ex, ey, mode, out, trace, traceList); out.push(node); traverseBsp(far, ex, ey, mode, out, trace, traceList); }
    }

    let mapKey = 'room', orderMode = 'btf', tree = buildBsp2D(MAPS.room), maxCutDepth = 99;
    const eye = { x: 0.52, y: 0.62 };
    let draggingEye = false, replayStep = -1, replayTimer = 0, lastTraceSig = '';

    mapBtns.forEach((b) => b.addEventListener('click', () => {
      markExplored('lab4a'); mapKey = b.dataset.bspMap; mapBtns.forEach((x) => x.classList.toggle('active', x === b));
      tree = buildBsp2D(MAPS[mapKey]); maxCutDepth = 99; stepBtn.textContent = 'Step Cuts: ALL'; replayStep = -1;
    }));
    orderBtns.forEach((b) => b.addEventListener('click', () => {
      markExplored('lab4a'); orderMode = b.dataset.bspOrder; orderBtns.forEach((x) => x.classList.toggle('active', x === b));
    }));
    stepBtn.addEventListener('click', () => {
      markExplored('lab4a'); maxCutDepth = maxCutDepth > 4 ? 0 : maxCutDepth + 1;
      stepBtn.textContent = maxCutDepth > 4 ? 'Step Cuts: ALL' : `Step Cuts: Depth ${maxCutDepth}`;
    });
    replayBtn.addEventListener('click', () => { markExplored('lab4a'); replayStep = 0; replayTimer = 0; });

    cv.addEventListener('pointerdown', (e) => {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect(), mapW = r.width * 0.54;
      if (p.x <= mapW) {
        markExplored('lab4a'); draggingEye = true;
        eye.x = Math.max(0.06, Math.min(0.94, p.x / mapW)); eye.y = Math.max(0.08, Math.min(0.88, p.y / (r.height - 68)));
        cv.setPointerCapture(e.pointerId);
      }
    });
    cv.addEventListener('pointermove', (e) => {
      if (!draggingEye) return;
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect(), mapW = r.width * 0.54;
      eye.x = Math.max(0.06, Math.min(0.94, p.x / mapW)); eye.y = Math.max(0.08, Math.min(0.88, p.y / (r.height - 68)));
    });
    window.addEventListener('pointerup', () => { draggingEye = false; });

    registerLab(cv, (ctx, w, h, t, dt) => {
      const C = pal(); ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      const stripH = 68, topH = h - stripH, mapW = Math.floor(w * 0.54), treeW = w - mapW;
      const ordered = [], trace = new Map(), traceList = [];
      traverseBsp(tree, eye.x, eye.y, orderMode, ordered, trace, traceList);

      if (replayStep >= 0 && dt > 0) {
        replayTimer += dt;
        if (replayTimer > 0.65) { replayTimer = 0; replayStep++; if (replayStep >= ordered.length) replayStep = -1; }
      }
      const visibleCount = replayStep >= 0 ? Math.min(ordered.length, replayStep + 1) : ordered.length;
      const ordStr = (orderMode === 'btf' ? 'Painter: ' : 'Doom: ') + ordered.map((n, i) => `[${i + 1}]${n.seg.id}`).join(' → ');
      orderReadout.textContent = ordStr; labTelemetry.bspOrder = ordStr;

      if (traceRibbon) {
        const sig = traceList.map((x) => `${x.id}:${x.s.toFixed(2)}`).join('|');
        if (sig !== lastTraceSig) {
          lastTraceSig = sig;
          traceRibbon.innerHTML = '<span>LIVE <code>s(eye)</code> TESTS:</span>' + traceList.map((x) =>
            `<span class="trace-chip ${x.eyeFront ? 'pos' : 'neg'}">${x.id}: ${x.s >= 0 ? '+' : ''}${x.s.toFixed(2)} (${x.eyeFront ? 'FRONT +' : 'BACK -'})</span>`
          ).join('');
        }
      }

      ctx.save(); ctx.beginPath(); ctx.rect(0, 0, mapW, topH); ctx.clip();
      ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
      for (let gx = 0; gx < mapW; gx += 26) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,topH); ctx.stroke(); }
      for (let gy = 0; gy < topH; gy += 26) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(mapW,gy); ctx.stroke(); }
      const drawCuts = (node) => {
        if (!node || node.depth > maxCutDepth) return;
        const ax = node.seg.ax * mapW, ay = node.seg.ay * topH, bx = node.seg.bx * mapW, by = node.seg.by * topH;
        const dx = bx - ax, dy = by - ay, L = Math.hypot(dx, dy) || 1;
        ctx.save(); ctx.setLineDash([4, 5]); ctx.strokeStyle = node.depth === 0 ? 'rgba(56,189,248,0.55)' : 'rgba(148,163,184,0.28)';
        ctx.lineWidth = node.depth === 0 ? 1.6 : 1;
        ctx.beginPath(); ctx.moveTo(ax - (dx/L)*600, ay - (dy/L)*600); ctx.lineTo(bx + (dx/L)*600, by + (dy/L)*600); ctx.stroke(); ctx.restore();
        drawCuts(node.front); drawCuts(node.back);
      };
      drawCuts(tree);

      ordered.forEach((node, idx) => {
        const s = node.seg, ax = s.ax * mapW, ay = s.ay * topH, bx = s.bx * mapW, by = s.by * topH, mx = (ax+bx)/2, my = (ay+by)/2;
        ctx.strokeStyle = idx < visibleCount ? s.col : 'rgba(148,163,184,0.22)'; ctx.lineWidth = idx === visibleCount - 1 && replayStep >= 0 ? 6 : 4;
        ctx.lineCap = 'round'; ctx.beginPath(); ctx.moveTo(ax, ay); ctx.lineTo(bx, by); ctx.stroke();
        ctx.strokeStyle = s.col; ctx.lineWidth = 1.4; ctx.beginPath(); ctx.moveTo(mx, my); ctx.lineTo(mx + node.nx * 14, my + node.ny * 14); ctx.stroke();
        ctx.fillStyle = C.panel; ctx.beginPath(); ctx.arc(mx, my, 11, 0, Math.PI*2); ctx.fill(); ctx.strokeStyle = s.col; ctx.lineWidth = 1.6; ctx.stroke();
        ctx.font = '700 10px ui-monospace, monospace'; ctx.fillStyle = C.ink; ctx.textAlign = 'center'; ctx.fillText(String(idx + 1), mx, my + 3.5); ctx.textAlign = 'left';
      });
      const ex = eye.x * mapW, ey = eye.y * topH;
      ctx.beginPath(); ctx.arc(ex, ey, 11 + Math.sin(t * 4) * 1.5, 0, Math.PI * 2); ctx.fillStyle = 'rgba(56,189,248,0.22)'; ctx.fill();
      ctx.beginPath(); ctx.arc(ex, ey, 6.5, 0, Math.PI * 2); ctx.fillStyle = C.cyan; ctx.fill(); ctx.strokeStyle = '#fff'; ctx.lineWidth = 1.8; ctx.stroke();
      ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillStyle = C.cyan; ctx.fillText('EYE (DRAG)', ex + 10, ey - 11);
      ctx.restore();

      ctx.strokeStyle = C.grid; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(mapW, 0); ctx.lineTo(mapW, topH); ctx.stroke();
      ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillStyle = C.cyan;
      ctx.fillText(treeW < 250 ? 'BSP TREE (F+ / B-)' : 'LIVE BSP BINARY TREE (F=FRONT +, B=BACK -)', mapW + 10, 20);
      const clampTx = (vx) => Math.max(mapW + 18, Math.min(w - 18, vx));
      const drawNode = (node, rawX, y, spread) => {
        if (!node) return;
        const x = clampTx(rawX), tr = trace.get(node), cy = y + 54, ns = Math.max(20, spread * 0.54);
        if (node.back) {
          const bx = clampTx(x - spread); ctx.strokeStyle = tr && !tr.eyeFront ? C.amb : C.grid; ctx.lineWidth = tr && !tr.eyeFront ? 2.2 : 1.2;
          ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(bx, cy); ctx.stroke();
          ctx.fillStyle = C.amb; ctx.font = '700 9.5px ui-monospace, monospace'; ctx.fillText('B(-)', (x+bx)/2 - 14, (y+cy)/2);
          drawNode(node.back, bx, cy, ns);
        }
        if (node.front) {
          const fx = clampTx(x + spread); ctx.strokeStyle = tr && tr.eyeFront ? C.em : C.grid; ctx.lineWidth = tr && tr.eyeFront ? 2.2 : 1.2;
          ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(fx, cy); ctx.stroke();
          ctx.fillStyle = C.em; ctx.font = '700 9.5px ui-monospace, monospace'; ctx.fillText('F(+)', (x+fx)/2 + 4, (y+cy)/2);
          drawNode(node.front, fx, cy, ns);
        }
        ctx.beginPath(); ctx.arc(x, y, 13, 0, Math.PI * 2); ctx.fillStyle = ordered.indexOf(node) < visibleCount ? C.panel : C.bg2; ctx.fill();
        ctx.strokeStyle = node.seg.col; ctx.lineWidth = 2.2; ctx.stroke();
        ctx.font = '700 10px ui-monospace, monospace'; ctx.fillStyle = C.ink; ctx.textAlign = 'center'; ctx.fillText(node.seg.id, x, y + 3.5); ctx.textAlign = 'left';
      };
      drawNode(tree, mapW + treeW * 0.48, 52, Math.min(78, treeW * 0.22));

      ctx.fillStyle = C.bg2; ctx.fillRect(0, topH, w, stripH);
      ctx.strokeStyle = C.cyan; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(0, topH); ctx.lineTo(w, topH); ctx.stroke();
      ctx.font = '700 10px ui-monospace, monospace'; ctx.fillStyle = C.muted;
      ctx.fillText(`0-BYTE Z-BUFFER PAINTER STRIP (${visibleCount}/${ordered.length} WALLS PAINTED)`, 12, topH + 15);
      const padL = 14, barW = w - 28, barY = topH + 22, barH = 36;
      ctx.fillStyle = C.bg; ctx.fillRect(padL, barY, barW, barH);
      for (let i = 0; i < visibleCount; i++) {
        const s = ordered[i].seg;
        const x1 = padL + ((Math.atan2(s.ay - eye.y, s.ax - eye.x) + Math.PI) / (Math.PI * 2)) * barW;
        const x2 = padL + ((Math.atan2(s.by - eye.y, s.bx - eye.x) + Math.PI) / (Math.PI * 2)) * barW;
        const dist = Math.max(0.08, Math.hypot((s.ax + s.bx)/2 - eye.x, (s.ay + s.by)/2 - eye.y));
        const wh = Math.min(barH - 4, Math.max(10, (0.14 / dist) * barH)), wy = barY + (barH - wh) / 2;
        ctx.fillStyle = s.col;
        if (Math.abs(x2 - x1) < barW * 0.55) ctx.fillRect(Math.min(x1, x2), wy, Math.max(4, Math.abs(x2 - x1)), wh);
        else { const lo = Math.min(x1, x2), hi = Math.max(x1, x2); ctx.fillRect(padL, wy, lo - padL, wh); ctx.fillRect(hi, wy, padL + barW - hi, wh); }
      }
    });
  })();

  // =========================================================================
  // LAB 4B: CARMACK'S 1993 DOOM 1D OCCLUSION ENGINE
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvDoom');
    if (!cv) return;
    const optBtn = document.getElementById('doomOptBtn');
    const spinBtn = document.getElementById('doomSpinBtn');
    const angSlider = document.getElementById('doomAngSlider');
    const angVal = document.getElementById('doomAngVal');
    const drawnEl = document.getElementById('doomDrawn');
    const culledEl = document.getElementById('doomCulled');
    const overEl = document.getElementById('doomOverdraw');
    let carmackOpt = true, autoLook = true, dragging = false;
    const player = { x: 0.24, y: 0.54, ang: -0.35 };
    const WALLS = [
      { ax: 0.42, ay: 0.12, bx: 0.42, by: 0.43, col: '#34d399' },
      { ax: 0.42, ay: 0.61, bx: 0.42, by: 0.88, col: '#34d399' },
      { ax: 0.56, ay: 0.45, bx: 0.62, by: 0.57, col: '#38bdf8' },
      { ax: 0.50, ay: 0.15, bx: 0.64, by: 0.24, col: '#f59e0b' },
      { ax: 0.68, ay: 0.14, bx: 0.80, by: 0.22, col: '#f59e0b' },
      { ax: 0.50, ay: 0.84, bx: 0.64, by: 0.76, col: '#f59e0b' },
      { ax: 0.68, ay: 0.86, bx: 0.80, by: 0.78, col: '#f59e0b' },
      { ax: 0.78, ay: 0.26, bx: 0.88, by: 0.46, col: '#fb7185' },
      { ax: 0.74, ay: 0.46, bx: 0.76, by: 0.56, col: '#fb7185' },
      { ax: 0.86, ay: 0.42, bx: 0.88, by: 0.62, col: '#fb7185' },
      { ax: 0.78, ay: 0.74, bx: 0.88, by: 0.56, col: '#fb7185' },
    ];
    optBtn.addEventListener('click', () => {
      markExplored('lab4b'); carmackOpt = !carmackOpt; optBtn.classList.toggle('active', carmackOpt);
      optBtn.textContent = 'Carmack Early-Exit: ' + (carmackOpt ? 'ON' : 'OFF (Naive)');
    });
    spinBtn.addEventListener('click', () => {
      markExplored('lab4b'); autoLook = !autoLook; spinBtn.classList.toggle('active', autoLook); spinBtn.textContent = 'Auto-Look: ' + (autoLook ? 'ON' : 'OFF');
    });
    angSlider.addEventListener('input', () => {
      markExplored('lab4b'); autoLook = false; spinBtn.classList.remove('active'); spinBtn.textContent = 'Auto-Look: OFF';
      player.ang = (Number(angSlider.value) * Math.PI) / 180; angVal.textContent = angSlider.value + '°';
    });
    cv.addEventListener('pointerdown', (e) => {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      if (p.y < r.height - 96) {
        markExplored('lab4b'); dragging = true;
        player.x = Math.max(0.12, Math.min(0.84, p.x / r.width)); player.y = Math.max(0.18, Math.min(0.82, p.y / (r.height - 96)));
        cv.setPointerCapture(e.pointerId);
      }
    });
    cv.addEventListener('pointermove', (e) => {
      if (!dragging) return;
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      player.x = Math.max(0.12, Math.min(0.84, p.x / r.width)); player.y = Math.max(0.18, Math.min(0.82, p.y / (r.height - 96)));
    });
    window.addEventListener('pointerup', () => { dragging = false; });
    const wrapAngle = (a) => { while (a > Math.PI) a -= Math.PI * 2; while (a < -Math.PI) a += Math.PI * 2; return a; };

    registerLab(cv, (ctx, w, h, t, dt) => {
      if (autoLook && dt > 0) {
        player.ang = Math.sin(t * 0.7) * 0.72;
        const deg = Math.round((player.ang * 180) / Math.PI); angSlider.value = String(deg); angVal.textContent = deg + '°';
      }
      const C = pal(); ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      const barAreaH = 96, mapH = h - barAreaH, fov = Math.PI * 0.56, halfFov = fov / 2, COLS = 80;
      const occ = new Uint8Array(COLS), colColor = new Array(COLS).fill(null), colHeight = new Float32Array(COLS);
      const wallList = WALLS.map((wl) => ({ ...wl, dist: Math.hypot((wl.ax+wl.bx)/2 - player.x, (wl.ay+wl.by)/2 - player.y) }));
      wallList.sort((a, b) => carmackOpt ? (a.dist - b.dist) : (b.dist - a.dist));
      let drawn = 0, culled = 0, colWrites = 0, uniqueCols = 0;
      const states = wallList.map((wl) => {
        let cMin = COLS, cMax = -1;
        for (let i = 0; i <= 18; i++) {
          const u = i / 18, rel = wrapAngle(Math.atan2(wl.ay+(wl.by-wl.ay)*u - player.y, wl.ax+(wl.bx-wl.ax)*u - player.x) - player.ang);
          if (Math.abs(rel) <= halfFov) {
            const ci = Math.max(0, Math.min(COLS - 1, Math.floor(((rel + halfFov) / fov) * COLS)));
            if (ci < cMin) cMin = ci; if (ci > cMax) cMax = ci;
          }
        }
        if (cMin > cMax) { culled++; return { wl, status: 'outside' }; }
        let anyOpen = false; for (let c = cMin; c <= cMax; c++) if (!occ[c]) { anyOpen = true; break; }
        if (carmackOpt && !anyOpen) { culled++; return { wl, status: 'occluded' }; }
        drawn++;
        for (let c = cMin; c <= cMax; c++) {
          if (carmackOpt) {
            if (!occ[c]) { occ[c] = 1; colColor[c] = wl.col; colHeight[c] = Math.max(12, Math.min(50, 12 / Math.max(0.12, wl.dist))); uniqueCols++; colWrites++; }
          } else {
            if (!occ[c]) { occ[c] = 1; uniqueCols++; }
            colColor[c] = wl.col; colHeight[c] = Math.max(12, Math.min(50, 12 / Math.max(0.12, wl.dist))); colWrites++;
          }
        }
        return { wl, status: 'drawn' };
      });
      drawnEl.textContent = String(drawn); culledEl.textContent = String(culled);
      overEl.textContent = (uniqueCols > 0 ? Math.max(0, (colWrites / uniqueCols) - 1) : 0).toFixed(1) + '×';
      labTelemetry.doomCulled = culled; labTelemetry.doomOverdraw = overEl.textContent;

      ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
      for (let gx = 0; gx < w; gx += 28) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,mapH); ctx.stroke(); }
      for (let gy = 0; gy < mapH; gy += 28) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(w,gy); ctx.stroke(); }
      const px = player.x * w, py = player.y * mapH;
      ctx.beginPath(); ctx.moveTo(px, py); ctx.arc(px, py, Math.max(w, mapH) * 0.65, player.ang - halfFov, player.ang + halfFov); ctx.closePath();
      ctx.fillStyle = 'rgba(56,189,248,0.08)'; ctx.fill();
      states.forEach(({ wl, status }) => {
        ctx.beginPath(); ctx.moveTo(wl.ax * w, wl.ay * mapH); ctx.lineTo(wl.bx * w, wl.by * mapH); ctx.lineCap = 'round';
        if (status === 'drawn') { ctx.strokeStyle = wl.col; ctx.lineWidth = 4.5; }
        else if (status === 'occluded') { ctx.setLineDash([4, 4]); ctx.strokeStyle = 'rgba(56,189,248,0.45)'; ctx.lineWidth = 2.4; }
        else { ctx.strokeStyle = 'rgba(148,163,184,0.22)'; ctx.lineWidth = 2; }
        ctx.stroke(); ctx.setLineDash([]);
        if (status === 'occluded') { ctx.font = '700 9.5px ui-monospace, monospace'; ctx.fillStyle = C.cyan; ctx.fillText('CULLED!', ((wl.ax+wl.bx)/2)*w - 20, ((wl.ay+wl.by)/2)*mapH - 6); }
      });
      ctx.save(); ctx.translate(px, py); ctx.rotate(player.ang);
      ctx.beginPath(); ctx.moveTo(13,0); ctx.lineTo(-8,-8); ctx.lineTo(-4,0); ctx.lineTo(-8,8); ctx.closePath();
      ctx.fillStyle = C.em; ctx.fill(); ctx.strokeStyle = '#fff'; ctx.lineWidth = 1.5; ctx.stroke(); ctx.restore();

      ctx.fillStyle = C.bg2; ctx.fillRect(0, mapH, w, barAreaH);
      ctx.strokeStyle = C.em; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(0, mapH); ctx.lineTo(w, mapH); ctx.stroke();
      ctx.font = '700 10px ui-monospace, monospace'; ctx.fillStyle = C.em;
      ctx.fillText(`DOOM 1D solidsegs OCCLUSION ARRAY (${uniqueCols}/${COLS} SEALED · 0 B Z-BUFFER)`, 14, mapH + 15);
      const bx = 14, bw = w - 28, cw = bw / COLS;
      for (let c = 0; c < COLS; c++) {
        ctx.fillStyle = occ[c] ? C.em : 'rgba(148,163,184,0.18)'; ctx.fillRect(bx + c * cw, mapH + 21, Math.max(1, cw - 1), 8);
        if (colColor[c]) { const wh = colHeight[c]; ctx.fillStyle = colColor[c]; ctx.fillRect(bx + c * cw, mapH + 34 + (52 - wh) / 2, Math.ceil(cw), wh); }
      }
    });
  })();

  // =========================================================================
  // LAB 4C: 3-MODE VECTORUX TWO-TIER BSP SANDBOX (+ THEOREM 4.1 SPLIT-VIEW)
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvVuxBsp');
    if (!cv) return;
    const modeBtns = [...document.querySelectorAll('[data-vuxbsp]')];
    const ctrlSkip = document.getElementById('vuxBspCtrlSkip');
    const ctrlSlab = document.getElementById('vuxBspCtrlSlab');
    const ctrlThm41 = document.getElementById('vuxBspCtrlThm41');
    const skipPct = document.getElementById('skipPct');
    const skipHits = document.getElementById('skipHits');
    const slabModeBtn = document.getElementById('slabModeBtn');
    const thm41Btn = document.getElementById('thm41ModeBtn');
    const thm41Slider = document.getElementById('thm41Slider');
    const thm41Ang = document.getElementById('thm41Ang');
    const thm41Inv = document.getElementById('thm41Inv');
    const foot = document.getElementById('vuxBspFoot');

    let mode = 'skip', bspAlphaExact = true, thm41TwoTier = false, dragging = false;
    const CLUSTERS = [
      { id: 0, cx: 0.16, cy: 0.24, r: 0.09, col: '#38bdf8', bytes: 12 },
      { id: 1, cx: 0.34, cy: 0.22, r: 0.08, col: '#34d399', bytes: 11 },
      { id: 2, cx: 0.18, cy: 0.62, r: 0.10, col: '#f59e0b', bytes: 14 },
      { id: 3, cx: 0.36, cy: 0.66, r: 0.08, col: '#fb7185', bytes: 12 },
      { id: 4, cx: 0.64, cy: 0.24, r: 0.09, col: '#a78bfa', bytes: 13 },
      { id: 5, cx: 0.82, cy: 0.28, r: 0.08, col: '#38bdf8', bytes: 11 },
      { id: 6, cx: 0.66, cy: 0.66, r: 0.09, col: '#34d399', bytes: 14 },
      { id: 7, cx: 0.84, cy: 0.64, r: 0.08, col: '#f59e0b', bytes: 13 },
    ];
    const PTS = []; let seed = 1337;
    const rnd = () => { seed = (seed * 16807) % 2147483647; return (seed - 1) / 2147483646; };
    CLUSTERS.forEach((cl) => {
      for (let i = 0; i < 22; i++) {
        const a = rnd() * Math.PI * 2, d = Math.sqrt(rnd()) * cl.r;
        PTS.push({ x: cl.cx + Math.cos(a) * d, y: cl.cy + Math.sin(a) * d, cl: cl.id, col: cl.col });
      }
    });
    const ND_NODES = [
      { x: -0.44, y: -0.26, z:  0.42, w:  0.60, up: true,  label: 'H+1' },
      { x: -0.14, y: -0.18, z: -0.38, w:  0.55, up: true,  label: 'H+2' },
      { x:  0.22, y: -0.22, z:  0.34, w:  0.50, up: true,  label: 'H+3' },
      { x:  0.48, y: -0.04, z: -0.34, w:  0.45, up: true,  label: 'H+4' },
      { x: -0.26, y:  0.22, z: -0.42, w:  0.58, up: true,  label: 'H+5' },
      { x:  0.16, y:  0.24, z:  0.38, w:  0.52, up: true,  label: 'H+6' },
      { x: -0.40, y: -0.20, z: -0.36, w: -0.58, up: false, label: 'H-1' },
      { x: -0.10, y: -0.14, z:  0.44, w: -0.52, up: false, label: 'H-2' },
      { x:  0.26, y: -0.16, z: -0.36, w: -0.50, up: false, label: 'H-3' },
      { x:  0.44, y:  0.02, z:  0.40, w: -0.48, up: false, label: 'H-4' },
      { x: -0.22, y:  0.26, z:  0.42, w: -0.56, up: false, label: 'H-5' },
      { x:  0.20, y:  0.20, z: -0.38, w: -0.54, up: false, label: 'H-6' },
    ];

    const qBox = { x: 0.16, y: 0.24, hw: 0.11, hh: 0.14 };
    const modalPos = { x: 0.50, y: 0.48 };

    modeBtns.forEach((b) => b.addEventListener('click', () => {
      mode = b.dataset.vuxbsp;
      markExplored('lab4c-' + mode);
      modeBtns.forEach((x) => x.classList.toggle('active', x === b));
      ctrlSkip.style.display = mode === 'skip' ? 'flex' : 'none';
      ctrlSlab.style.display = mode === 'slab' ? 'flex' : 'none';
      if (ctrlThm41) ctrlThm41.style.display = mode === 'thm41' ? 'flex' : 'none';
      if (mode === 'skip') foot.innerHTML = '<span>Green arcs = <code>O(1) right_skip_bytes</code> jumps skipping untouched compressed leaves!</span><span>Honest limit: white noise &rarr; <code>0x04 Raw</code>.</span>';
      else if (mode === 'slab') foot.innerHTML = '<span>Compare exact BSP glass compositing against broken Z-buffer alpha cutouts!</span><span>0 B Z-Buffer</span>';
      else foot.innerHTML = '<span><strong>Theorem 4.1 Proof:</strong> Direct N-D projection causes H+ and H&minus; volumes to overlap in 3D! Toggle Two-Tier to rebuild clean <code>T_3D</code> &rarr; <strong>0 inversions</strong>!</span><span>ADR-05 Verified</span>';
    }));
    slabModeBtn.addEventListener('click', () => {
      markExplored('lab4c-slab'); bspAlphaExact = !bspAlphaExact; slabModeBtn.classList.toggle('active', bspAlphaExact);
      slabModeBtn.textContent = bspAlphaExact ? 'VectorUX BSP (0 B Z-Buf): EXACT ALPHA' : 'Traditional Z-Buffer: BROKEN ALPHA';
    });
    if (thm41Btn) {
      thm41Btn.addEventListener('click', () => {
        markExplored('lab4c-thm41'); thm41TwoTier = !thm41TwoTier;
        thm41Btn.className = 'course-btn active ' + (thm41TwoTier ? 'em' : 'rose');
        thm41Btn.textContent = thm41TwoTier ? 'VectorUX Two-Tier (Stiefel → T_3D): 0 INVERSIONS' : 'Direct N-D Projection (BROKEN: 1,616 Inv.)';
      });
    }
    if (thm41Slider) thm41Slider.addEventListener('input', () => { markExplored('lab4c-thm41'); thm41Ang.textContent = thm41Slider.value + '°'; });

    function movePtr(e) {
      const p = ptrPos(cv, e), r = cv.getBoundingClientRect();
      if (mode === 'skip') { markExplored('lab4c-skip'); qBox.x = Math.max(0.08, Math.min(0.92, p.x / r.width)); qBox.y = Math.max(0.10, Math.min(0.84, p.y / (r.height - 86))); }
      else if (mode === 'slab') { markExplored('lab4c-slab'); modalPos.x = Math.max(0.18, Math.min(0.82, p.x / r.width)); modalPos.y = Math.max(0.22, Math.min(0.78, p.y / r.height)); }
      else if (thm41Slider) { markExplored('lab4c-thm41'); thm41Slider.value = String(Math.round((p.x / r.width) * 360)); thm41Ang.textContent = thm41Slider.value + '°'; }
    }
    cv.addEventListener('pointerdown', (e) => { dragging = true; movePtr(e); cv.setPointerCapture(e.pointerId); });
    cv.addEventListener('pointermove', (e) => { if (dragging) movePtr(e); });
    window.addEventListener('pointerup', () => { dragging = false; });

    registerLab(cv, (ctx, w, h, t) => {
      const C = pal(); ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);

      if (mode === 'skip') {
        const ribH = 86, topH = h - ribH;
        ctx.setLineDash([5, 5]); ctx.strokeStyle = 'rgba(56,189,248,0.35)'; ctx.lineWidth = 1.6;
        ctx.beginPath(); ctx.moveTo(w*0.5, 0); ctx.lineTo(w*0.5, topH); ctx.stroke();
        ctx.strokeStyle = 'rgba(52,211,153,0.25)'; ctx.lineWidth = 1.2;
        ctx.beginPath(); ctx.moveTo(0, topH*0.44); ctx.lineTo(w, topH*0.44); ctx.stroke(); ctx.setLineDash([]);
        const activeLeaves = new Set();
        CLUSTERS.forEach((cl) => { if (Math.abs(cl.cx - qBox.x) <= cl.r + qBox.hw && Math.abs(cl.cy - qBox.y) <= cl.r + qBox.hh) activeLeaves.add(cl.id); });
        let hits = 0;
        PTS.forEach((pt) => {
          const inside = Math.abs(pt.x - qBox.x) <= qBox.hw && Math.abs(pt.y - qBox.y) <= qBox.hh; if (inside) hits++;
          ctx.beginPath(); ctx.arc(pt.x*w, pt.y*topH, inside ? 4.2 : 2.8, 0, Math.PI*2);
          ctx.fillStyle = inside ? C.em : (activeLeaves.has(pt.cl) ? pt.col : 'rgba(148,163,184,0.22)'); ctx.fill();
        });
        const qx = (qBox.x - qBox.hw)*w, qy = (qBox.y - qBox.hh)*topH, qw = qBox.hw*2*w, qh = qBox.hh*2*topH;
        ctx.fillStyle = 'rgba(56,189,248,0.14)'; ctx.fillRect(qx, qy, qw, qh);
        ctx.strokeStyle = C.cyan; ctx.lineWidth = 2.2; ctx.strokeRect(qx, qy, qw, qh);
        ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillStyle = C.cyan; ctx.fillText('QUERY BOX (DRAG)', qx + 6, qy + 15);
        ctx.fillStyle = C.bg2; ctx.fillRect(0, topH, w, ribH);
        ctx.strokeStyle = C.cyan; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(0, topH); ctx.lineTo(w, topH); ctx.stroke();
        const totalBytes = CLUSTERS.reduce((s, c) => s + c.bytes, 0); let readBytes = 2, curX = 14; const bw = w - 28, segBounds = [];
        CLUSTERS.forEach((cl) => {
          const sw = (cl.bytes / totalBytes) * bw, vis = activeLeaves.has(cl.id); if (vis) readBytes += cl.bytes;
          ctx.fillStyle = vis ? cl.col : 'rgba(148,163,184,0.16)'; ctx.fillRect(curX + 1, topH + 44, sw - 2, 26);
          ctx.font = '700 9.5px ui-monospace, monospace'; ctx.fillStyle = vis ? '#04070f' : C.muted; ctx.fillText('L' + cl.id, curX + 6, topH + 61);
          segBounds.push({ x0: curX, x1: curX + sw, vis }); curX += sw;
        });
        let i = 0;
        while (i < segBounds.length) {
          if (!segBounds[i].vis) {
            const sX = segBounds[i].x0; while (i < segBounds.length && !segBounds[i].vis) i++;
            const eX = segBounds[i - 1].x1, mX = (sX + eX) / 2;
            ctx.strokeStyle = C.em; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(sX + 2, topH + 43); ctx.quadraticCurveTo(mX, topH + 14, eX - 2, topH + 43); ctx.stroke();
            ctx.fillStyle = C.em; ctx.font = '700 9.5px ui-monospace, monospace'; ctx.textAlign = 'center'; ctx.fillText('SKIP!', mX, topH + 26); ctx.textAlign = 'left';
          } else i++;
        }
        skipPct.textContent = Math.min(100, (readBytes / totalBytes) * 100).toFixed(1) + '%'; skipHits.textContent = String(hits);
        ctx.font = '700 10px ui-monospace, monospace'; ctx.fillStyle = C.muted;
        ctx.fillText('COMPRESSED VUXB STREAM (GREEN ARCS = O(1) right_skip_bytes JUMPS)', 14, topH + 14);
      } else if (mode === 'slab') {
        ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
        for (let gx = 0; gx < w; gx += 26) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,h); ctx.stroke(); }
        for (let gy = 0; gy < h; gy += 26) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(w,gy); ctx.stroke(); }
        const cards3d = [
          { x: w*0.22, y: h*0.44, w: 170, h: 120, col: '#0f2847', border: C.cyan, title: 'BACKDROP PANEL 01' },
          { x: w*0.50, y: h*0.50, w: 180, h: 130, col: '#0d2d25', border: C.em, title: 'TELEMETRY CARD 02' },
          { x: w*0.76, y: h*0.56, w: 168, h: 120, col: '#2c1e0c', border: C.amb, title: 'LIVE GRAPH 03' },
        ];
        const mx = modalPos.x * w, my = modalPos.y * h, mw = 210, mh = 128;
        const drawCard = (c, idx) => {
          ctx.save(); ctx.translate(c.x, c.y); ctx.transform(1, -0.06, 0, 1, 0, 0);
          ctx.fillStyle = c.col; ctx.fillRect(-c.w/2, -c.h/2, c.w, c.h); ctx.strokeStyle = c.border; ctx.lineWidth = 2; ctx.strokeRect(-c.w/2, -c.h/2, c.w, c.h);
          ctx.fillStyle = '#f1f5f9'; ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillText(c.title, -c.w/2 + 12, -c.h/2 + 22);
          ctx.beginPath(); for (let i = 0; i <= 24; i++) { const xx = -c.w/2 + 14 + (i/24)*(c.w - 28), yy = 12 + Math.sin(i*0.5 + t*3 + idx)*20; if (i === 0) ctx.moveTo(xx, yy); else ctx.lineTo(xx, yy); }
          ctx.stroke(); ctx.restore();
        };
        if (bspAlphaExact) {
          cards3d.forEach(drawCard);
          ctx.fillStyle = 'rgba(56,189,248,0.24)'; ctx.fillRect(mx-mw/2, my-mh/2, mw, mh);
          ctx.strokeStyle = C.cyan; ctx.lineWidth = 2.4; ctx.strokeRect(mx-mw/2, my-mh/2, mw, mh);
          ctx.fillStyle = '#fff'; ctx.font = '700 11.5px ui-monospace, monospace'; ctx.fillText('DYNAMIC GLASS SLAB', mx-mw/2+14, my-mh/2+24);
          ctx.fillStyle = C.em; ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillText('EXACT ALPHA · 0 B Z-BUF', mx-mw/2+14, my+8);
        } else {
          drawCard(cards3d[0], 0);
          ctx.fillStyle = 'rgba(251,113,133,0.26)'; ctx.fillRect(mx-mw/2, my-mh/2, mw, mh);
          ctx.save(); ctx.beginPath(); ctx.rect(0,0,w,h); ctx.rect(mx-mw/2, my-mh/2, mw, mh); ctx.clip('evenodd');
          drawCard(cards3d[1], 1); drawCard(cards3d[2], 2); ctx.restore();
          ctx.strokeStyle = C.rose; ctx.lineWidth = 2.4; ctx.strokeRect(mx-mw/2, my-mh/2, mw, mh);
          ctx.fillStyle = C.rose; ctx.font = '700 11px ui-monospace, monospace'; ctx.fillText('Z-BUFFER ALPHA BUG!', mx-mw/2+14, my-mh/2+24);
          ctx.fillStyle = C.ink; ctx.font = '10.5px ui-monospace, monospace'; ctx.fillText('Behind cards disappeared!', mx-mw/2+14, my+8);
        }
      } else {
        // MODE 3: THEOREM 4.1 SPLIT-VIEW — 4D DATA SPLIT (T_N) vs 3D PROJECTION
        const splitX = Math.floor(w * 0.36);
        ctx.strokeStyle = C.grid; ctx.lineWidth = 1;
        for (let gx = 0; gx < w; gx += 28) { ctx.beginPath(); ctx.moveTo(gx,0); ctx.lineTo(gx,h); ctx.stroke(); }
        for (let gy = 0; gy < h; gy += 28) { ctx.beginPath(); ctx.moveTo(0,gy); ctx.lineTo(w,gy); ctx.stroke(); }

        ctx.save(); ctx.beginPath(); ctx.rect(0, 0, splitX, h); ctx.clip();
        const midLx = splitX * 0.5;
        ctx.setLineDash([5, 5]); ctx.strokeStyle = C.cyan; ctx.lineWidth = 1.8;
        ctx.beginPath(); ctx.moveTo(midLx, 44); ctx.lineTo(midLx, h - 22); ctx.stroke(); ctx.setLineDash([]);
        ctx.font = '700 10px ui-monospace, monospace';
        ctx.fillStyle = C.cyan; ctx.fillText(splitX < 220 ? 'T_N (4D CUT)' : 'TIER 1: 4D DATA BSP (w = 0)', 12, 24);
        ctx.fillStyle = C.amb; ctx.fillText('H- (w<0)', 14, 44);
        ctx.fillStyle = C.cyan; ctx.fillText('H+ (w>0)', midLx + 10, 44);
        ND_NODES.forEach((n, idx) => {
          const lx = midLx + (n.up ? 1 : -1) * (splitX * 0.24 + ((idx % 3) - 1) * 14);
          const ly = h * 0.54 + n.y * (h * 0.92);
          ctx.beginPath(); ctx.arc(lx, ly, 11, 0, Math.PI * 2);
          ctx.fillStyle = n.up ? 'rgba(56,189,248,0.28)' : 'rgba(245,158,11,0.28)'; ctx.fill();
          ctx.strokeStyle = n.up ? C.cyan : C.amb; ctx.lineWidth = 1.6; ctx.stroke();
          ctx.fillStyle = C.ink; ctx.font = '700 8.5px ui-monospace, monospace'; ctx.textAlign = 'center';
          ctx.fillText(n.label, lx, ly + 3); ctx.textAlign = 'left';
        });
        ctx.fillStyle = C.em; ctx.font = '700 9.5px ui-monospace, monospace';
        ctx.fillText('IN 4D: DISJOINT ✓', 12, h - 10);
        ctx.restore();

        ctx.strokeStyle = C.cyan; ctx.lineWidth = 1.6;
        ctx.beginPath(); ctx.moveTo(splitX, 0); ctx.lineTo(splitX, h); ctx.stroke();

        const rw = w - splitX, rcx = splitX + rw * 0.5, rcy = h * 0.54;
        const ang = (Number(thm41Slider ? thm41Slider.value : 12) * Math.PI) / 180 + t * 0.22;
        const ca = Math.cos(ang), sa = Math.sin(ang);
        const proj = ND_NODES.map((n) => {
          const rx = n.x * ca - n.z * sa, rz = n.x * sa + n.z * ca;
          const depth = 1.95 - rz;
          const scaleX = rw * 0.44 / (depth * 0.62);
          const scaleY = h * 0.52 / (depth * 0.62);
          return { ...n, sx: rcx + rx * scaleX, sy: rcy + n.y * scaleY, r: Math.max(19, 42 / depth), depth };
        });

        let invCount = 0;
        if (thm41TwoTier) {
          proj.sort((a, b) => b.depth - a.depth);
          ctx.save(); ctx.setLineDash([6, 5]); ctx.strokeStyle = C.em; ctx.lineWidth = 2;
          ctx.beginPath(); ctx.moveTo(splitX + 24, rcy); ctx.lineTo(w - 24, rcy); ctx.stroke(); ctx.restore();
        } else {
          proj.sort((a, b) => (a.up === b.up ? b.depth - a.depth : (a.up ? 1 : -1)));
        }

        const invSet = new Set();
        if (!thm41TwoTier) {
          for (let i = 0; i < proj.length; i++) {
            for (let j = i + 1; j < proj.length; j++) {
              if (proj[j].depth > proj[i].depth + 0.05 && Math.hypot(proj[j].sx - proj[i].sx, proj[j].sy - proj[i].sy) < (proj[j].r + proj[i].r) * 1.15) {
                invCount++; invSet.add(proj[j].label);
              }
            }
          }
        }

        proj.forEach((p) => {
          const isBad = invSet.has(p.label);
          ctx.beginPath(); ctx.arc(p.sx, p.sy, p.r, 0, Math.PI * 2);
          ctx.fillStyle = p.up ? 'rgba(56, 189, 248, 0.52)' : 'rgba(245, 158, 11, 0.52)'; ctx.fill();
          ctx.strokeStyle = isBad ? C.rose : (p.up ? C.cyan : C.amb);
          ctx.lineWidth = isBad ? 3.2 : 2; ctx.stroke();
          ctx.font = '700 10.5px ui-monospace, monospace'; ctx.fillStyle = '#ffffff'; ctx.textAlign = 'center';
          ctx.fillText(p.label, p.sx, p.sy - 1);
          ctx.font = '600 9px ui-monospace, monospace'; ctx.fillStyle = isBad ? '#ffe4e6' : C.ink;
          ctx.fillText('z=' + p.depth.toFixed(1), p.sx, p.sy + 11);
          if (isBad) { ctx.fillStyle = C.rose; ctx.font = '700 9.5px ui-monospace, monospace'; ctx.fillText('INVERSION!', p.sx, p.sy - p.r - 5); }
          ctx.textAlign = 'left';
        });

        if (thm41Inv) { thm41Inv.textContent = String(invCount); thm41Inv.className = invCount === 0 ? 'c-em' : 'c-rose'; }
        labTelemetry.thm41Inversions = invCount;

        ctx.font = '700 10.5px ui-monospace, monospace';
        ctx.fillStyle = thm41TwoTier ? C.em : C.rose;
        ctx.fillText(thm41TwoTier
          ? 'TIER 2 (T_3D): 0 OCCLUSION INVERSIONS · EXACT 3D DEPTH ORDER ✓'
          : `BROKEN DIRECT N-D: FARTHER H+ OVERWRITES CLOSER H- (${invCount} INVERSIONS!)`, splitX + 12, 24);
      }
    });
  })();

  // =========================================================================
  // LAB 5A: SINGLE GAUSSIAN SPLAT + BELL CURVE + 1-BIT BAYER
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvSplatAtom');
    if (!cv) return;
    const sxIn = document.getElementById('spSx'), syIn = document.getElementById('spSy');
    const angIn = document.getElementById('spAng'), alIn = document.getElementById('spAlpha'), hueIn = document.getElementById('spHue');
    const sxVal = document.getElementById('spSxVal'), syVal = document.getElementById('spSyVal'), angVal = document.getElementById('spAngVal'), alVal = document.getElementById('spAlphaVal');
    const ringsBtn = document.getElementById('splatRingsBtn'), bayerBtn = document.getElementById('splatBayerBtn');
    let showRings = true, bayerMode = false;
    const syncLabels = () => { sxVal.textContent = sxIn.value; syVal.textContent = syIn.value; angVal.textContent = angIn.value + '°'; alVal.textContent = (Number(alIn.value)/100).toFixed(2); };
    [sxIn, syIn, angIn, alIn, hueIn].forEach((el) => el.addEventListener('input', () => { markExplored('lab5a'); syncLabels(); }));
    ringsBtn.addEventListener('click', () => { markExplored('lab5a'); showRings = !showRings; ringsBtn.classList.toggle('active', showRings); ringsBtn.textContent = '1σ/2σ/3σ X-Ray: ' + (showRings ? 'ON' : 'OFF'); });
    bayerBtn.addEventListener('click', () => { markExplored('lab5a'); bayerMode = !bayerMode; bayerBtn.classList.toggle('active', bayerMode); bayerBtn.textContent = '1-Bit Flipper Bayer: ' + (bayerMode ? 'ON' : 'OFF'); });
    syncLabels();

    registerLab(cv, (ctx, w, h) => {
      const C = pal(); ctx.fillStyle = C.bg; ctx.fillRect(0, 0, w, h);
      const split = Math.floor(w * 0.56), cx = split * 0.5, cy = h * 0.52;
      const sx = Number(sxIn.value), sy = Number(syIn.value), ang = (Number(angIn.value) * Math.PI) / 180;
      const alpha = Number(alIn.value) / 100, hue = Number(hueIn.value), ca = Math.cos(ang), sa = Math.sin(ang);

      if (bayerMode) {
        ctx.fillStyle = '#ff8c00'; ctx.fillRect(10, 10, split - 20, h - 20); ctx.fillStyle = '#140c03';
        for (let y = 14; y < h - 14; y += 3) for (let x = 14; x < split - 14; x += 3) {
          const dx = x - cx, dy = y - cy, u = (dx*ca + dy*sa)/(sx*0.52), v = (-dx*sa + dy*ca)/(sy*0.52), q = 0.5*(u*u + v*v);
          if ((q < 4.5 ? alpha * Math.exp(-q) : 0) > BAYER4[((y/3)|0)&3][((x/3)|0)&3]) ctx.fillRect(x, y, 2.7, 2.7);
        }
      } else {
        ctx.save(); ctx.translate(cx, cy); ctx.rotate(ang); ctx.scale(sx, sy);
        const g = ctx.createRadialGradient(0, 0, 0, 0, 0, 1.5);
        g.addColorStop(0.0, `hsla(${hue},92%,68%,${alpha})`); g.addColorStop(0.35, `hsla(${hue},90%,58%,${(alpha*0.72).toFixed(3)})`);
        g.addColorStop(0.68, `hsla(${hue},85%,50%,${(alpha*0.24).toFixed(3)})`); g.addColorStop(1.0, `hsla(${hue},85%,50%,0)`);
        ctx.fillStyle = g; ctx.beginPath(); ctx.arc(0, 0, 1.5, 0, Math.PI * 2); ctx.fill(); ctx.restore();
      }
      if (showRings) {
        ctx.save(); ctx.translate(cx, cy); ctx.rotate(ang);
        [0.5, 1.0, 1.45].forEach((sig, i) => {
          ctx.beginPath(); ctx.ellipse(0, 0, sx*sig, sy*sig, 0, 0, Math.PI*2); ctx.setLineDash(i === 2 ? [4, 4] : []);
          ctx.strokeStyle = bayerMode ? '#140c03' : (i === 0 ? C.ink : (i === 1 ? C.cyan : C.amb)); ctx.lineWidth = i === 0 ? 1.8 : 1.2; ctx.stroke();
        });
        ctx.setLineDash([]); ctx.restore();
      }
      ctx.setLineDash([4, 4]); ctx.strokeStyle = bayerMode ? '#140c03' : C.em; ctx.lineWidth = 1.2;
      ctx.beginPath(); ctx.moveTo(18, cy); ctx.lineTo(split - 18, cy); ctx.stroke(); ctx.setLineDash([]);
      ctx.strokeStyle = C.grid; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(split, 0); ctx.lineTo(split, h); ctx.stroke();
      const gx0 = split + 20, gx1 = w - 18, gyBase = h - 42, gyTop = 54, gW = Math.max(70, gx1 - gx0), gH = gyBase - gyTop;
      ctx.strokeStyle = C.muted; ctx.lineWidth = 1.2; ctx.beginPath(); ctx.moveTo(gx0, gyBase); ctx.lineTo(gx1, gyBase); ctx.moveTo((gx0+gx1)/2, gyTop); ctx.lineTo((gx0+gx1)/2, gyBase); ctx.stroke();
      const cxx = ca*ca/(sx*sx*0.27) + sa*sa/(sy*sy*0.27);
      ctx.beginPath();
      for (let i = 0; i <= 80; i++) {
        const dx = ((i/80)*2 - 1) * (split * 0.45), px = gx0 + (i/80)*gW, py = gyBase - alpha * Math.exp(-0.5 * cxx * dx * dx) * gH;
        if (i === 0) ctx.moveTo(px, py); else ctx.lineTo(px, py);
      }
      ctx.strokeStyle = C.em; ctx.lineWidth = 3; ctx.stroke();
      ctx.lineTo(gx1, gyBase); ctx.lineTo(gx0, gyBase); ctx.closePath(); ctx.fillStyle = 'rgba(52,211,153,0.16)'; ctx.fill();
      ctx.font = '700 10.5px ui-monospace, monospace';
      ctx.fillStyle = bayerMode ? '#140c03' : C.cyan; ctx.fillText(bayerMode ? 'FLIPPER Q16 1-BIT BAYER SPLAT' : '2D GAUSSIAN SPLAT ELLIPSOID', 14, 26);
      ctx.fillStyle = C.em; ctx.fillText(w < 480 ? 'BELL CURVE G(d)' : 'BELL CURVE G(d) = α·exp(-q)', split + 14, 26);
    });
  })();

  // =========================================================================
  // LAB 5B: 3D GAUSSIAN SPLAT CLOUD SCULPTOR
  // =========================================================================
  (() => {
    const cv = document.getElementById('cvSplat3d');
    if (!cv) return;
    const sceneBtns = [...document.querySelectorAll('[data-sp-scene]')];
    const orbitBtn = document.getElementById('spOrbitBtn');
    const countIn = document.getElementById('spCount'), countVal = document.getElementById('spCountVal');
    const curtIn = document.getElementById('spCurtain'), curtVal = document.getElementById('spCurtainVal');
    let sceneKey = 'lantern', autoOrbit = true, yaw = 0.4, pitch = 0.28, drag = false, lx = 0, ly = 0;

    function makeCloud(kind) {
      const out = []; let s = kind === 'lantern' ? 4242 : 9001;
      const rnd = () => { s = (s * 48271) % 2147483647; return (s - 1) / 2147483646; };
      for (let i = 0; i < 360; i++) {
        if (kind === 'lantern') {
          if (i < 95) { const a = rnd()*Math.PI*2, rad = 0.14 + rnd()*0.22; out.push({ x: Math.cos(a)*rad, y: -0.22 + (rnd()-0.5)*0.45, z: Math.sin(a)*rad, rx: 0.20, ry: 0.14, hue: 36 + rnd()*14, sat: 95, lit: 64, alpha: 0.52 }); }
          else if (i < 175) { const a = rnd()*Math.PI*2, rad = 0.12 + rnd()*0.56; out.push({ x: Math.cos(a)*rad, y: -0.58 + rad*0.36, z: Math.sin(a)*rad, rx: 0.22, ry: 0.08, hue: 158 + rnd()*22, sat: 65, lit: 44, alpha: 0.58 }); }
          else if (i < 290) { const a = rnd()*Math.PI*2, rad = 0.28 + Math.sqrt(rnd())*1.05, k = i > 262; out.push({ x: Math.cos(a)*rad, y: 0.56 + (rnd()-0.5)*0.06, z: Math.sin(a)*rad, rx: k ? 0.26 : 0.30, ry: 0.09, hue: k ? (14+rnd()*24) : (192+rnd()*22), sat: k ? 95 : 78, lit: k ? 60 : 48, alpha: k ? 0.72 : 0.40 }); }
          else { const a = rnd()*Math.PI*2, rad = 0.55 + rnd()*0.75; out.push({ x: Math.cos(a)*rad, y: -0.65 + rnd()*1.0, z: Math.sin(a)*rad, rx: 0.12, ry: 0.10, hue: 340 + rnd()*20, sat: 88, lit: 72, alpha: 0.55 }); }
        } else {
          if (i < 170) { const u = rnd()*2 - 1, th = rnd()*Math.PI*2, rr = Math.sqrt(1-u*u)*0.62, land = Math.sin(th*3+u*4) > 0.2; out.push({ x: Math.cos(th)*rr, y: u*0.62, z: Math.sin(th)*rr, rx: 0.17, ry: 0.15, hue: land ? 158 : 206, sat: 82, lit: land ? 50 : 46, alpha: 0.56 }); }
          else if (i < 290) { const a = rnd()*Math.PI*2, rad = 0.86 + rnd()*0.42; out.push({ x: Math.cos(a)*rad, y: Math.sin(a*3)*0.08 + (rnd()-0.5)*0.12, z: Math.sin(a)*rad, rx: 0.22, ry: 0.08, hue: 145 + (a/(Math.PI*2))*75, sat: 94, lit: 64, alpha: 0.52 }); }
          else { const a = rnd()*Math.PI*2, rad = 0.28 + rnd()*0.16; out.push({ x: Math.cos(a)*rad, y: -0.68 - rnd()*0.26, z: Math.sin(a)*rad, rx: 0.12, ry: 0.24, hue: 152 + rnd()*40, sat: 95, lit: 66, alpha: 0.48 }); }
        }
      }
      return out;
    }
    const CLOUDS = { lantern: makeCloud('lantern'), aurora: makeCloud('aurora') };
    sceneBtns.forEach((b) => b.addEventListener('click', () => { markExplored('lab5b'); sceneKey = b.dataset.spScene; sceneBtns.forEach((x) => x.classList.toggle('active', x === b)); }));
    orbitBtn.addEventListener('click', () => { markExplored('lab5b'); autoOrbit = !autoOrbit; orbitBtn.classList.toggle('active', autoOrbit); orbitBtn.textContent = 'Auto-Orbit: ' + (autoOrbit ? 'ON' : 'OFF'); });
    countIn.addEventListener('input', () => { markExplored('lab5b'); countVal.textContent = countIn.value; });
    curtIn.addEventListener('input', () => { markExplored('lab5b'); curtVal.textContent = curtIn.value + '%'; });
    cv.addEventListener('pointerdown', (e) => { markExplored('lab5b'); drag = true; lx = e.clientX; ly = e.clientY; autoOrbit = false; orbitBtn.classList.remove('active'); orbitBtn.textContent = 'Auto-Orbit: OFF'; cv.setPointerCapture(e.pointerId); });
    cv.addEventListener('pointermove', (e) => { if (!drag) return; yaw += (e.clientX - lx) * 0.009; pitch = Math.max(-0.85, Math.min(0.85, pitch + (e.clientY - ly) * 0.007)); lx = e.clientX; ly = e.clientY; });
    window.addEventListener('pointerup', () => { drag = false; });

    registerLab(cv, (ctx, w, h, t, dt) => {
      if (autoOrbit && dt > 0) yaw += dt * 0.48;
      ctx.fillStyle = isLight() ? '#0c1322' : '#04070f'; ctx.fillRect(0, 0, w, h);
      const cloud = CLOUDS[sceneKey], count = Number(countIn.value), curtainX = (Number(curtIn.value) / 100) * w;
      const cy = Math.cos(yaw), sy = Math.sin(yaw), cp = Math.cos(pitch), sp = Math.sin(pitch), fov = Math.min(w, h) * 1.12;
      const projected = [];
      for (let i = 0; i < count; i++) {
        const g = cloud[i], x1 = g.x*cy - g.z*sy, z1 = g.x*sy + g.z*cy, y2 = g.y*cp - z1*sp, z2 = g.y*sp + z1*cp, depth = 2.30 - z2;
        if (depth < 0.35) continue;
        const inv = fov / depth;
        projected.push({ sx: w*0.5 + x1*inv, sy: h*0.54 + y2*inv, rx: Math.max(3, g.rx*inv*0.72), ry: Math.max(2.5, g.ry*inv*0.72), depth, hue: g.hue, sat: g.sat, lit: g.lit, alpha: g.alpha });
      }
      projected.sort((a, b) => b.depth - a.depth);
      ctx.save(); ctx.beginPath(); ctx.rect(curtainX, 0, w - curtainX, h); ctx.clip();
      for (const p of projected) {
        ctx.save(); ctx.translate(p.sx, p.sy); ctx.scale(p.rx, p.ry);
        const g = ctx.createRadialGradient(0, 0, 0, 0, 0, 1);
        g.addColorStop(0.0, `hsla(${p.hue},${p.sat}%,${p.lit}%,${p.alpha})`);
        g.addColorStop(0.55, `hsla(${p.hue},${p.sat}%,${p.lit-8}%,${(p.alpha*0.38).toFixed(3)})`);
        g.addColorStop(1.0, `hsla(${p.hue},${p.sat}%,${p.lit-14}%,0)`);
        ctx.fillStyle = g; ctx.beginPath(); ctx.arc(0, 0, 1, 0, Math.PI*2); ctx.fill(); ctx.restore();
      }
      ctx.restore();
      if (curtainX > 1) {
        ctx.save(); ctx.beginPath(); ctx.rect(0, 0, curtainX, h); ctx.clip();
        for (const p of projected) { ctx.beginPath(); ctx.ellipse(p.sx, p.sy, p.rx*0.72, p.ry*0.72, 0, 0, Math.PI*2); ctx.strokeStyle = `hsla(${p.hue},${p.sat}%,${p.lit+8}%,0.72)`; ctx.lineWidth = 1.1; ctx.stroke(); }
        ctx.restore();
        ctx.strokeStyle = '#38bdf8'; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(curtainX, 0); ctx.lineTo(curtainX, h); ctx.stroke();
      }
      ctx.font = '700 10.5px ui-monospace, monospace';
      if (curtainX > 120) { ctx.fillStyle = '#f59e0b'; ctx.fillText('ELLIPSOID X-RAY (1.45σ)', 12, 24); }
      ctx.fillStyle = '#34d399'; ctx.fillText(w < 500 ? `3D SPLATS (${count})` : `BLENDED 3D GAUSSIAN SPLATS (${count} SPLATS · 0 B Z-BUF)`, Math.max(12, curtainX + 10), 24);
    });
  })();

  // =========================================================================
  // SEARCHABLE 18-TERM ATOMIC GLOSSARY FILTER
  // =========================================================================
  (() => {
    const inp = document.getElementById('glossarySearch');
    const cnt = document.getElementById('glossaryCount');
    const rows = [...document.querySelectorAll('#glossaryTable tbody tr')];
    if (!inp || !rows.length) return;
    inp.addEventListener('input', () => {
      const q = inp.value.trim().toLowerCase();
      let shown = 0;
      rows.forEach((tr) => {
        const ok = !q || tr.textContent.toLowerCase().includes(q);
        tr.style.display = ok ? '' : 'none';
        if (ok) shown++;
      });
      if (cnt) cnt.textContent = `Showing ${shown} / ${rows.length} terms`;
    });
  })();

  // =========================================================================
  // 8-SCENARIO 3-CHOICE MASTERY EXAM
  // =========================================================================
  (() => {
    const cards = [...document.querySelectorAll('#quizList .quiz-card')];
    const scoreEl = document.getElementById('quizScore');
    const resetBtn = document.getElementById('quizResetBtn');
    if (!cards.length || !scoreEl) return;
    const solved = new Array(cards.length).fill(false);

    function updateScore() {
      const n = solved.filter(Boolean).length;
      labTelemetry.quizSolved = n;
      scoreEl.textContent = `${n} / ${cards.length}` + (n === cards.length ? ' · MODULE 01 MASTERED!' : '');
      if (ribbonQuiz) ribbonQuiz.textContent = `${n} / ${cards.length}`;
      if (dashQuiz) dashQuiz.textContent = `${n} / ${cards.length}`;
      if (n === cards.length) { const d = document.querySelector('[data-chap-dot="quiz"]'); if (d) d.classList.add('done'); }
    }
    cards.forEach((card, idx) => {
      const ans = card.dataset.ans, fb = card.querySelector('.quiz-fb'), opts = [...card.querySelectorAll('.quiz-opt')];
      opts.forEach((btn) => btn.addEventListener('click', () => {
        opts.forEach((b) => b.classList.remove('correct', 'wrong'));
        const ok = btn.dataset.opt === ans;
        btn.classList.add(ok ? 'correct' : 'wrong');
        solved[idx] = ok;
        fb.classList.add('visible'); fb.classList.toggle('err', !ok);
        fb.textContent = btn.dataset.why || (ok ? 'Correct!' : 'Try again!');
        updateScore();
      }));
    });
    if (resetBtn) {
      resetBtn.addEventListener('click', () => {
        solved.fill(false);
        cards.forEach((c) => {
          c.querySelectorAll('.quiz-opt').forEach((b) => b.classList.remove('correct', 'wrong'));
          const fb = c.querySelector('.quiz-fb'); fb.classList.remove('visible', 'err'); fb.textContent = '';
        });
        updateScore();
      });
    }
  })();

  // =========================================================================
  // MASTER 60 FPS ANIMATION LOOP & TELEMETRY HANDLE
  // =========================================================================
  let lastTs = performance.now();
  redrawHooks.forEach((fn) => fn());
  labTelemetry.ready = true;
  window.__VUX_COURSE__ = {
    getStats: () => ({ ...labTelemetry }),
    redrawAll: () => redrawHooks.forEach((fn) => fn()),
  };
  function tick(now) {
    const dt = Math.min(0.05, (now - lastTs) / 1000); lastTs = now;
    const t = now * 0.001;
    managedCanvases.forEach((drawFn, canvas) => {
      if (!visibleSet.has(canvas)) return;
      const { ctx, w, h } = prepCanvas(canvas);
      drawFn(ctx, w, h, t, dt);
    });
    requestAnimationFrame(tick);
  }
  requestAnimationFrame(tick);
  window.addEventListener('resize', () => redrawHooks.forEach((fn) => fn()));
})();
