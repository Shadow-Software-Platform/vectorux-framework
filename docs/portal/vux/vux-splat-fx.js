// VectorUX Sitewide GPU 2D Gaussian Splat Optical Radiance & Lens Enhancement Engine
// 100% Zero-HTML/CSS DOM, 0-Byte Z-Buffer, Deterministic Golden-Lattice Anisotropic Splats.
// Enhances every route seamlessly with volumetric light falloff, phosphor/backlight bloom,
// and interactive cursor lens dispersion — revealing calibrated 1.45-sigma ellipses under X-Ray!

import { TOPBAR_H } from './vux-ui.js';

const MAX_FX_SPLATS = 192;
const TAU = Math.PI * 2;
const GOLDEN = 2.399963229728653;

export class VuxSplatOptics {
  constructor(route) {
    this.route = route || 'home';
    this._bgBuf = new Float32Array(MAX_FX_SPLATS * 9);
    this._fgBuf = new Float32Array(MAX_FX_SPLATS * 9);
    this._bgCount = 0;
    this._fgCount = 0;
    this._smoothPx = -400;
    this._smoothPy = -400;
  }

  _pushBg(x, y, sx, sy, theta, r, g, b, a) {
    if (this._bgCount >= MAX_FX_SPLATS || a <= 0.002) return;
    const o = this._bgCount * 9;
    const d = this._bgBuf;
    d[o] = x; d[o + 1] = y;
    d[o + 2] = sx; d[o + 3] = sy; d[o + 4] = theta;
    d[o + 5] = r; d[o + 6] = g; d[o + 7] = b; d[o + 8] = a;
    this._bgCount++;
  }

  _pushFg(x, y, sx, sy, theta, r, g, b, a) {
    if (this._fgCount >= MAX_FX_SPLATS || a <= 0.002) return;
    const o = this._fgCount * 9;
    const d = this._fgBuf;
    d[o] = x; d[o + 1] = y;
    d[o + 2] = sx; d[o + 3] = sy; d[o + 4] = theta;
    d[o + 5] = r; d[o + 6] = g; d[o + 7] = b; d[o + 8] = a;
    this._fgCount++;
  }

