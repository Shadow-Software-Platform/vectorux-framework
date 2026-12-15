// VectorUX Pure-Vector Hardware Emulator Controllers:
//   1. Live Flipper Zero (#![no_std] Q16.16 Rust WASM, 0 host imports, R8UI 1,024 B VRAM -> WebGL2 SDF LCD)
//   2. Live Atari 520STfm / 1040ST (Web Hatari v2.6.1 offscreen -> WebGL2 CRT Phosphor Beam Shader)
// Zero HTML/CSS UI chrome, zero Canvas2D cpu-pixel-blit/bitmap-glyph-blit (DIR-01 / DIR-05).

import { FONT_MONO, FONT_MONO_BOLD, FONT_SANS, FONT_SANS_BOLD } from './vux-fonts.js';

// =========================================================================
// 1. Live Flipper Zero Hardware Web Emulator (100% VectorUX WebGL2!)
// =========================================================================
const MODE_SPLASH = 0;
const MODE_MENU = 1;
const MODE_MAZE = 2;
const MODE_VIEW = 3;
const MODE_NAMES = ['SPLASH', 'MENU (7 APPS)', '3D RAYCAST MAZE', '3D BSP VIEWER'];
const SCENE_NAMES = ['1/6 BSP 3D OCCLUSION', '2/6 TORUS ORBITAL', '3/6 CAPSULE 3D', '4/6 BEZIER RIBBONS', '5/6 FULL 3D SCENE', '6/6 SYS TELEMETRY'];

export class FlipperVectorEmulator {
  constructor(wasmUrl) {
    this.wasmUrl = wasmUrl;
    this.ready = false;
    this.status = 'BOOTING // Loading vux_flipper_showcase.wasm...';
    this.modeText = 'MODE: 3D RAYCAST MAZE';
    this.metricsText = 'VRAM: 1,024 B (1-bit) | Z-BUF: 0 B | WIRE: OFF';
    this.vramHexLines = ['Waiting for first frame...'];
    this.activePreset = 'maze';

    this.st = {
      mode: MODE_MAZE,
      splashTick: 0,
      menuIdx: 0,
      scene: 0,
      rotStep: 0,
      wireframe: 0,
      showHud: 1,
      autoSpin: true,
      mazeAng: 0,
      mazeMap: 1,
      lastRet: 0,
      litPx: 0,
      frameCount: 0,
    };

    this.wasmEx = null;
    this.wasmMem = null;
    this.vramPtr = 0;
    this.vramSlice = new Uint8Array(1024);
    this.lastTick = performance.now();
    this._boot();
  }

  async _boot() {
    try {
      const resp = await fetch(this.wasmUrl);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const bytes = await resp.arrayBuffer();
      const mod = await WebAssembly.compile(bytes);
      const imports = WebAssembly.Module.imports(mod);
      if (imports.length !== 0) throw new Error(`Expected 0 WASM imports, got ${imports.length}`);
      const inst = await WebAssembly.instantiate(mod, {});
      this.wasmEx = inst.exports;
      this.wasmMem = new Uint8Array(this.wasmEx.memory.buffer);
      this.vramPtr = this.wasmEx.vux_wasm_vram_ptr() >>> 0;
      this.wasmEx.vux_wasm_maze_reset();
      this.status = `LIVE // #![no_std] Q16.16 Rust WASM (${bytes.byteLength.toLocaleString()} B, 0 host imports)`;
      this.ready = true;
      this._renderCurrent();
    } catch (err) {
      this.status = `ERROR // ${err.message || err}`;
    }
  }

