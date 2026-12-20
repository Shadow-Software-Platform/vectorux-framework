// VectorUX Pure-Vector Rustdoc API Reference & Source Viewer
// 100% Zero-DOM WebGL2 (DIR-01 / DIR-05) replacing generated HTML rustdoc pages
// with instant cross-crate search, sidebar navigation, item docs & syntax-highlighted source!

import { FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD, FONT_DISPLAY } from './vux-fonts.js';
import { TOPBAR_H, wrapRichRuns, drawWrappedRichLines } from './vux-ui.js';

export class ApiVectorReader {
  constructor(rootPrefix, initialCrate = null, initialModule = null) {
    this.rootPrefix = rootPrefix || '../';
    this.manifest = null;
    this.crateCache = new Map();
    this.activeCrate = initialCrate || null; // null => API Portal Hub
    this.activeModule = initialModule || null;
    this.activeSource = null; // optional filename to show full Rust source
    this.searchQuery = '';
    this.kindFilter = 'all';
    this.loading = true;
    this.error = null;
    this.totalHeight = 1200;

    this._loadManifest();
  }

  async _loadManifest() {
    try {
      const r = await fetch(`${this.rootPrefix}assets/api/manifest.json`);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      this.manifest = await r.json();
      if (this.activeCrate) {
        await this.selectCrate(this.activeCrate, this.activeModule);
      }
      this.loading = false;
    } catch (err) {
      this.error = String(err?.message || err);
      this.loading = false;
    }
  }

  async selectCrate(crateKey, modName = null) {
    this.activeCrate = crateKey;
    this.activeModule = modName;
    this.activeSource = null;
    if (!crateKey) return;
    if (!this.crateCache.has(crateKey)) {
      this.crateCache.set(crateKey, { state: 'loading' });
      try {
        const r = await fetch(`${this.rootPrefix}assets/api/${crateKey}.json`);
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        const data = await r.json();
        this.crateCache.set(crateKey, { state: 'ready', data });
      } catch (err) {
        this.crateCache.set(crateKey, { state: 'error', error: String(err) });
      }
    }
  }