  // Pass 1: Atmospheric volumetric backdrop caustics & route focal radiance (drawn behind page content)
  renderBackdrop(gl, timeSec, scrollY, lightMix, worldFloat = 0) {
    const W = gl.cssW;
    const H = Math.max(1, gl.cssH - TOPBAR_H);
    const isLight = lightMix > 0.5;
    this._bgCount = 0;

    // Color accents modulated smoothly between Obsidian Dark & Porcelain Light
    const cCyan    = isLight ? [0.05, 0.55, 0.85] : [0.22, 0.76, 0.98];
    const cEmerald = isLight ? [0.04, 0.62, 0.45] : [0.20, 0.84, 0.60];
    const cAmber   = isLight ? [0.88, 0.52, 0.06] : [0.96, 0.62, 0.06];
    const cRose    = isLight ? [0.86, 0.18, 0.34] : [0.96, 0.32, 0.44];
    const cIndigo  = isLight ? [0.28, 0.42, 0.78] : [0.16, 0.34, 0.68];

    const alphaScale = isLight ? 0.48 : 0.85;

    // 1. Deterministic peripheral optical margin caustics (smooth unclipped anisotropic Gaussian lobes)
    const marginCount = (this.route === 'api') ? 24 : 36;
    for (let i = 0; i < marginCount; i++) {
      const f = (i + 0.5) / marginCount;
      const side = (i & 1) === 0 ? 0 : 1;
      const ang = i * GOLDEN + timeSec * (0.045 + (i % 5) * 0.008);
      const driftX = Math.sin(ang * 0.7 + i) * 18;
      const driftY = Math.cos(ang * 0.5 + i * 1.3) * 14;

      let px;
      if (this.route === 'home') {
        const rad = Math.sqrt(f) * Math.min(W, H) * 0.52;
        px = W * 0.64 + Math.cos(i * GOLDEN + timeSec * 0.03) * rad * 1.15;
      } else {
        const edgeBand = Math.max(70, W * 0.14);
        px = side === 0
          ? ((i * 37) % edgeBand) + driftX
          : W - ((i * 41) % edgeBand) + driftX;
      }
      const py = ((f * H * 1.12 - (scrollY * 0.14) % H) + H * 2) % H + driftY;
      const sx = 38 + (i % 5) * 14;
      const sy = 16 + (i % 4) * 7;
      const theta = (i * 0.41 + timeSec * 0.05) % Math.PI;
      const pick = i % 3;
      const col = pick === 0 ? cCyan : (pick === 1 ? cEmerald : cIndigo);
      const baseA = (this.route === 'api' ? 0.028 : 0.048) * alphaScale * (0.72 + 0.28 * Math.sin(timeSec * 0.6 + i));
      this._pushBg(px, py, sx, sy, theta, col[0], col[1], col[2], baseA);
    }

    // 2. Route-tailored volumetric optical studio key-lights
    if (this.route === 'home') {
      // Scope World 01's TorusKnot corona + amber voxel underglow strictly to World 01 so Worlds 02-06 stay razor-clean!
      const w1Vis = Math.max(0, 1.0 - worldFloat * 1.35);
      if (w1Vis > 0.01) {
        const kx = W * 0.70, ky = H * 0.44;
        for (let k = 0; k < 20; k++) {
          const a = k * GOLDEN + timeSec * 0.14;
          const r = 24 + (k / 20) * Math.min(W, H) * 0.20;
          const gx = kx + Math.cos(a) * r * 1.15;
          const gy = ky + Math.sin(a) * r * 0.76;
          const isWarm = k % 5 === 0;
          const col = isWarm ? cAmber : ((k & 1) ? cEmerald : cCyan);
          this._pushBg(gx, gy, 48 + (k % 4) * 12, 22 + (k % 3) * 8, a * 0.5, col[0], col[1], col[2], (isWarm ? 0.068 : 0.078) * alphaScale * w1Vis);
        }
        // Subtle amber optical underglow strictly under World 01's floating voxel cluster
        for (let v = 0; v < 8; v++) {
          const va = v * (TAU / 8) + timeSec * 0.22;
          this._pushBg(
            W * 0.83 + Math.cos(va) * 30,
            H * 0.54 + Math.sin(va) * 24,
            38, 18, va,
            cAmber[0], cAmber[1], cAmber[2], 0.078 * alphaScale * w1Vis,
          );
        }
      } else {
        // Subtle, clean cyan-indigo architectural rim-glow aligned behind Worlds 02..06 right stage
        const kx = W * 0.73, ky = H * 0.28;
        for (let k = 0; k < 12; k++) {
          const a = k * GOLDEN + timeSec * 0.08;
          const r = 26 + (k / 12) * Math.min(W, H) * 0.16;
          const col = (k & 1) ? cCyan : cIndigo;
          this._pushBg(kx + Math.cos(a) * r * 1.1, ky + Math.sin(a) * r * 0.7, 46 + (k % 3) * 12, 20 + (k % 2) * 8, a * 0.4, col[0], col[1], col[2], 0.042 * alphaScale);
        }
      }
    } else if (this.route === 'flipper') {
      // Authentic warm ST7567 amber backlight phosphor spill radiating onto obsidian bench
      const lx = W * 0.46, ly = Math.max(120, 320 - scrollY * 0.6);
      for (let k = 0; k < 22; k++) {
        const a = k * GOLDEN + timeSec * 0.12;
        const rx = 60 + (k / 22) * 240;
        const ry = 32 + (k / 22) * 115;
        this._pushBg(
          lx + Math.cos(a) * rx,
          ly + Math.sin(a) * ry,
          72 + (k % 4) * 20,
          26 + (k % 3) * 12,
          a * 0.35,
          1.0, 0.55, 0.02, 0.095 * alphaScale,
        );
      }
    } else if (this.route === 'atari') {
      // Authentic 1985 SC1224 CRT crimson + cyan phosphor optical halo behind MC68000 monitor
      const cx = W * 0.44, cy = Math.max(140, 340 - scrollY * 0.6);
      for (let k = 0; k < 24; k++) {
        const a = k * GOLDEN + timeSec * 0.10;
        const rx = 55 + (k / 24) * 260;
        const ry = 40 + (k / 24) * 145;
        const col = (k % 3 === 0) ? cRose : (k % 3 === 1 ? cCyan : cAmber);
        this._pushBg(
          cx + Math.cos(a) * rx,
          cy + Math.sin(a) * ry,
          68 + (k % 4) * 18,
          28 + (k % 3) * 10,
          a * 0.4,
          col[0], col[1], col[2], 0.088 * alphaScale,
        );
      }
    } else if (this.route === 'course') {
      // Course v3 Borderless Swiss Monograph emerald/cyan optical studio radiance
      for (let k = 0; k < 24; k++) {
        const f = k / 24;
        const a = k * GOLDEN + timeSec * 0.08;
        const px = W * (0.22 + f * 0.72) + Math.sin(a) * 28;
        const py = 58 + (k % 6) * 118 + Math.cos(a) * 18;
        const col = (k % 3 === 0) ? cEmerald : ((k % 3 === 1) ? cCyan : cAmber);
        this._pushBg(px, py, 74 + (k % 4) * 22, 22 + (k % 3) * 9, (k * 0.52) % Math.PI, col[0], col[1], col[2], 0.062 * alphaScale);
      }
    } else {
      // Guide, Whitepaper, Architecture, Reference, Examples, API: balanced directional studio key-lights
      for (let k = 0; k < 18; k++) {
        const f = k / 18;
        const a = k * GOLDEN + timeSec * 0.07;
        const px = W * (0.15 + f * 0.70) + Math.sin(a) * 24;
        const py = 64 + (k % 5) * 140 + Math.cos(a) * 20;
        const col = (k % 3 === 0) ? cCyan : ((k % 3 === 1) ? cEmerald : cAmber);
        const a0 = (this.route === 'api' ? 0.026 : 0.058) * alphaScale;
        this._pushBg(px, py, 78 + (k % 4) * 20, 24 + (k % 3) * 10, (k * 0.37) % Math.PI, col[0], col[1], col[2], a0);
      }
    }

    if (this._bgCount > 0) {
      gl.drawCustomSplats2D(this._bgBuf, this._bgCount, 0, TOPBAR_H, W, H, W, H, 0.0);
    }
  }