  _renderCurrent() {
    if (!this.wasmEx) return;
    const s = this.st;
    if (s.mode === MODE_SPLASH) s.lastRet = this.wasmEx.vux_wasm_splash(s.splashTick >>> 0);
    else if (s.mode === MODE_MENU) s.lastRet = this.wasmEx.vux_wasm_menu(s.menuIdx & 0xff);
    else if (s.mode === MODE_MAZE) s.lastRet = this.wasmEx.vux_wasm_maze_render(s.mazeAng | 0, s.mazeMap & 1);
    else s.lastRet = this.wasmEx.vux_wasm_frame(s.scene & 0xff, s.rotStep | 0, s.wireframe & 1, s.showHud & 1);

    this.vramSlice.set(this.wasmMem.subarray(this.vramPtr, this.vramPtr + 1024));

    let lit = 0;
    for (let i = 0; i < 1024; i++) {
      let b = this.vramSlice[i];
      while (b) { lit += b & 1; b >>= 1; }
    }
    s.litPx = lit;
    s.frameCount++;

    const sub = s.mode === MODE_VIEW ? ` · ${SCENE_NAMES[s.scene]}` : (s.mode === MODE_MAZE ? ` · ANG=${s.mazeAng} MAP=${s.mazeMap ? 'ON' : 'OFF'}` : '');
    this.modeText = `MODE: ${MODE_NAMES[s.mode]}${sub}`;
    this.metricsText = `VRAM: 1,024 B (1-bit) | LIT: ${lit}/8,192 px | Z-BUF: 0 B | WIRE: ${s.wireframe ? 'ON' : 'OFF'} | RET: ${s.lastRet}`;

    if (s.frameCount % 3 === 1 || s.mode !== MODE_VIEW) {
      const lines = [];
      for (let r = 0; r < 8; r++) {
        const off = r * 16;
        let rowHex = off.toString(16).padStart(4, '0') + ': ';
        for (let c = 0; c < 16; c++) rowHex += this.vramSlice[off + c].toString(16).padStart(2, '0') + ' ';
        lines.push(rowHex.trimEnd());
      }
      lines.push('... (1,024 bytes total ST7567 packed bitplane)');
      this.vramHexLines = lines;
    }
  }

  step() {
    if (!this.wasmEx) return;
    const now = performance.now();
    if (now - this.lastTick >= 65) {
      this.lastTick = now;
      if (this.st.mode === MODE_SPLASH) {
        this.st.splashTick += 1;
        if (this.st.splashTick >= 38) this.st.mode = MODE_MENU;
        this._renderCurrent();
      } else if (this.st.mode === MODE_VIEW && this.st.autoSpin) {
        this.st.rotStep += 1;
        this._renderCurrent();
      }
    }
  }

  selectPreset(p) {
    this.activePreset = p;
    const s = this.st;
    if (p === 'splash') { s.mode = MODE_SPLASH; s.splashTick = 12; }
    else if (p === 'menu') { s.mode = MODE_MENU; }
    else if (p === 'maze') { if (this.wasmEx) this.wasmEx.vux_wasm_maze_reset(); s.mazeAng = 0; s.mazeMap = 1; s.mode = MODE_MAZE; }
    else if (p === 'bsp') { s.scene = 0; s.wireframe = 0; s.autoSpin = true; s.mode = MODE_VIEW; }
    else if (p === 'wire') { s.scene = 0; s.wireframe = 1; s.autoSpin = true; s.mode = MODE_VIEW; }
    else if (p === 'telemetry') { s.scene = 5; s.mode = MODE_VIEW; }
    this._renderCurrent();
  }

  dispatchKey(key, isLong = false) {
    if (!this.wasmEx) return;
    const s = this.st;
    if (s.mode === MODE_SPLASH) {
      if (key === 'back') s.splashTick = 0;
      else s.mode = MODE_MENU;
    } else if (s.mode === MODE_MENU) {
      if (key === 'up') s.menuIdx = (s.menuIdx + 6) % 7;
      else if (key === 'down') s.menuIdx = (s.menuIdx + 1) % 7;
      else if (key === 'ok') {
        if (s.menuIdx === 0) s.mode = MODE_MAZE;
        else { s.scene = s.menuIdx - 1; s.mode = MODE_VIEW; }
      } else if (key === 'back') { s.splashTick = 0; s.mode = MODE_SPLASH; }
    } else if (s.mode === MODE_MAZE) {
      if (key === 'back') { s.menuIdx = 0; s.mode = MODE_MENU; }
      else if (key === 'ok') s.mazeMap = s.mazeMap ? 0 : 1;
      else if (key === 'up') this.wasmEx.vux_wasm_maze_move(s.mazeAng | 0, 1);
      else if (key === 'down') this.wasmEx.vux_wasm_maze_move(s.mazeAng | 0, -1);
      else if (key === 'left') s.mazeAng = (s.mazeAng + 31) & 31;
      else if (key === 'right') s.mazeAng = (s.mazeAng + 1) & 31;
    } else {
      if (key === 'back') { s.menuIdx = s.scene + 1; s.mode = MODE_MENU; }
      else if (key === 'ok') {
        if (isLong) s.autoSpin = !s.autoSpin;
        else s.wireframe = s.wireframe ? 0 : 1;
      } else if (key === 'up') s.scene = (s.scene + 5) % 6;
      else if (key === 'down') s.scene = (s.scene + 1) % 6;
      else if (key === 'left') { s.autoSpin = false; s.rotStep -= 1; }
      else if (key === 'right') { s.autoSpin = false; s.rotStep += 1; }
    }
    this._renderCurrent();
  }