  render(gl, palIn, shell) {
    const W = gl.cssW, H = gl.cssH;
    // Match authentic rustdoc clean white/light-grey theme by default (prod_api_vux_math.png),
    // flipping cleanly to dark Obsidian when the user toggles Porcelain/Obsidian!
    const useRustdocLight = shell.lightMix < 0.5;
    const pal = useRustdocLight ? {
      bg: [1.0, 1.0, 1.0, 1.0],
      bgElev: [0.958, 0.962, 0.968, 1.0],
      scrim: [0.985, 0.988, 0.992, 1.0],
      scrimStrong: [0.975, 0.978, 0.984, 1.0],
      hairline: [0.84, 0.86, 0.89, 1.0],
      hairBright: [0.22, 0.45, 0.68, 0.65],
      ink: [0.11, 0.13, 0.16, 1.0],
      muted: [0.32, 0.36, 0.42, 1.0],
      dim: [0.46, 0.50, 0.56, 1.0],
      cyan: [0.220, 0.451, 0.678, 1.0],     // Authentic rustdoc #3873ad blue!
      emerald: [0.165, 0.525, 0.340, 1.0],
      amber: [0.680, 0.360, 0.040, 1.0],
      rose: [0.760, 0.160, 0.280, 1.0],
      codeBg: [0.962, 0.966, 0.974, 1.0],
      codePill: [0.935, 0.945, 0.960, 1.0],
      rowAlt: [0.96, 0.97, 0.98, 1.0],
      rowSel: [0.89, 0.94, 0.99, 1.0],
    } : palIn;

    if (useRustdocLight) {
      gl.pushBox(0, TOPBAR_H, W, H - TOPBAR_H, pal.bg);
    }

    const isDesktop = W >= 960;
    const sideW = isDesktop ? 236 : 0;
    const padX = isDesktop ? 36 : 16;
    const mainX = isDesktop ? (sideW + 38) : padX;
    const mainW = Math.min(960, W - mainX - padX);

    // 1. Sticky Left Rustdoc Sidebar (Desktop)
    if (isDesktop && this.manifest) {
      const sx = 0;
      const sy = TOPBAR_H;
      const sh = H - TOPBAR_H;
      gl.pushBox(sx, sy, sideW, sh, pal.bgElev, { borderW: 1, border: pal.hairline });
      gl.pushClip(sx, sy, sideW, sh);

      let cy = sy + 14;
      const hubAct = !this.activeCrate;
      gl.pushBox(sx + 10, cy, sideW - 20, 28, hubAct ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.14] : pal.codeBg, {
        radius: 4, borderW: 1, border: hubAct ? pal.cyan : pal.hairline,
      });
      const totalCrates = (this.manifest.crates || []).length;
      gl.pushText(`ALL ${totalCrates} PUBLIC CRATES`, sx + 18, cy + 18, 10, FONT_MONO_BOLD, hubAct ? pal.cyan : pal.ink);
      shell.registerHit({
        id: 'api-hub-btn', x: sx + 10, y: cy, w: sideW - 20, h: 28, cursor: 'pointer',
        onClick: () => { this.activeCrate = null; this.activeModule = null; this.activeSource = null; shell.scrollTo(0); },
      });
      cy += 38;

      gl.pushText('WORKSPACE CRATES', sx + 14, cy + 10, 9.5, FONT_MONO_BOLD, pal.muted);
      cy += 18;

      for (const c of this.manifest.crates || []) {
        const isAct = this.activeCrate === c.doc_name;
        gl.pushBox(sx + 10, cy, sideW - 20, 26, isAct ? [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.14] : [0, 0, 0, 0], { radius: 4 });
        if (isAct) gl.pushBox(sx + 10, cy + 3, 2.5, 20, pal.cyan);
        gl.pushText(c.crate_name, sx + 18, cy + 17, 11.5, isAct ? FONT_MONO_BOLD : FONT_MONO, isAct ? pal.cyan : pal.ink);
        const cntTxt = String(c.item_count || 0);
        const cw = gl.fontBank.measureWidth(cntTxt, FONT_MONO, 9.5);
        gl.pushText(cntTxt, sx + sideW - cw - 16, cy + 17, 9.5, FONT_MONO, pal.muted);
        shell.registerHit({
          id: `api-crate-${c.doc_name}`, x: sx + 10, y: cy, w: sideW - 20, h: 26, cursor: 'pointer',
          onClick: () => { this.selectCrate(c.doc_name, null); shell.scrollTo(0); },
        });
        cy += 27;

        // Expand modules of active crate
        if (isAct) {
          const rec = this.crateCache.get(c.doc_name);
          if (rec?.state === 'ready') {
            for (const mod of rec.data.modules || []) {
              const mAct = this.activeModule === mod.name;
              gl.pushText(`└ ${mod.name}`, sx + 26, cy + 14, 10.5, mAct ? FONT_MONO_BOLD : FONT_MONO, mAct ? pal.emerald : pal.muted);
              shell.registerHit({
                id: `api-mod-${c.doc_name}-${mod.name}`, x: sx + 20, y: cy, w: sideW - 30, h: 20, cursor: 'pointer',
                onClick: () => { this.activeModule = mod.name; this.activeSource = null; shell.scrollTo(0); },
              });
              cy += 21;
            }
          }
        }
      }
      gl.popClip();
    }

    // 2. Main Scrollable API Content Column
    let docY = TOPBAR_H + 26;
    const scrollY = shell.scrollY;
    const toY = (y) => y - scrollY;

