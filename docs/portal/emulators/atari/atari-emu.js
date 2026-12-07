// VectorUX Web Hatari v2.6.1 Controller — Atari 520STfm / 1040ST (Shadow Dojo OS v2.5.0)
(() => {
  const params = new URLSearchParams(window.location.search);
  const monitor = params.get('monitor') === 'mono' ? 'mono' : 'rgb';
  const memsize = monitor === 'mono' ? '1' : '0';
  const soundOn = params.get('sound') === 'on';

  const canvas = document.getElementById('canvas');
  const overlay = document.getElementById('atariOverlay');
  const overlayTitle = document.getElementById('atariOverlayTitle');
  const statusEl = document.getElementById('atariStatus');
  const logEl = document.getElementById('atariLog');
  const turboBtn = document.getElementById('atariTurboBtn');
  if (!canvas) return;

  // Highlight active monitor profile link
  document.querySelectorAll('[data-atari-profile]').forEach((a) => {
    a.classList.toggle('active', a.dataset.atariProfile === monitor);
  });

  window.VUX_HATARI_ARGS = [
    '--machine', 'st',
    '--memsize', memsize,
    '--monitor', monitor,
    '--fast-boot', 'on',
    '--fast-forward', 'on',
    '--sound', soundOn ? 'on' : 'off',
    '--borders', 'off',
    '--drive-led', 'off',
    '--statusbar', 'false',
    '--tos', '/share/hatari/tos.img',
    '--disk-a', '/share/hatari/atari-st-os.st',
  ];

  let turboActive = true;
  let booted = false;
  const logLines = [];

  function appendLog(line) {
    const clean = String(line || '').trim();
    if (!clean || clean.includes('Bus Error reading at address')) return;
    logLines.push(clean);
    if (logLines.length > 40) logLines.shift();
    if (logEl) {
      logEl.textContent = logLines.join('\n');
      logEl.scrollTop = logEl.scrollHeight;
    }
  }

  function setTurbo(on) {
    turboActive = !!on;
    if (window.Module && typeof window.Module._Configuration_ChangeFastForward === 'function') {
      window.Module._Configuration_ChangeFastForward(turboActive ? 1 : 0);
    }
    if (turboBtn) {
      turboBtn.textContent = `Turbo Boot: ${turboActive ? 'ON' : 'OFF (8 MHz)'}`;
      turboBtn.classList.toggle('accent', turboActive);
    }
  }

  window.Module = {
    preRun: [],
    postRun: [],
    canvas: (() => {
      canvas.addEventListener('webglcontextlost', (e) => {
        e.preventDefault();
        if (statusEl) statusEl.textContent = 'WebGL context lost — reload page to restart Atari ST.';
      }, false);
      return canvas;
    })(),
    print: (text) => appendLog(text),
    printErr: (text) => appendLog(text),
    setStatus: (text) => {
      if (!text) return;
      if (statusEl) statusEl.textContent = text;
      if (overlayTitle) overlayTitle.textContent = text;
    },
    totalDependencies: 0,
    monitorRunDependencies: function (left) {
      this.totalDependencies = Math.max(this.totalDependencies, left);
      if (left === 0 && !booted) {
        booted = true;
        if (overlay) overlay.classList.add('hidden');
        const profileLbl = monitor === 'mono' ? 'ATARI 1040ST (1 MiB SM124 1-BIT MONO)' : 'ATARI 520STfm (512 KiB RGB 640×200)';
        if (statusEl) statusEl.textContent = `BOOTING // ${profileLbl} — Turbo floppy load (~5s)...`;
        appendLog(`Mounted EmuTOS 1.4 GPLv2 + Shadow Dojo OS v2.5.0 (${profileLbl})`);
        // Auto-drop fast-forward to true 8 MHz 60 Hz timing once floppy boot + CLI prompt complete
        setTimeout(() => {
          if (turboActive) {
            setTurbo(false);
            if (statusEl) statusEl.textContent = `LIVE 8 MHz // ${profileLbl} — Click screen to type or use F-keys`;
          }
        }, 7600);
      }
    },
  };

  // Synthetic SDL2 key injector with 85ms hold for reliable MC68000 IKBD scan capture
  const KEY_MAP = {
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

  function makeKeySpec(ch) {
    if (KEY_MAP[ch]) return KEY_MAP[ch];
    const up = ch.toUpperCase();
    const cc = up.charCodeAt(0);
    if (up >= 'A' && up <= 'Z') return { key: ch.toLowerCase(), code: 'Key' + up, keyCode: cc };
    if (up >= '0' && up <= '9') return { key: up, code: 'Digit' + up, keyCode: cc };
    if (ch === ' ') return { key: ' ', code: 'Space', keyCode: 32 };
    return { key: ch, code: '', keyCode: cc };
  }

  function sendKey(spec, holdMs = 85) {
    return new Promise((resolve) => {
      canvas.focus();
      const opts = {
        key: spec.key,
        code: spec.code,
        keyCode: spec.keyCode,
        which: spec.keyCode,
        bubbles: true,
        cancelable: true,
      };
      window.dispatchEvent(new KeyboardEvent('keydown', opts));
      document.dispatchEvent(new KeyboardEvent('keydown', opts));
      setTimeout(() => {
        window.dispatchEvent(new KeyboardEvent('keyup', opts));
        document.dispatchEvent(new KeyboardEvent('keyup', opts));
        setTimeout(resolve, 45);
      }, holdMs);
    });
  }

  let macroBusy = false;
  async function typeCommand(cmd) {
    if (macroBusy) return;
    macroBusy = true;
    try {
      for (const ch of cmd) {
        await sendKey(makeKeySpec(ch), 65);
      }
      await sendKey(KEY_MAP.Enter, 80);
    } finally {
      macroBusy = false;
    }
  }

  document.querySelectorAll('[data-st-key]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const k = btn.dataset.stKey;
      sendKey(makeKeySpec(k), 95);
    });
  });

  document.querySelectorAll('[data-st-cmd]').forEach((btn) => {
    btn.addEventListener('click', () => {
      typeCommand(btn.dataset.stCmd);
    });
  });

  // Mobile soft-keyboard CLI command sender (since mobile browsers do not show soft keyboard for WebGL canvas)
  const cmdForm = document.getElementById('atariCmdForm');
  const cmdInput = document.getElementById('atariCmdInput');
  if (cmdForm && cmdInput) {
    cmdForm.addEventListener('submit', (e) => {
      e.preventDefault();
      const val = cmdInput.value.trim();
      if (!val) return;
      cmdInput.value = '';
      cmdInput.blur();
      typeCommand(val);
    });
  }

  if (turboBtn) {
    turboBtn.addEventListener('click', () => setTurbo(!turboActive));
  }

  const resetBtn = document.getElementById('atariResetBtn');
  if (resetBtn) {
    resetBtn.addEventListener('click', () => {
      if (window.Module && typeof window.Module._Reset_Cold === 'function') {
        setTurbo(true);
        window.Module._Reset_Cold();
        appendLog('Cold reset triggered (_Reset_Cold)');
        setTimeout(() => setTurbo(false), 6200);
      }
    });
  }

  const fsBtn = document.getElementById('atariFsBtn');
  if (fsBtn) {
    fsBtn.addEventListener('click', () => {
      if (window.Module && typeof window.Module.requestFullscreen === 'function') {
        window.Module.requestFullscreen(false, false);
      } else if (canvas.requestFullscreen) {
        canvas.requestFullscreen().catch(() => {});
      }
    });
  }

  // Prevent arrow keys & spacebar from scrolling page when canvas is focused
  window.addEventListener('keydown', (e) => {
    if (document.activeElement === canvas && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', ' ', 'F1', 'F2', 'F4', 'F5', 'F6', 'F7'].includes(e.key)) {
      e.preventDefault();
    }
  }, { passive: false });

  // Load Hatari WASM runtime
  const s = document.createElement('script');
  s.async = true;
  s.src = './hatari.js';
  s.onerror = () => {
    if (statusEl) statusEl.textContent = 'ERROR // Failed to load hatari.js';
  };
  document.body.appendChild(s);
})();