  handleKeyDown(e) {
    const map = {
      ArrowUp: 'up', w: 'up', W: 'up',
      ArrowDown: 'down', s: 'down', S: 'down',
      ArrowLeft: 'left', a: 'left', A: 'left',
      ArrowRight: 'right', d: 'right', D: 'right',
      Enter: 'ok', ' ': 'ok',
      Escape: 'back', Backspace: 'back',
    };
    const k = map[e.key];
    if (k) {
      e.preventDefault();
      this.dispatchKey(k, e.shiftKey);
      return true;
    }
    return false;
  }

  renderWidget(gl, x, y, w, h, pal, registerHit) {
    this.step();
    const isNarrow = w < 780;
    const leftW = isNarrow ? w : Math.round(w * 0.62);
    const rightX = isNarrow ? x : x + leftW + 26;
    const rightW = isNarrow ? w : w - leftW - 26;

    // Top 6-mode underline navigation strip matching prod_flipper.png!
    const tabs = [
      ['splash', 'SPLASH', () => this.selectPreset('splash')],
      ['menu',   'MENU (7 APPS)', () => this.selectPreset('menu')],
      ['maze',   '3D RAYCAST MAZE', () => this.selectPreset('maze')],
      ['bsp',    '3D BSP SOLID', () => this.selectPreset('bsp')],
      ['wire',   '3D BSP WIREFRAME', () => this.selectPreset('wire')],
      ['sys',    'SYS TELEMETRY', () => this.selectPreset('telemetry')],
    ];
    let tx = x;
    const curModeUp = String(this.modeText || '').toUpperCase();
    for (const [tk, lbl, fn] of tabs) {
      const bw = gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10, 0.5) + 4;
      if (tx + bw > x + w) break;
      const isAct = (tk === 'maze' && curModeUp.includes('MAZE')) || (tk === 'splash' && curModeUp.includes('SPLASH')) || (tk === 'menu' && curModeUp.includes('MENU')) || (tk === 'bsp' && curModeUp.includes('BSP') && !curModeUp.includes('WIRE: ON')) || (tk === 'wire' && curModeUp.includes('WIRE: ON')) || (tk === 'sys' && curModeUp.includes('SYS'));
      gl.pushText(lbl, tx, y + 14, 10, isAct ? FONT_MONO_BOLD : FONT_MONO, isAct ? pal.cyan : pal.muted, { letterSpacing: 0.5 });
      if (isAct) gl.pushBox(tx, y + 20, bw, 2, pal.cyan);
      registerHit({ id: `f0-tab-${tk}`, x: tx, y, w: bw, h: 24, cursor: 'pointer', onClick: fn });
      tx += bw + 14;
    }
    gl.pushBox(x, y + 22, w, 1, pal.hairline);

    // Sleek Dark Obsidian Hardware Bezel with Glowing Amber-Orange Outline (matching prod_flipper.png!)
    const by0 = y + 36;
    const lcdW = isNarrow ? Math.min(leftW - 28, 420) : Math.min(Math.round(leftW * 0.68), 420);
    const lcdH = Math.round(lcdW * 0.5);
    const chassisH = isNarrow ? (lcdH + 206) : Math.max(244, lcdH + 34);
    const orangeGlow = [0.98, 0.52, 0.04, 0.88];

    gl.pushBox(x, by0, leftW, chassisH, [0.035, 0.052, 0.095, 0.96], {
      radius: 4, borderW: 1.4, border: [0.98, 0.52, 0.04, 0.55], glow: 8,
    });
    // Crisp glowing orange bezel around 128x64 ST7567 LCD
    const bx = isNarrow ? (x + (leftW - lcdW - 8) * 0.5) : (x + 16);
    const by = by0 + Math.round((isNarrow ? 16 : (chassisH - lcdH - 8) * 0.5));
    gl.pushBox(bx - 3, by - 3, lcdW + 6, lcdH + 6, [0.08, 0.05, 0.02, 1.0], {
      radius: 3, borderW: 1.6, border: orangeGlow, glow: 10,
    });
    gl.drawFlipperLcd(this.vramSlice, bx, by, lcdW, lcdH);

