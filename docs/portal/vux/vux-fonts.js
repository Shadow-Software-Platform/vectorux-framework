// VectorUX Lengyel/Slug Analytical Quadratic Bezier Font Loader & Band Texture Builder
// Zero bitmap font atlases, zero Canvas2D bitmap-glyph-blit/os-font-measure (DIR-01 / ADR-06).

const BANDS = 8;
const TEX_W = 512;

export const FONT_SANS = 0;
export const FONT_SANS_BOLD = 1;
export const FONT_SANS_ITALIC = 2;
export const FONT_MONO = 3;
export const FONT_MONO_BOLD = 4;
export const FONT_MATH = 5;
export const FONT_DISPLAY = 6;

// High-craft optical kerning pairs in em units for Inter sans & display faces
const INTER_KERN = new Map([
  ['Ve', -0.032], ['Vo', -0.035], ['Va', -0.032], ['Vu', -0.024], ['Vi', -0.012],
  ['VA', -0.045], ['AV', -0.045], ['AW', -0.035], ['WA', -0.035], ['AT', -0.042],
  ['TA', -0.042], ['To', -0.036], ['Te', -0.032], ['Ta', -0.034], ['Tr', -0.025],
  ['Ti', -0.012], ['Ty', -0.028], ['We', -0.022], ['Wo', -0.024], ['Wa', -0.024],
  ['Ya', -0.040], ['Ye', -0.036], ['Yo', -0.038], ['LT', -0.045], ['LV', -0.042],
  ['LY', -0.045], ['PA', -0.045], ['FA', -0.042], ['Fe', -0.018], ['Fo', -0.018],
  ['Ke', -0.018], ['Ko', -0.018], ['ro', -0.010], ['re', -0.008], ['ve', -0.015],
  ['vo', -0.016], ['we', -0.012], ['wo', -0.012], ['ye', -0.012], ['yo', -0.012],
  ['f)', 0.020], ['(f', 0.010], ['UX', -0.012], ['or', -0.008], ['ct', -0.006],
]);

async function inflateGzip(buf) {
  const ds = new DecompressionStream('gzip');
  const stream = new Blob([buf]).stream().pipeThrough(ds);
  const ab = await new Response(stream).arrayBuffer();
  return new Uint8Array(ab);
}

export class VuxFontBank {
  constructor() {
    this.fonts = []; // [{ id, asc, desc, lineGap, glyphs: Map<cp, glyph> }]
    this.curveTexData = null;
    this.curveTexH = 1;
    this.bandTexData = null;
    this.bandTexH = 1;
    this.bandHeaderCount = 0;
    this.totalCurves = 0;
    this.totalGlyphs = 0;
    this.ready = false;
  }

  async load(url) {
    const resp = await fetch(url);
    if (!resp.ok) throw new Error(`Failed to fetch VUXF font bank: ${url} (${resp.status})`);
    const gz = new Uint8Array(await resp.arrayBuffer());
    const raw = await inflateGzip(gz);
    this._parseAndPack(raw);
    this.ready = true;
    return this;
  }

