// VectorUX Flipper Zero Hardware Web Emulator
// Executes the real compiled #![no_std] Q16.16 Rust Flipper Zero core (vux_flipper_showcase.wasm, 0 imports)
// with the exact Furi event loop from flipper/vectorux_showcase/vux_showcase.c on a 128x64 ST7567 LCD.
(() => {
  const MODE_SPLASH = 0;
  const MODE_MENU = 1;
  const MODE_MAZE = 2;
  const MODE_VIEW = 3;

  const MODE_NAMES = ['SPLASH', 'MENU (7 APPS)', '3D RAYCAST MAZE', '3D BSP VIEWER'];
  const SCENE_NAMES = ['1/6 BSP 3D OCCLUSION', '2/6 TORUS ORBITAL', '3/6 CAPSULE 3D', '4/6 BEZIER RIBBONS', '5/6 FULL 3D SCENE', '6/6 SYS TELEMETRY'];

  const canvas = document.getElementById('flipperLcd');
  if (!canvas) return;
  const ctx = canvas.getContext('2d', { alpha: false });
  const imgData = ctx.createImageData(512, 256);
  const pxBuf = imgData.data;

  const statusEl = document.getElementById('flipperStatus');
  const modeEl = document.getElementById('flipperMode');
  const metricEl = document.getElementById('flipperMetrics');
  const vramHexEl = document.getElementById('flipperVramHex');

  const st = {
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

  let wasmEx = null;
  let wasmMem = null;
  let vramPtr = 0;
  let tickTimer = null;

  function renderCurrent() {
    if (!wasmEx) return;
    if (st.mode === MODE_SPLASH) {
      st.lastRet = wasmEx.vux_wasm_splash(st.splashTick >>> 0);
    } else if (st.mode === MODE_MENU) {
      st.lastRet = wasmEx.vux_wasm_menu(st.menuIdx & 0xff);
    } else if (st.mode === MODE_MAZE) {
      st.lastRet = wasmEx.vux_wasm_maze_render(st.mazeAng | 0, st.mazeMap & 1);
    } else {
      st.lastRet = wasmEx.vux_wasm_frame(st.scene & 0xff, st.rotStep | 0, st.wireframe & 1, st.showHud & 1);
    }

    // Blit real 1,024-byte ST7567 1-bit VRAM into authentic 512x256 orange #FF8C00 pixel lattice
    let lit = 0;
    for (let y = 0; y < 256; y++) {
      const sy = y >> 2;
      const gridY = (y & 3) === 3;
      const rowBase = vramPtr + sy * 16;
      const outRow = y * 512 * 4;
      for (let x = 0; x < 512; x++) {
        const sx = x >> 2;
        const gridX = (x & 3) === 3;
        const on = (wasmMem[rowBase + (sx >> 3)] & (0x80 >> (sx & 7))) !== 0;
        const o = outRow + x * 4;
        if (on) {
          pxBuf[o] = 18;
          pxBuf[o + 1] = 12;
          pxBuf[o + 2] = 6;
          if (!gridX && !gridY && (x & 3) === 0 && (y & 3) === 0) lit++;
        } else if (gridX || gridY) {
          pxBuf[o] = 232;
          pxBuf[o + 1] = 128;
          pxBuf[o + 2] = 0;
        } else {
          pxBuf[o] = 255;
          pxBuf[o + 1] = 144;
          pxBuf[o + 2] = 0;
        }
        pxBuf[o + 3] = 255;
      }
    }
    ctx.putImageData(imgData, 0, 0);
    st.litPx = lit;
    st.frameCount++;

    if (modeEl) {
      const sub = st.mode === MODE_VIEW ? ` · ${SCENE_NAMES[st.scene]}` : (st.mode === MODE_MAZE ? ` · ANG=${st.mazeAng} MAP=${st.mazeMap ? 'ON' : 'OFF'}` : '');
      modeEl.textContent = `${MODE_NAMES[st.mode]}${sub}`;
    }
    if (metricEl) {
      metricEl.textContent = `VRAM: 1,024 B (1-bit) | LIT: ${lit}/8,192 px | Z-BUF: 0 B | WIRE: ${st.wireframe ? 'ON' : 'OFF'} | RET: ${st.lastRet}`;
    }
    if (vramHexEl && (st.frameCount % 3 === 1 || st.mode !== MODE_VIEW)) {
      let lines = [];
      for (let r = 0; r < 8; r++) {
        const off = r * 16;
        let rowHex = off.toString(16).padStart(4, '0') + ': ';
        for (let c = 0; c < 16; c++) {
          rowHex += wasmMem[vramPtr + off + c].toString(16).padStart(2, '0') + ' ';
        }
        lines.push(rowHex.trimEnd());
      }
      vramHexEl.textContent = lines.join('\n') + '\n... (1,024 bytes total ST7567 packed bitplane)';
    }
  }

  // Exact faithful Furi InputEvent dispatcher matching flipper/vectorux_showcase/vux_showcase.c
  function dispatchKey(key, isLong = false) {
    if (!wasmEx) return;
    if (st.mode === MODE_SPLASH) {
      if (key === 'back') {
        st.splashTick = 0;
      } else {
        st.mode = MODE_MENU;
      }
    } else if (st.mode === MODE_MENU) {
      if (key === 'up') st.menuIdx = (st.menuIdx + 6) % 7;
      else if (key === 'down') st.menuIdx = (st.menuIdx + 1) % 7;
      else if (key === 'ok') {
        if (st.menuIdx === 0) {
          st.mode = MODE_MAZE;
        } else {
          st.scene = st.menuIdx - 1;
          st.mode = MODE_VIEW;
        }
      } else if (key === 'back') {
        st.splashTick = 0;
        st.mode = MODE_SPLASH;
      }
    } else if (st.mode === MODE_MAZE) {
      if (key === 'back') {
        st.menuIdx = 0;
        st.mode = MODE_MENU;
      } else if (key === 'ok') {
        st.mazeMap = st.mazeMap ? 0 : 1;
      } else if (key === 'up') {
        wasmEx.vux_wasm_maze_move(st.mazeAng | 0, 1);
      } else if (key === 'down') {
        wasmEx.vux_wasm_maze_move(st.mazeAng | 0, -1);
      } else if (key === 'left') {
        st.mazeAng = (st.mazeAng + 31) & 31;
      } else if (key === 'right') {
        st.mazeAng = (st.mazeAng + 1) & 31;
      }
    } else {
      // MODE_VIEW
      if (key === 'back') {
        st.menuIdx = st.scene + 1;
        st.mode = MODE_MENU;
      } else if (key === 'ok') {
        if (isLong) st.autoSpin = !st.autoSpin;
        else st.wireframe = st.wireframe ? 0 : 1;
      } else if (key === 'up') {
        st.scene = (st.scene + 5) % 6;
      } else if (key === 'down') {
        st.scene = (st.scene + 1) % 6;
      } else if (key === 'left') {
        st.autoSpin = false;
        st.rotStep -= 1;
      } else if (key === 'right') {
        st.autoSpin = false;
        st.rotStep += 1;
      }
    }
    renderCurrent();
  }

  function startLoop() {
    if (tickTimer) clearInterval(tickTimer);
    tickTimer = setInterval(() => {
      if (!wasmEx) return;
      if (st.mode === MODE_SPLASH) {
        st.splashTick += 1;
        if (st.splashTick >= 38) st.mode = MODE_MENU;
        renderCurrent();
      } else if (st.mode === MODE_VIEW && st.autoSpin) {
        st.rotStep += 1;
        renderCurrent();
      }
    }, 65);
  }

  // Wire hardware D-pad & Back buttons (short click + hold > 450ms for long press)
  document.querySelectorAll('[data-f0-key]').forEach((btn) => {
    const key = btn.dataset.f0Key;
    let pressTimer = null;
    let firedLong = false;
    let isPressed = false;
    btn.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      isPressed = true;
      firedLong = false;
      pressTimer = setTimeout(() => {
        firedLong = true;
        dispatchKey(key, true);
      }, 450);
    });
    const endPress = () => {
      if (!isPressed) return;
      isPressed = false;
      if (pressTimer) { clearTimeout(pressTimer); pressTimer = null; }
      if (!firedLong) dispatchKey(key, false);
    };
    btn.addEventListener('pointerup', endPress);
    btn.addEventListener('pointercancel', () => {
      isPressed = false;
      if (pressTimer) { clearTimeout(pressTimer); pressTimer = null; }
    });
  });

  // Quick-jump preset buttons
  document.querySelectorAll('[data-f0-preset]').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('[data-f0-preset]').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      const p = btn.dataset.f0Preset;
      if (p === 'splash') { st.mode = MODE_SPLASH; st.splashTick = 12; }
      else if (p === 'menu') { st.mode = MODE_MENU; }
      else if (p === 'maze') { wasmEx && wasmEx.vux_wasm_maze_reset(); st.mazeAng = 0; st.mazeMap = 1; st.mode = MODE_MAZE; }
      else if (p === 'bsp') { st.scene = 0; st.wireframe = 0; st.autoSpin = true; st.mode = MODE_VIEW; }
      else if (p === 'wire') { st.scene = 0; st.wireframe = 1; st.autoSpin = true; st.mode = MODE_VIEW; }
      else if (p === 'telemetry') { st.scene = 5; st.mode = MODE_VIEW; }
      renderCurrent();
    });
  });

  // Keyboard support when Flipper stage focused or on /flipper/ page
  window.addEventListener('keydown', (e) => {
    if (document.activeElement && ['INPUT', 'TEXTAREA'].includes(document.activeElement.tagName)) return;
    if (document.getElementById('searchOverlay')?.classList.contains('open')) return;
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
      dispatchKey(k, e.shiftKey);
    }
  });

  async function boot() {
    const wasmUrl = canvas.dataset.wasmUrl || './vux_flipper_showcase.wasm';
    try {
      const resp = await fetch(wasmUrl);
      if (!resp.ok) throw new Error(`HTTP ${resp.status} loading ${wasmUrl}`);
      const bytes = await resp.arrayBuffer();
      const mod = await WebAssembly.compile(bytes);
      const imps = WebAssembly.Module.imports(mod).length;
      const inst = await WebAssembly.instantiate(mod);
      wasmEx = inst.exports;
      wasmMem = new Uint8Array(wasmEx.memory.buffer);
      vramPtr = wasmEx.vux_wasm_vram_ptr();
      wasmEx.vux_wasm_maze_reset();
      if (statusEl) {
        statusEl.textContent = `ONLINE // Real Rust no_std Q16.16 WASM (${bytes.byteLength.toLocaleString()} B · ${imps} host imports)`;
      }
      renderCurrent();
      startLoop();
    } catch (err) {
      if (statusEl) statusEl.textContent = `ERROR // ${err.message}`;
      console.error(err);
    }
  }

  boot();
})();