    // Tactile Dark D-Pad + Glowing Orange OK + BACK [ESC] RIGHT BESIDE LCD (desktop) / below (mobile)
    const btnSz = isNarrow ? 48 : 38;
    const gap = 5;
    const dpadCx = isNarrow ? (x + leftW * 0.5) : (bx + lcdW + (leftW - (bx - x + lcdW)) * 0.5);
    const dpadCy = isNarrow ? (by + lcdH + 74) : (by0 + chassisH * 0.41);
    const dpadButtons = [
      { key: 'up',    lbl: 'UP', dx: 0,  dy: -(btnSz + gap) },
      { key: 'down',  lbl: 'DN', dx: 0,  dy: (btnSz + gap) },
      { key: 'left',  lbl: 'LT', dx: -(btnSz + gap), dy: 0 },
      { key: 'right', lbl: 'RT', dx: (btnSz + gap),  dy: 0 },
      { key: 'ok',    lbl: 'OK', dx: 0,  dy: 0, ok: true },
    ];
    for (const b of dpadButtons) {
      const rx = dpadCx + b.dx - btnSz * 0.5;
      const ry = dpadCy + b.dy - btnSz * 0.5;
      gl.pushBox(rx, ry, btnSz, btnSz, b.ok ? [0.78, 0.42, 0.06, 0.36] : [0.07, 0.10, 0.16, 0.94], {
        radius: 3, borderW: 1.2, border: b.ok ? orangeGlow : [0.98, 0.52, 0.04, 0.42],
      });
      const tw = gl.fontBank.measureWidth(b.lbl, FONT_MONO_BOLD, 10);
      gl.pushText(b.lbl, rx + (btnSz - tw) * 0.5, ry + btnSz * 0.5 + 3.5, 10, FONT_MONO_BOLD, b.ok ? [1.0, 0.72, 0.28, 1] : pal.ink);
      registerHit({
        id: `f0-key-${b.key}`, x: rx, y: ry, w: btnSz, h: btnSz, cursor: 'pointer',
        onClick: () => this.dispatchKey(b.key, false),
      });
    }

    // BACK [ESC] button neatly below D-pad matching prod_flipper.png
    const backW = Math.min(126, btnSz * 3 + gap * 2);
    const backX = dpadCx - backW * 0.5;
    const backY = dpadCy + btnSz * 1.5 + gap + 12;
    gl.pushBox(backX, backY, backW, 30, [0.06, 0.09, 0.15, 0.94], { radius: 3, borderW: 1, border: pal.hairline });
    const bTw = gl.fontBank.measureWidth('BACK [ESC]', FONT_MONO_BOLD, 9.8);
    gl.pushText('BACK [ESC]', backX + (backW - bTw) * 0.5, backY + 19, 9.8, FONT_MONO_BOLD, pal.ink);
    registerHit({
      id: 'f0-key-back', x: backX, y: backY, w: backW, h: 30, cursor: 'pointer',
      onClick: () => this.dispatchKey('back', false),
    });

    // Live Telemetry lines under bezel
    let ly = by0 + chassisH + 22;
    gl.pushText(this.status, x, ly, 11.2, FONT_MONO_BOLD, pal.emerald); ly += 20;
    gl.pushText(this.modeText, x, ly, 11.2, FONT_MONO_BOLD, pal.cyan); ly += 20;
    gl.pushText(this.metricsText, x, ly, 10.8, FONT_MONO, pal.muted);

    // Right column: Download .FAP + Hardware & Keyboard Mapping + Live VRAM Dump (matching prod_flipper.png!)
    let ry = isNarrow ? (ly + 24) : by0;
    gl.pushText('HARDWARE & KEYBOARD MAPPING', rightX, ry + 12, 10.2, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.7 });
    ry += 22;
    gl.pushBox(rightX, ry, rightW, 1, pal.hairline);
    const kRows = [
      ['UP / DOWN (W/S)', 'Select menu app · Walk in 3D Maze · Switch 6 BSP scenes'],
      ['LEFT / RIGHT (A/D)', 'Turn left/right in 3D Maze · Manual orbit in 3D BSP'],
      ['OK (Enter / Space)', 'Launch app · Toggle Maze minimap · Toggle Wireframe'],
      ['BACK (Esc / Bksp)', 'Return to 7-app launcher menu or replay vector splash'],
    ];
    for (const [k, desc] of kRows) {
      ry += 6;
      gl.pushText(k, rightX, ry + 12, 10, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(desc.slice(0, 46), rightX + 122, ry + 12, 10, FONT_SANS, pal.muted);
      ry += 24;
      gl.pushBox(rightX, ry, rightW, 1, pal.hairline);
    }

    ry += 18;
    gl.pushText('LIVE 1,024-BYTE ST7567 PACKED 1-BIT VRAM DUMP', rightX, ry + 12, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.6 });
    const hexBoxH = 164;
    gl.pushBox(rightX, ry + 20, rightW, hexBoxH, pal.codeBg, { radius: 3, borderW: 1, border: pal.hairline });
    gl.pushClip(rightX + 8, ry + 24, rightW - 16, hexBoxH - 8);
    this.vramHexLines.slice(0, 8).forEach((ln, li) => {
      gl.pushText(ln, rightX + 10, ry + 40 + li * 18, 10, FONT_MONO, pal.ink);
    });
    gl.popClip();
  }
}