    if (this.loading) {
      gl.pushText('Loading VectorUX Rustdoc API Catalog...', mainX, toY(docY + 30), 14, FONT_MONO, pal.cyan);
      this.totalHeight = 400;
      return;
    }
    if (this.error || !this.manifest) {
      gl.pushText(`API Catalog unavailable: ${this.error || 'empty'}`, mainX, toY(docY + 30), 13, FONT_MONO, pal.rose);
      this.totalHeight = 400;
      return;
    }

    // Search Bar + Kind Filters
    const syScreen = toY(docY);
    if (syScreen > -60 && syScreen < H + 60) {
      const inpW = Math.min(mainW, 440);
      const focused = shell.activeInputId === 'api-search';
      gl.pushBox(mainX, syScreen, inpW, 34, pal.codeBg, {
        radius: 4, borderW: 1, border: focused ? pal.cyan : pal.hairBright,
      });
      const val = this.searchQuery;
      gl.pushText(val || 'Filter crates, structs, traits, functions (type to search)...', mainX + 12, syScreen + 21, 11.5, FONT_MONO, val ? pal.ink : pal.muted);
      if (focused) {
        const cx = mainX + 12 + gl.fontBank.measureWidth(val, FONT_MONO, 11.5);
        gl.pushBox(cx + 1, syScreen + 8, 1.5, 18, pal.cyan);
      }
      shell.registerHit({
        id: 'api-search', x: mainX, y: syScreen, w: inpW, h: 34, cursor: 'text',
        onClick: () => shell.focusInput('api-search', this.searchQuery, (nv) => { this.searchQuery = nv; }),
      });

      if (this.activeCrate) {
        const bx = mainX + inpW + 10;
        const bw = 96;
        if (bx + bw <= mainX + mainW) {
          gl.pushBox(bx, syScreen, bw, 34, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
          gl.pushText('← All Crates', bx + 10, syScreen + 21, 10.5, FONT_MONO_BOLD, pal.cyan);
          shell.registerHit({ id: 'api-back-hub', x: bx, y: syScreen, w: bw, h: 34, cursor: 'pointer', onClick: () => { this.activeCrate = null; this.activeModule = null; this.activeSource = null; shell.scrollTo(0); } });
        }
      }
    }
    docY += 48;

    const q = this.searchQuery.trim().toLowerCase();

    // VIEW A: API Portal Hub (All Public Crates + Instant Cross-Crate Search!)
    if (!this.activeCrate) {
      const totalCrates = (this.manifest.crates || []).length;
      gl.pushText(`RUSTDOC API PORTAL // ${totalCrates} PUBLIC WORKSPACE CRATES · ZERO HTML DOM`, mainX, toY(docY + 12), 10.5, FONT_MONO_BOLD, pal.cyan);
      docY += 24;
      gl.pushText('VectorUX Rust API Reference', mainX, toY(docY + 34), 34, FONT_DISPLAY, pal.cyan, { colB: pal.amber, gradTri: pal.emerald, gradOriginX: mainX, gradSpanW: 480 });
      docY += 50;

      const introRuns = [{ t: 'txt', v: `Complete clean-room API documentation & source explorer for all ${totalCrates} public Rust crates in VectorUXFramework. Rendered 100% natively in WebGL2 with Lengyel/Slug quadratic Bézier typography and 0 bytes of hardware Z-buffer.` }];
      const introLines = wrapRichRuns(introRuns, mainW, gl.fontBank, 14);
      const introH = introLines.reduce((s, l) => s + l.height, 0);
      if (toY(docY) + introH > -20 && toY(docY) < H + 20) {
        drawWrappedRichLines(gl, introLines, mainX, toY(docY), pal, pal.muted);
      }
      docY += introH + 22;

      // Mobile crate selector strip or Desktop 2-col card grid
      const crates = (this.manifest.crates || []).filter((c) => !q || c.crate_name.toLowerCase().includes(q) || (c.summary || '').toLowerCase().includes(q));
      const cols = mainW >= 620 ? 2 : 1;
      const gap = 14;
      const cardW = (mainW - gap * (cols - 1)) / cols;
      const cardH = 128;

      for (let i = 0; i < crates.length; i++) {
        const c = crates[i];
        const col = i % cols, row = Math.floor(i / cols);
        const cx = mainX + col * (cardW + gap);
        const cy = toY(docY + row * (cardH + gap));
        if (cy + cardH > -30 && cy < H + 30) {
          gl.pushBox(cx, cy, cardW, cardH, pal.bgElev, { radius: 5, borderW: 1, border: pal.hairline });
          gl.pushBox(cx, cy, cardW, 2.5, (c.stratum === 'Core' || c.stratum === 'Domain') ? pal.cyan : (c.stratum === 'Engine' || c.stratum === 'Semantic') ? pal.emerald : pal.amber);
          gl.pushText(c.crate_name, cx + 14, cy + 28, 16, FONT_MONO_BOLD, pal.cyan);
          const meta = `${c.stratum} · ${c.module_count} mods · ${c.item_count} items`;
          const mw = gl.fontBank.measureWidth(meta, FONT_MONO, 9.5);
          gl.pushText(meta, cx + cardW - mw - 14, cy + 26, 9.5, FONT_MONO, pal.emerald);

          const sumLines = wrapRichRuns([{ t: 'txt', v: c.summary || '' }], cardW - 28, gl.fontBank, 12.5);
          drawWrappedRichLines(gl, sumLines.slice(0, 3), cx + 14, cy + 40, pal, pal.muted);

          gl.pushText('Open Crate Docs →', cx + 14, cy + cardH - 14, 10.5, FONT_MONO_BOLD, pal.cyan);
          shell.registerHit({
            id: `api-card-${c.doc_name}`, x: cx, y: cy, w: cardW, h: cardH, cursor: 'pointer',
            onClick: () => { this.selectCrate(c.doc_name, null); shell.scrollTo(0); },
          });
        }
      }
      docY += Math.ceil(crates.length / cols) * (cardH + gap) + 20;

      // Cross-crate symbol search matches when query is typed
      if (q.length >= 2 && this.manifest.search_index) {
        const hits = this.manifest.search_index.filter((it) => it.name.toLowerCase().includes(q) || (it.doc || '').toLowerCase().includes(q)).slice(0, 40);
        gl.pushText(`MATCHING SYMBOLS (${hits.length})`, mainX, toY(docY + 14), 10.5, FONT_MONO_BOLD, pal.emerald);
        docY += 24;
        for (const it of hits) {
          const ry = toY(docY);
          if (ry > -40 && ry < H + 40) {
            gl.pushBox(mainX, ry, mainW, 34, pal.codeBg, { radius: 3, borderW: 1, border: pal.hairline });
            gl.pushText(it.kind.toUpperCase(), mainX + 10, ry + 21, 9.5, FONT_MONO_BOLD, pal.amber);
            gl.pushText(`${it.crate}::${it.path}`, mainX + 76, ry + 21, 11.5, FONT_MONO_BOLD, pal.cyan);
            shell.registerHit({
              id: `api-hit-${it.crate}-${it.path}`, x: mainX, y: ry, w: mainW, h: 34, cursor: 'pointer',
              onClick: () => { this.selectCrate(it.doc_crate, it.module || null); shell.scrollTo(0); },
            });
          }
          docY += 38;
        }
      }
      this.totalHeight = docY + 80;
      return;
    }

    // VIEW B: Individual Crate / Module / Source Viewer
    const rec = this.crateCache.get(this.activeCrate);
    if (!rec || rec.state === 'loading') {
      gl.pushText(`Loading crate ${this.activeCrate}...`, mainX, toY(docY + 24), 13, FONT_MONO, pal.cyan);
      this.totalHeight = 500;
      return;
    }
    if (rec.state === 'error') {
      gl.pushText(`Failed to load crate ${this.activeCrate}: ${rec.error}`, mainX, toY(docY + 24), 13, FONT_MONO, pal.rose);
      this.totalHeight = 500;
      return;
    }

    const crate = rec.data;
    const breadcrumb = this.activeSource
      ? `CRATE ${crate.crate_name}  /  SOURCE ${this.activeSource}`
      : this.activeModule
      ? `CRATE ${crate.crate_name}  /  MODULE ${this.activeModule}`
      : `CRATE ${crate.crate_name}  //  ${crate.stratum.toUpperCase()} STRATUM`;
    gl.pushText(breadcrumb, mainX, toY(docY + 12), 10.5, FONT_MONO_BOLD, pal.cyan);
    docY += 24;

    const heading = this.activeSource || (this.activeModule ? `${crate.crate_name}::${this.activeModule}` : crate.crate_name);
    gl.pushText(heading, mainX, toY(docY + 30), 30, FONT_DISPLAY, pal.cyan, { colB: pal.amber, gradTri: pal.emerald, gradOriginX: mainX, gradSpanW: 420 });
    docY += 44;

    if (crate.summary) {
      const sl = wrapRichRuns([{ t: 'txt', v: crate.summary }], mainW, gl.fontBank, 14);
      const sh = sl.reduce((s, l) => s + l.height, 0);
      if (toY(docY) + sh > -20 && toY(docY) < H + 20) drawWrappedRichLines(gl, sl, mainX, toY(docY), pal, pal.muted);
      docY += sh + 16;
    }

    // Module tabs + View Source toggle
    const tabY = toY(docY);
    if (tabY > -50 && tabY < H + 50) {
      let tx = mainX;
      const addTab = (id, lbl, act, col, fn) => {
        const tw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10) + 14;
        if (tx + tw > mainX + mainW) return;
        gl.pushBox(tx, tabY, tw, 26, act ? [col[0], col[1], col[2], 0.16] : pal.codeBg, { radius: 4, borderW: 1, border: act ? col : pal.hairline });
        gl.pushText(lbl, tx + 7, tabY + 17, 10, FONT_MONO_BOLD, act ? col : pal.ink);
        shell.registerHit({ id, x: tx, y: tabY, w: tw, h: 26, cursor: 'pointer', onClick: fn });
        tx += tw + 6;
      };
      addTab('api-tab-all', 'All Items', !this.activeModule && !this.activeSource, pal.cyan, () => { this.activeModule = null; this.activeSource = null; });
      for (const mod of (crate.modules || []).slice(0, 7)) {
        addTab(`api-tab-${mod.name}`, mod.name, this.activeModule === mod.name && !this.activeSource, pal.emerald, () => { this.activeModule = mod.name; this.activeSource = null; });
      }
      if (crate.sources && crate.sources.length > 0) {
        addTab('api-tab-src', this.activeSource ? 'Docs View' : 'View Source', !!this.activeSource, pal.amber, () => {
          this.activeSource = this.activeSource ? null : crate.sources[0].file;
        });
      }
    }
    docY += 38;