  // Pass 2: Subtle foreground optical speculars, headline gradient bloom & cursor optical lens
  // Drawn over page surfaces (below persistent topbar chrome) so every route reveals vivid
  // 1.45-sigma Gaussian Splat covariance ellipsoids across the canvas under X-Ray Toggle + Slider!
  renderForeground(gl, timeSec, scrollY, lightMix, pointerX, pointerY, worldFloat = 0) {
    const W = gl.cssW;
    const H = Math.max(1, gl.cssH - TOPBAR_H);
    const isLight = lightMix > 0.5;
    this._fgCount = 0;

    const cCyan    = isLight ? [0.04, 0.56, 0.86] : [0.24, 0.78, 0.99];
    const cEmerald = isLight ? [0.03, 0.64, 0.46] : [0.22, 0.86, 0.62];
    const cAmber   = isLight ? [0.88, 0.50, 0.05] : [0.98, 0.64, 0.08];
    const cRose    = isLight ? [0.88, 0.16, 0.32] : [0.98, 0.38, 0.48];
    const aScale = isLight ? 0.42 : 1.0;

    // 1. Scroll-coupled tri-tone optical bloom gently kissing the Hero H1 / masthead focal zone (omitted on full-canvas Archify diagrams!)
    const heroY = (this.route === 'course' ? 92 : 118) - scrollY;
    if (heroY > -140 && heroY < H + 80 && this.route !== 'splats' && this.route !== 'lumina' && this.route !== 'diagram') {
      const heroX = this.route === 'home' ? Math.min(340, W * 0.28) : (this.route === 'course' ? W * 0.44 : W * 0.52);
      const heroSpan = Math.min(540, W * 0.42);
      const count = 14;
      for (let i = 0; i < count; i++) {
        const t = i / (count - 1);
        const bx = heroX - heroSpan * 0.45 + t * heroSpan;
        const by = heroY + Math.sin(t * Math.PI * 2 + timeSec * 0.5) * 16;
        const col = t < 0.45 ? cCyan : (t < 0.78 ? cEmerald : cAmber);
        const a = (this.route === 'api' ? 0.025 : 0.058) * aScale * (0.7 + 0.3 * Math.sin(t * Math.PI));
        this._pushFg(bx, by, 38 + (i % 3) * 14, 13 + (i % 2) * 5, (t - 0.5) * 0.35, col[0], col[1], col[2], a);
      }
    }

    // 2. Route-specific optical focal micro-clusters (glowing accents, bezel highlights, Tufte rail optics)
    if (this.route === 'course') {
      // Soft emerald + cyan optical shimmer hugging the Tufte margin callout vertical bars
      for (let i = 0; i < 12; i++) {
        const f = i / 12;
        const mx = W * 0.66 + Math.sin(i * 1.7 + timeSec * 0.4) * 26;
        const my = ((180 + f * (H - 180) - scrollY * 0.35) % H + H) % H;
        const col = (i & 1) ? cCyan : cEmerald;
        this._pushFg(mx, my, 32 + (i % 3) * 12, 11 + (i % 2) * 4, (i * 0.6) % Math.PI, col[0], col[1], col[2], 0.052 * aScale);
      }
    } else if (this.route === 'flipper') {
      // Warm ST7567 orange glass optical spill along LCD top-left corner & bezel perimeter
      const lx = W * 0.42, ly = Math.max(60, 250 - scrollY);
      for (let i = 0; i < 12; i++) {
        const t = i / 11;
        this._pushFg(
          lx + (t - 0.5) * Math.min(480, W * 0.38),
          ly + Math.sin(t * Math.PI) * 54,
          42 + (i % 3) * 14, 14 + (i % 2) * 6, 0.22 * (i % 5),
          1.0, 0.58, 0.04, 0.072 * aScale,
        );
      }
    } else if (this.route === 'atari') {
      // Subtle crimson/cyan SC1224 CRT glass reflection speculars
      const cx = W * 0.40, cy = Math.max(70, 260 - scrollY);
      for (let i = 0; i < 12; i++) {
        const t = i / 11;
        const col = (i & 1) ? cRose : cCyan;
        this._pushFg(
          cx + (t - 0.5) * Math.min(460, W * 0.36),
          cy + Math.cos(t * Math.PI * 2 + timeSec * 0.4) * 52,
          38 + (i % 3) * 12, 14 + (i % 2) * 5, (i * 0.45) % Math.PI,
          col[0], col[1], col[2], 0.064 * aScale,
        );
      }
    } else if (this.route === 'guide' || this.route === 'whitepaper' || this.route === 'reference' || this.route === 'architecture') {
      // Subtle vertical optical dust motes gliding along the drafting axis & blockquote/figure zone
      for (let i = 0; i < 12; i++) {
        const f = (i + 0.5) / 12;
        const gx = W * (0.26 + ((i * 37) % 62) / 100);
        const gy = ((f * H - scrollY * 0.25) % H + H) % H;
        const col = i % 3 === 0 ? cCyan : (i % 3 === 1 ? cEmerald : cAmber);
        this._pushFg(gx, gy, 30 + (i % 3) * 12, 11 + (i % 2) * 4, (i * 0.5 + timeSec * 0.08) % Math.PI, col[0], col[1], col[2], 0.048 * aScale);
      }
    } else if (this.route === 'home') {
      // Crisp cyan/emerald optical bokeh flares scoped cleanly to the right-side 3D stage (dimmed on Worlds 02-06 so widgets stay sharp)
      const flareFade = worldFloat < 0.8 ? 1.0 : 0.45;
      for (let i = 0; i < 12; i++) {
        const a = i * GOLDEN + timeSec * 0.14;
        const rx = Math.min(W * 0.24, 260);
        const ry = Math.min(H * 0.20, 150);
        const gx = W * 0.72 + Math.cos(a) * rx;
        const gy = H * (worldFloat < 0.8 ? 0.44 : 0.28) + Math.sin(a) * ry;
        const col = (i % 5 === 0 && worldFloat < 0.8) ? cAmber : ((i & 1) ? cEmerald : cCyan);
        this._pushFg(gx, gy, 22 + (i % 3) * 8, 9 + (i % 2) * 4, a * 0.5, col[0], col[1], col[2], 0.055 * aScale * flareFade);
      }
    } else if (this.route === 'api') {
      // Ultra-clean faint Rustdoc optical margin ticks so X-Ray reveals crisp splats on API too
      for (let i = 0; i < 8; i++) {
        const gx = W * (0.30 + i * 0.085);
        const gy = 84 + (i % 4) * 165;
        const col = (i & 1) ? cCyan : cEmerald;
        this._pushFg(gx, gy, 28, 10, i * 0.4, col[0], col[1], col[2], 0.024 * aScale);
      }
    }

    // 3. Interactive Pointer Optical Lens Halo (6 nested anisotropic bokeh splats)
    const activePtr = pointerX >= 0 && pointerY >= TOPBAR_H && pointerX <= W && pointerY <= gl.cssH;
    const targetPx = activePtr ? pointerX : W * 0.86;
    const targetPy = activePtr ? (pointerY - TOPBAR_H) : H * 0.82;
    if (this._smoothPx < -100) {
      this._smoothPx = targetPx;
      this._smoothPy = targetPy;
    } else {
      this._smoothPx += (targetPx - this._smoothPx) * 0.16;
      this._smoothPy += (targetPy - this._smoothPy) * 0.16;
    }
    const lensAlpha = (activePtr ? 0.075 : 0.038) * aScale;
    for (let j = 0; j < 6; j++) {
      const ja = j * (TAU / 6) + timeSec * 0.45;
      const dist = 6 + j * 8;
      const col = j % 3 === 0 ? cCyan : (j % 3 === 1 ? cEmerald : cAmber);
      this._pushFg(
        this._smoothPx + Math.cos(ja) * dist,
        this._smoothPy + Math.sin(ja) * dist * 0.65,
        24 + j * 7,
        9 + j * 2.5,
        ja * 0.5,
        col[0], col[1], col[2],
        lensAlpha * (1.0 - j * 0.11),
      );
    }

    if (this._fgCount > 0) {
      gl.drawCustomSplats2D(this._fgBuf, this._fgCount, 0, TOPBAR_H, W, H, W, H, 0.0);
    }
  }
}