// =========================================================================
// 2. Live Atari 520STfm / 1040ST Web Hatari v2.6.1 Emulator (100% VectorUX CRT!)
// =========================================================================
const ATARI_KEY_MAP = {
  F1: { key: 'F1', code: 'F1', keyCode: 112 },
  F2: { key: 'F2', code: 'F2', keyCode: 113 },
  F4: { key: 'F4', code: 'F4', keyCode: 115 },
  F5: { key: 'F5', code: 'F5', keyCode: 116 },
  F6: { key: 'F6', code: 'F6', keyCode: 117 },
  F7: { key: 'F7', code: 'F7', keyCode: 118 },
  Escape: { key: 'Escape', code: 'Escape', keyCode: 27 },
  Enter: { key: 'Enter', code: 'Enter', keyCode: 13 },
  ArrowUp: { key: 'ArrowUp', code: 'ArrowUp', keyCode: 38 },
  ArrowDown: { key: 'ArrowDown', code: 'ArrowDown', keyCode: 40 },
  ArrowLeft: { key: 'ArrowLeft', code: 'ArrowLeft', keyCode: 37 },
  ArrowRight: { key: 'ArrowRight', code: 'ArrowRight', keyCode: 39 },
};

export class AtariVectorEmulator {
  constructor() {
    const params = new URLSearchParams(window.location.search);
    this.monitor = params.get('monitor') === 'mono' ? 'mono' : 'rgb';
    this.memsize = this.monitor === 'mono' ? '1' : '0';
    this.soundOn = params.get('sound') === 'on';
    this.turboActive = true;
    this.booted = false;
    this.macroBusy = false;
    this.status = 'INITIALIZING // Fetching Web Hatari v2.6.1...';
    this.logLines = ['Waiting for Web Hatari v2.6.1 runtime...'];
    this.cmdValue = '';

    // Detached off-DOM canvas — intercept Hatari's SDL2 texSubImage2D RGBA framebuffer directly
    // into a raw Uint8Array so our VectorUX WebGL2 CRT shader displays every live 68000 frame!
    this.offCanvas = document.createElement('canvas');
    this.offCanvas.width = 640;
    this.offCanvas.height = this.monitor === 'mono' ? 400 : 200;
    this.offCanvas.getBoundingClientRect = () => ({ left: 0, top: 0, width: this.offCanvas.width, height: this.offCanvas.height, right: this.offCanvas.width, bottom: this.offCanvas.height });
    this.liveFrame = null; // { w, h, data: Uint8Array, dirty: boolean }
    this.liveNonZero = 0;
    this.dojoBooted = false;
    this._seenSplashClear = false;
    this._bootStartMs = 0;
    const rawGetCtx = this.offCanvas.getContext.bind(this.offCanvas);
    this.offCanvas.getContext = (type, attrs) => {
      const ctx = rawGetCtx(type, (type === 'webgl' || type === 'webgl2' || type === 'experimental-webgl')
        ? { ...(attrs || {}), preserveDrawingBuffer: true } : attrs);
      if (ctx && !ctx.__vuxHooked && typeof ctx.texSubImage2D === 'function') {
        ctx.__vuxHooked = true;
        const origSub = ctx.texSubImage2D.bind(ctx);
        ctx.texSubImage2D = (...args) => {
          if (args.length >= 9 && args[8] && args[8].byteLength) {
            const w = args[4], h = args[5], src = args[8];
            const byteLen = w * h * 4;
            if (w >= 160 && h >= 100 && src.byteLength >= byteLen) {
              if (!this.liveFrame || this.liveFrame.w !== w || this.liveFrame.h !== h) {
                this.liveFrame = { w, h, data: new Uint8Array(byteLen), dirty: true };
              }
              const view = new Uint8Array(src.buffer, src.byteOffset, byteLen);
              this.liveFrame.data.set(view);
              this.liveFrame.dirty = true;
              let nz = 0, dark = 0, crimson = 0;
              for (let p = 0; p < byteLen; p += 128) {
                const c0 = view[p], c1 = view[p + 1], c2 = view[p + 2];
                if (c0 + c1 + c2 < 45) dark++;
                else nz++;
                if ((c2 > 130 && c1 < 70 && c0 < 70) || (c0 > 130 && c1 < 70 && c2 < 70)) crimson++;
              }
              this.liveNonZero = nz;
              if (dark > 6000 && nz < 50) this._seenSplashClear = true;
              const isMonoReady = this.monitor === 'mono' && this._seenSplashClear && nz > 200;
              const isRgbReady = dark > 2000 && (crimson >= 3 || (this._seenSplashClear && nz > 240));
              if (!this.dojoBooted && (isRgbReady || isMonoReady)) {
                this.dojoBooted = true;
                if (this.turboActive) {
                  const profileLbl = this.monitor === 'mono' ? 'ATARI 1040ST (1 MiB SM124 1-BIT MONO)' : 'ATARI 520STfm (512 KiB RGB 640×200)';
                  this.setTurbo(false);
                  this.status = `LIVE 8 MHz // ${profileLbl} — Click screen to type or use F-keys`;
                }
              }
            }
          }
          return origSub(...args);
        };
      }
      return ctx;
    };

    this._bootHatari();
  }