    // Source viewer mode
    if (this.activeSource) {
      const srcObj = (crate.sources || []).find((s) => s.file === this.activeSource) || crate.sources?.[0];
      if (srcObj) {
        // File selector chips
        let fx = mainX;
        const fy = toY(docY);
        for (const sf of (crate.sources || []).slice(0, 8)) {
          const fw = gl.fontBank.measureWidth(sf.file, FONT_MONO, 10) + 14;
          if (fx + fw > mainX + mainW) break;
          const act = sf.file === srcObj.file;
          if (fy > -30 && fy < H + 30) {
            gl.pushBox(fx, fy, fw, 22, act ? [pal.amber[0], pal.amber[1], pal.amber[2], 0.18] : pal.codeBg, { radius: 3, borderW: 1, border: act ? pal.amber : pal.hairline });
            gl.pushText(sf.file, fx + 7, fy + 14.5, 10, FONT_MONO, act ? pal.amber : pal.muted);
            shell.registerHit({ id: `api-src-${sf.file}`, x: fx, y: fy, w: fw, h: 22, cursor: 'pointer', onClick: () => { this.activeSource = sf.file; } });
          }
          fx += fw + 5;
        }
        docY += 32;

        const lines = (srcObj.code || '').split('\n');
        const lineH = 17;
        const boxH = lines.length * lineH + 24;
        const by = toY(docY);
        if (by + boxH > -40 && by < H + 40) {
          gl.pushBox(mainX, by, mainW, boxH, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
          const firstVis = Math.max(0, Math.floor((-by - 40) / lineH));
          const lastVis = Math.min(lines.length, Math.ceil((H - by + 40) / lineH));
          for (let i = firstVis; i < lastVis; i++) {
            const ly = by + 22 + i * lineH;
            gl.pushText(String(i + 1).padStart(4, ' '), mainX + 8, ly, 10.5, FONT_MONO, pal.dim);
            const ln = lines[i];
            const isComment = ln.trim().startsWith('//');
            const isPub = /^\s*pub\s+/.test(ln);
            gl.pushText(ln.slice(0, 108), mainX + 48, ly, 10.5, FONT_MONO, isComment ? pal.emerald : (isPub ? pal.cyan : pal.ink));
          }
        }
        docY += boxH + 40;
      }
      this.totalHeight = docY + 60;
      return;
    }

    // Documentation items list
    const items = (crate.items || []).filter((it) => {
      if (this.activeModule && it.module !== this.activeModule) return false;
      if (q && !it.name.toLowerCase().includes(q) && !(it.sig || '').toLowerCase().includes(q) && !(it.doc || '').toLowerCase().includes(q)) return false;
      return true;
    });

    gl.pushText(`PUBLIC API SYMBOLS (${items.length})`, mainX, toY(docY + 12), 10, FONT_MONO_BOLD, pal.muted);
    docY += 22;

    for (const it of items) {
      const docLines = it.doc ? wrapRichRuns([{ t: 'txt', v: it.doc }], mainW - 28, gl.fontBank, 12.5) : [];
      const docH = docLines.reduce((s, l) => s + l.height, 0);
      const cardH = 52 + (docH > 0 ? docH + 8 : 0);
      const cy = toY(docY);
      if (cy + cardH > -30 && cy < H + 30) {
        const kCol = it.kind === 'struct' ? pal.cyan : it.kind === 'trait' ? pal.emerald : it.kind === 'enum' ? pal.amber : pal.ink;
        gl.pushBox(mainX, cy, mainW, cardH, pal.bgElev, { radius: 4, borderW: 1, border: pal.hairline });
        gl.pushBox(mainX, cy, 3, cardH, kCol);
        gl.pushText(it.kind.toUpperCase(), mainX + 14, cy + 20, 9.5, FONT_MONO_BOLD, kCol);
        gl.pushText(it.sig || it.name, mainX + 14, cy + 39, 12, FONT_MONO_BOLD, pal.ink);
        if (it.file) {
          const fw = gl.fontBank.measureWidth(it.file, FONT_MONO, 9.5);
          gl.pushText(it.file, mainX + mainW - fw - 12, cy + 20, 9.5, FONT_MONO, pal.muted);
          shell.registerHit({
            id: `api-item-src-${it.module}-${it.name}`, x: mainX + mainW - fw - 16, y: cy + 6, w: fw + 12, h: 20, cursor: 'pointer',
            onClick: () => { this.activeSource = it.file; shell.scrollTo(0); },
          });
        }
        if (docLines.length > 0) drawWrappedRichLines(gl, docLines, mainX + 14, cy + 48, pal, pal.muted);
      }
      docY += cardH + 10;
    }

    this.totalHeight = docY + 80;
  }
}