  _parseAndPack(raw) {
    const dv = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
    const magic = String.fromCharCode(raw[0], raw[1], raw[2], raw[3]);
    if (magic !== 'VUXF') throw new Error(`Invalid VUXF magic: ${magic}`);
    const version = dv.getUint16(4, true);
    if (version !== 1) throw new Error(`Unsupported VUXF version: ${version}`);
    const fontCount = dv.getUint16(6, true);
    const totalGlyphs = dv.getUint32(8, true);
    const totalCurves = dv.getUint32(12, true);
    this.totalGlyphs = totalGlyphs;
    this.totalCurves = totalCurves;

    let off = 16;
    const fontMeta = [];
    for (let i = 0; i < fontCount; i++) {
      const id = dv.getUint16(off, true);
      const asc = dv.getFloat32(off + 4, true);
      const desc = dv.getFloat32(off + 8, true);
      const lineGap = dv.getFloat32(off + 12, true);
      const glyphStart = dv.getUint32(off + 16, true);
      const glyphCount = dv.getUint32(off + 20, true);
      fontMeta.push({ id, asc, desc, lineGap, glyphStart, glyphCount });
      off += 24;
    }

    const glyphTableOff = off;
    const curveTableOff = glyphTableOff + totalGlyphs * 20;

    // 1. Pack all quadratic Bezier curves into RGBA32F curve texture (2 texels/curve)
    const curveTexels = Math.max(1, totalCurves * 2);
    const curveTexH = Math.max(1, Math.ceil(curveTexels / TEX_W));
    const curveData = new Float32Array(TEX_W * curveTexH * 4);
    const invQ12 = 1.0 / 4096.0;

    // Also keep local Float32 copy for fast 8x8 band construction
    const cP0x = new Float32Array(totalCurves);
    const cP0y = new Float32Array(totalCurves);
    const cP1x = new Float32Array(totalCurves);
    const cP1y = new Float32Array(totalCurves);
    const cP2x = new Float32Array(totalCurves);
    const cP2y = new Float32Array(totalCurves);

    for (let i = 0; i < totalCurves; i++) {
      const co = curveTableOff + i * 12;
      const x0 = dv.getInt16(co, true) * invQ12;
      const y0 = dv.getInt16(co + 2, true) * invQ12;
      const x1 = dv.getInt16(co + 4, true) * invQ12;
      const y1 = dv.getInt16(co + 6, true) * invQ12;
      const x2 = dv.getInt16(co + 8, true) * invQ12;
      const y2 = dv.getInt16(co + 10, true) * invQ12;
      cP0x[i] = x0; cP0y[i] = y0;
      cP1x[i] = x1; cP1y[i] = y1;
      cP2x[i] = x2; cP2y[i] = y2;

      const t0 = (i * 2) * 4;
      curveData[t0] = x0;
      curveData[t0 + 1] = y0;
      curveData[t0 + 2] = x1;
      curveData[t0 + 3] = y1;
      curveData[t0 + 4] = x2;
      curveData[t0 + 5] = y2;
      curveData[t0 + 6] = 0.0;
      curveData[t0 + 7] = 0.0;
    }

    // 2. Build 8x8 horizontal/vertical sorted bands per unique (curveStart, curveCount)
    const bandHeaders = []; // 4 floats per band header (offset, count, 0, 0)
    const bandIndices = []; // flat curve indices (relative to glyph curveStart)
    const geomBandCache = new Map(); // "start:count" -> { bandBase, indexBase }

    this.fonts = [];
    for (let fi = 0; fi < fontCount; fi++) {
      const fm = fontMeta[fi];
      const gmap = new Map();
      for (let gi = 0; gi < fm.glyphCount; gi++) {
        const go = glyphTableOff + (fm.glyphStart + gi) * 20;
        const cp = dv.getUint32(go, true);
        const adv = dv.getInt16(go + 4, true) * invQ12;
        const minx = dv.getInt16(go + 6, true) * invQ12;
        const miny = dv.getInt16(go + 8, true) * invQ12;
        const maxx = dv.getInt16(go + 10, true) * invQ12;
        const maxy = dv.getInt16(go + 12, true) * invQ12;
        const curveStart = dv.getUint32(go + 14, true);
        const curveCount = dv.getUint16(go + 18, true);

        let bandBase = 0;
        let indexBase = 0;

        if (curveCount > 0) {
          const cacheKey = `${curveStart}:${curveCount}`;
          const cached = geomBandCache.get(cacheKey);
          if (cached) {
            bandBase = cached.bandBase;
            indexBase = cached.indexBase;
          } else {
            bandBase = bandHeaders.length >> 2;
            indexBase = bandIndices.length;

            const spanX = Math.max(maxx - minx, 1e-4);
            const spanY = Math.max(maxy - miny, 1e-4);
            const hBuckets = Array.from({ length: BANDS }, () => []);
            const vBuckets = Array.from({ length: BANDS }, () => []);

            for (let ci = 0; ci < curveCount; ci++) {
              const gci = curveStart + ci;
              const x0 = cP0x[gci], y0 = cP0y[gci];
              const x1 = cP1x[gci], y1 = cP1y[gci];
              const x2 = cP2x[gci], y2 = cP2y[gci];

              const cMinX = Math.min(x0, x1, x2);
              const cMaxX = Math.max(x0, x1, x2);
              const cMinY = Math.min(y0, y1, y2);
              const cMaxY = Math.max(y0, y1, y2);

              // Skip strictly horizontal curves from horizontal ray bands
              if (Math.abs(y0 - y1) > 1e-6 || Math.abs(y1 - y2) > 1e-6) {
                const hb0 = Math.max(0, Math.min(BANDS - 1, Math.floor(((cMinY - miny) / spanY) * BANDS)));
                const hb1 = Math.max(0, Math.min(BANDS - 1, Math.floor(((cMaxY - miny) / spanY) * BANDS)));
                for (let b = hb0; b <= hb1; b++) hBuckets[b].push([ci, cMaxX]);
              }
              // Skip strictly vertical curves from vertical ray bands
              if (Math.abs(x0 - x1) > 1e-6 || Math.abs(x1 - x2) > 1e-6) {
                const vb0 = Math.max(0, Math.min(BANDS - 1, Math.floor(((cMinX - minx) / spanX) * BANDS)));
                const vb1 = Math.max(0, Math.min(BANDS - 1, Math.floor(((cMaxX - minx) / spanX) * BANDS)));
                for (let b = vb0; b <= vb1; b++) vBuckets[b].push([ci, cMaxY]);
              }
            }

            // Emit 8 horizontal bands then 8 vertical bands sorted descending by max_x / max_y
            for (let b = 0; b < BANDS; b++) {
              const arr = hBuckets[b];
              arr.sort((a, c) => c[1] - a[1]);
              const relOff = bandIndices.length - indexBase;
              for (let k = 0; k < arr.length; k++) bandIndices.push(arr[k][0]);
              bandHeaders.push(relOff, arr.length, 0, 0);
            }
            for (let b = 0; b < BANDS; b++) {
              const arr = vBuckets[b];
              arr.sort((a, c) => c[1] - a[1]);
              const relOff = bandIndices.length - indexBase;
              for (let k = 0; k < arr.length; k++) bandIndices.push(arr[k][0]);
              bandHeaders.push(relOff, arr.length, 0, 0);
            }

            geomBandCache.set(cacheKey, { bandBase, indexBase });
          }
        }

        gmap.set(cp, {
          cp,
          adv,
          minx,
          miny,
          maxx,
          maxy,
          curveStart,
          curveCount,
          bandBase,
          indexBase,
        });
      }
      this.fonts.push({
        id: fm.id,
        asc: fm.asc,
        desc: fm.desc,
        lineGap: fm.lineGap,
        glyphs: gmap,
      });
    }

    const headerTexels = bandHeaders.length >> 2;
    const idxTexels = Math.ceil(bandIndices.length / 4);
    const totalBandTexels = Math.max(1, headerTexels + idxTexels);
    const bandTexH = Math.max(1, Math.ceil(totalBandTexels / TEX_W));
    const bandData = new Float32Array(TEX_W * bandTexH * 4);
    bandData.set(bandHeaders, 0);
    const idxFloatStart = headerTexels * 4;
    for (let i = 0; i < bandIndices.length; i++) {
      bandData[idxFloatStart + i] = bandIndices[i];
    }

    this.curveTexData = curveData;
    this.curveTexH = curveTexH;
    this.bandTexData = bandData;
    this.bandTexH = bandTexH;
    this.bandHeaderCount = headerTexels;
  }