  _appendLog(line) {
    const clean = String(line || '').trim();
    if (!clean || clean.includes('Bus Error reading at address')) return;
    this.logLines.push(clean);
    if (this.logLines.length > 24) this.logLines.shift();
  }

  setTurbo(on) {
    this.turboActive = !!on;
    if (window.Module && typeof window.Module._Configuration_ChangeFastForward === 'function') {
      window.Module._Configuration_ChangeFastForward(this.turboActive ? 1 : 0);
    }
  }

  coldReset() {
    if (window.Module && typeof window.Module._Reset_Cold === 'function') {
      this.setTurbo(true);
      window.Module._Reset_Cold();
      this._appendLog('Cold reset triggered (_Reset_Cold)');
      setTimeout(() => this.setTurbo(false), 6200);
    }
  }

  _makeKeySpec(ch) {
    if (ATARI_KEY_MAP[ch]) return ATARI_KEY_MAP[ch];
    const up = ch.toUpperCase();
    const cc = up.charCodeAt(0);
    if (up >= 'A' && up <= 'Z') return { key: ch.toLowerCase(), code: 'Key' + up, keyCode: cc };
    if (up >= '0' && up <= '9') return { key: up, code: 'Digit' + up, keyCode: cc };
    if (ch === ' ') return { key: ' ', code: 'Space', keyCode: 32 };
    return { key: ch, code: '', keyCode: cc };
  }

  sendKey(k, holdMs = 85) {
    const spec = typeof k === 'string' ? this._makeKeySpec(k) : k;
    return new Promise((resolve) => {
      const opts = { key: spec.key, code: spec.code, keyCode: spec.keyCode, which: spec.keyCode, bubbles: true, cancelable: true };
      window.dispatchEvent(new KeyboardEvent('keydown', opts));
      document.dispatchEvent(new KeyboardEvent('keydown', opts));
      setTimeout(() => {
        window.dispatchEvent(new KeyboardEvent('keyup', opts));
        document.dispatchEvent(new KeyboardEvent('keyup', opts));
        setTimeout(resolve, 45);
      }, holdMs);
    });
  }

  async typeCommand(cmd) {
    if (this.macroBusy || !cmd) return;
    this.macroBusy = true;
    try {
      for (const ch of cmd) await this.sendKey(ch, 65);
      await this.sendKey('Enter', 80);
    } finally {
      this.macroBusy = false;
    }
  }

  _bootHatari() {
    window.VUX_HATARI_ARGS = [
      '--machine', 'st',
      '--memsize', this.memsize,
      '--monitor', this.monitor,
      '--fast-boot', 'on',
      '--fast-forward', 'on',
      '--sound', this.soundOn ? 'on' : 'off',
      '--borders', 'off',
      '--drive-led', 'off',
      '--statusbar', 'false',
      '--tos', '/share/hatari/tos.img',
      '--disk-a', '/share/hatari/atari-st-os.st',
    ];

    window.Module = {
      preRun: [],
      postRun: [],
      canvas: this.offCanvas,
      print: (t) => this._appendLog(t),
      printErr: (t) => this._appendLog(t),
      setStatus: (t) => { if (t) this.status = t; },
      totalDependencies: 0,
      monitorRunDependencies: (left) => {
        if (left === 0 && !this.booted) {
          this.booted = true;
          this._bootStartMs = performance.now();
          const profileLbl = this.monitor === 'mono' ? 'ATARI 1040ST (1 MiB SM124 1-BIT MONO)' : 'ATARI 520STfm (512 KiB RGB 640×200)';
          this.status = `BOOTING // ${profileLbl} — Turbo floppy load...`;
          this._appendLog(`Mounted EmuTOS 1.4 GPLv2 + Shadow Dojo OS v2.5.0 (${profileLbl})`);
          // Safety cap: keep Turbo active until live Shadow Dojo OS frame appears (max 18s)
          setTimeout(() => {
            if (this.turboActive) {
              this.setTurbo(false);
              this.status = `LIVE 8 MHz // ${profileLbl} — Click screen to type or use F-keys`;
            }
          }, 18000);
        }
      },
    };

    const s = document.createElement('script');
    s.async = true;
    s.src = './hatari.js';
    s.onerror = () => { this.status = 'ERROR // Failed to load hatari.js'; };
    document.body.appendChild(s);
  }

  renderWidget(gl, x, y, w, h, timeSec, pal, registerHit, shell) {
    const isNarrow = w < 760;
    const leftW = isNarrow ? w : Math.round(w * 0.60);
    const rightX = isNarrow ? x : x + leftW + 20;
    const rightW = isNarrow ? w : w - leftW - 20;

    // Atari ST CRT viewport rendered via WebGL2 analytical CRT phosphor shader!
    const crtW = leftW;
    const crtH = Math.round(crtW * 0.625);
    gl.pushBox(x, y, crtW, crtH, [0.01, 0.02, 0.04, 1.0], { radius: 4, borderW: 1.5, border: pal.hairBright });
    gl.drawAtariCrt(this.liveFrame || this.offCanvas, x + 2, y + 2, crtW - 4, crtH - 4, timeSec);
    if (!this.booted) {
      gl.pushBox(x + 2, y + 2, crtW - 4, crtH - 4, [0.016, 0.027, 0.059, 0.86]);
      gl.pushText('WEB HATARI v2.6.1 // LOADING MC68000 WASM', x + 20, y + crtH * 0.45, 11.5, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(this.status, x + 20, y + crtH * 0.54, 12, FONT_MONO, pal.ink);
    }

    // Command Input Bar + Send button (mobile & desktop friendly!)
    let cy = y + crtH + 10;
    const sendW = 86;
    const inW = leftW - sendW - 8;
    const isFoc = shell.focusedInput && shell.focusedInput.id === 'atariCmdInput';
    gl.pushBox(x, cy, inW, 36, pal.codeBg, { radius: 4, borderW: isFoc ? 1.4 : 1, border: isFoc ? pal.cyan : pal.hairline });
    gl.pushText(this.cmdValue || 'Type Atari command (MAZE, DEMOS, SNAKE, HELP)...', x + 10, cy + 23, 11.5, FONT_MONO, this.cmdValue ? pal.ink : pal.dim);
    registerHit({
      id: 'atariCmdInput', kind: 'input', x, y: cy, w: inW, h: 36, cursor: 'text',
      inputSpec: {
        id: 'atariCmdInput',
        getValue: () => this.cmdValue,
        setValue: (v) => { this.cmdValue = v.toUpperCase(); },
        onSubmit: () => { const c = this.cmdValue.trim(); this.cmdValue = ''; if (c) this.typeCommand(c); },
      },
    });
    gl.pushBox(x + inW + 8, cy, sendW, 36, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.16], { radius: 4, borderW: 1, border: pal.cyan });
    gl.pushText('SEND ↵', x + inW + 24, cy + 23, 11, FONT_MONO_BOLD, pal.cyan);
    registerHit({
      id: 'atariCmdSend', x: x + inW + 8, y: cy, w: sendW, h: 36, cursor: 'pointer',
      onClick: () => { const c = this.cmdValue.trim(); this.cmdValue = ''; if (c) this.typeCommand(c); },
    });
    cy += 46;

    // Function & Directional Keys strip
    const fkeys = [
      ['F1', '[F1] Archive'], ['F2', '[F2] Cipher'], ['F4', '[F4] Splash'], ['F5', '[F5] Lock'],
      ['F6', '[F6] Wireframe', true], ['F7', '[F7] 3D Hub', true],
      ['ArrowUp', '▲'], ['ArrowLeft', '◀'], ['ArrowDown', '▼'], ['ArrowRight', '▶'],
      ['Enter', '[ENTER]'], ['Escape', '[ESC]'],
    ];
    let fx = x;
    for (const [key, lbl, acc] of fkeys) {
      const bw = Math.max(36, gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 10.2) + 14);
      if (fx > x && fx + bw > x + leftW) { fx = x; cy += 34; }
      gl.pushBox(fx, cy, bw, 28, acc ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.14] : pal.bgElev, {
        radius: 3, borderW: 1, border: acc ? pal.emerald : pal.hairline,
      });
      gl.pushText(lbl, fx + 7, cy + 18, 10.2, FONT_MONO_BOLD, acc ? pal.emerald : pal.ink);
      registerHit({ id: `st-key-${key}`, x: fx, y: cy, w: bw, h: 28, cursor: 'pointer', onClick: () => this.sendKey(key, 95) });
      fx += bw + 6;
    }
    cy += 38;

    // CLI Macro buttons
    const macros = ['MAZE', 'DEMOS', 'WIREFRAME ON', 'MINESWP', 'SNAKE', 'SELFTEST'];
    fx = x;
    for (const m of macros) {
      const bw = gl.fontBank.measureWidth(m, FONT_MONO_BOLD, 10.2) + 16;
      if (fx > x && fx + bw > x + leftW) { fx = x; cy += 32; }
      gl.pushBox(fx, cy, bw, 26, [pal.cyan[0], pal.cyan[1], pal.cyan[2], 0.10], { radius: 3, borderW: 1, border: pal.hairBright });
      gl.pushText(m, fx + 8, cy + 17, 10.2, FONT_MONO_BOLD, pal.cyan);
      registerHit({ id: `st-cmd-${m}`, x: fx, y: cy, w: bw, h: 26, cursor: 'pointer', onClick: () => this.typeCommand(m) });
      fx += bw + 6;
    }

    // Right column: Status + Turbo/Reset + Interactive Commands table + Live Machine Telemetry Log (matching prod_atari.png!)
    let ry = isNarrow ? (cy + 40) : y;
    gl.pushText(this.status.slice(0, 56), rightX, ry + 14, 10.8, FONT_MONO_BOLD, pal.emerald);
    ry += 24;
    const tbLbl = `TURBO BOOT: ${this.turboActive ? 'ON' : 'OFF (8 MHz)'}`;
    const tbW = gl.fontBank.measureWidth(tbLbl, FONT_MONO_BOLD, 10.2) + 16;
    gl.pushBox(rightX, ry, tbW, 28, this.turboActive ? [pal.emerald[0], pal.emerald[1], pal.emerald[2], 0.16] : pal.bgElev, { radius: 3, borderW: 1, border: this.turboActive ? pal.emerald : pal.hairline });
    gl.pushText(tbLbl, rightX + 8, ry + 18, 10.2, FONT_MONO_BOLD, this.turboActive ? pal.emerald : pal.ink);
    registerHit({ id: 'atariTurboBtn', x: rightX, y: ry, w: tbW, h: 28, cursor: 'pointer', onClick: () => this.setTurbo(!this.turboActive) });

    const rstW = 88;
    gl.pushBox(rightX + tbW + 8, ry, rstW, 28, pal.bgElev, { radius: 3, borderW: 1, border: pal.hairline });
    gl.pushText('COLD RESET', rightX + tbW + 15, ry + 18, 10.2, FONT_MONO_BOLD, pal.muted);
    registerHit({ id: 'atariResetBtn', x: rightX + tbW + 8, y: ry, w: rstW, h: 28, cursor: 'pointer', onClick: () => this.coldReset() });
    ry += 40;

    gl.pushText('INTERACTIVE COMMANDS (CLICK SCREEN TO TYPE)', rightX, ry + 10, 10, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.6 });
    ry += 18;
    gl.pushBox(rightX, ry, rightW, 1, pal.hairline);
    const cmdRows = [
      ['F7 / DEMOS', 'Open 6-Scene VectorUX Tier-0 3D Showcase Hub'],
      ['MAZE', 'Walkable 3D Q12 DDA Labyrinth (WASD/Arrows + M)'],
      ['F6', 'Toggle Global Pure-Vector Wireframe Mode (DIR-05)'],
      ['F1..F5', 'Archive / Cipher / Splash / Workstation Lock'],
      ['MINESWP / SNAKE', 'Built-in bare-metal userland arcade programs'],
    ];
    for (const [k, desc] of cmdRows) {
      ry += 5;
      gl.pushText(k, rightX, ry + 12, 9.8, FONT_MONO_BOLD, pal.cyan);
      gl.pushText(desc.slice(0, 44), rightX + 102, ry + 12, 9.8, FONT_SANS, pal.muted);
      ry += 22;
      gl.pushBox(rightX, ry, rightW, 1, pal.hairline);
    }
    ry += 14;

    gl.pushText('LIVE MACHINE TELEMETRY', rightX, ry + 12, 10.2, FONT_MONO_BOLD, pal.cyan, { letterSpacing: 0.6 });
    const logH = 160;
    gl.pushBox(rightX, ry + 20, rightW, logH, pal.codeBg, { radius: 4, borderW: 1, border: pal.hairline });
    gl.pushClip(rightX + 8, ry + 24, rightW - 16, logH - 8);
    const tail = this.logLines.slice(-8);
    tail.forEach((ln, li) => {
      gl.pushText(ln, rightX + 10, ry + 38 + li * 17, 10, FONT_MONO, pal.muted);
    });
    gl.popClip();
  }
}