  getGlyph(fontId, cp) {
    const f = this.fonts[fontId] || this.fonts[0];
    if (!f) return null;
    let g = f.glyphs.get(cp);
    if (g) return g;
    // Fallback to sans -> math -> '?'
    g = this.fonts[0]?.glyphs.get(cp) || this.fonts[FONT_MATH]?.glyphs.get(cp);
    if (g) return g;
    if (cp === 0x00A0 || cp === 0x2009 || cp === 0x202F) return f.glyphs.get(0x20);
    if (cp === 0xFF08) return f.glyphs.get(0x28) || null;
    if (cp === 0xFF09) return f.glyphs.get(0x29) || null;
    return f.glyphs.get(0x3F) || null;
  }

  kernEm(fontId, prevCh, ch) {
    if (fontId === FONT_MONO || fontId === FONT_MONO_BOLD) return 0;
    return INTER_KERN.get(prevCh + ch) || 0;
  }

  measureWidth(text, fontId, sizePx, letterSpacingPx = 0) {
    if (!text) return 0;
    let w = 0;
    let prev = '';
    for (let i = 0; i < text.length; i++) {
      const cp = text.codePointAt(i);
      if (cp > 0xFFFF) i++;
      if (cp === 10 || cp === 13) continue;
      const ch = String.fromCodePoint(cp);
      const g = this.getGlyph(fontId, cp);
      if (prev) w += this.kernEm(fontId, prev, ch) * sizePx;
      w += (g ? g.adv : 0.55) * sizePx + letterSpacingPx;
      prev = ch;
    }
    return Math.max(0, w - (text.length > 0 ? letterSpacingPx : 0));
  }
}
