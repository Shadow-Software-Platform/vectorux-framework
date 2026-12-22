// VectorUX Analytical LaTeX Math Typesetter, SVG Vector Renderer & Interactive Archify Blueprint Engine
// Zero KaTeX HTML/CSS DOM, zero <svg> DOM, zero Canvas2D bitmap-glyph-blit (DIR-01 / DIR-05).

import { FONT_SANS, FONT_SANS_BOLD, FONT_MONO, FONT_MONO_BOLD, FONT_MATH } from './vux-fonts.js';

// =========================================================================
// 1. Analytical LaTeX-to-VectorUX Math Typesetter (renders via Slug glyphs + vector bars)
// =========================================================================
const LATEX_SYMBOLS = {
  alpha: 'α', beta: 'β', gamma: 'γ', delta: 'δ', epsilon: 'ϵ', varepsilon: 'ϵ',
  zeta: 'ζ', eta: 'η', theta: 'θ', vartheta: 'θ', iota: 'ι', kappa: 'κ',
  lambda: 'λ', mu: 'μ', nu: 'ν', xi: 'ξ', pi: 'π', rho: 'ρ', sigma: 'σ',
  tau: 'τ', upsilon: 'υ', phi: 'φ', varphi: 'φ', chi: 'χ', psi: 'ψ', omega: 'ω',
  Gamma: 'Γ', Delta: 'Δ', Theta: 'Θ', Lambda: 'Λ', Xi: 'Ξ', Pi: 'Π',
  Sigma: 'Σ', Upsilon: 'Υ', Phi: 'Φ', Psi: 'Ψ', Omega: 'Ω',
  infty: '∞', partial: '∂', nabla: '∇', forall: '∀', exists: '∃',
  in: '∈', notin: '∉', ni: '∋', subset: '⊂', subseteq: '⊆', supset: '⊃', supseteq: '⊇',
  cup: '∪', cap: '∩', land: '∧', lor: '∨', wedge: '∧', vee: '∨',
  sum: '∑', prod: '∏', int: '∫', iint: '∬', oint: '∮',
  le: '≤', leq: '≤', ge: '≥', geq: '≥', ne: '≠', neq: '≠',
  approx: '≈', equiv: '≡', sim: '∼', simeq: '≃', cong: '≅', propto: '∝',
  ll: '≪', gg: '≫', pm: '±', mp: '∓', times: '×', cdot: '⋅', ast: '∗', circ: '∘',
  div: '÷', oplus: '⊕', otimes: '⊗', perp: '⊥', top: '⊤', bot: '⊥',
  to: '→', rightarrow: '→', leftarrow: '←', leftrightarrow: '↔',
  Rightarrow: '⇒', Leftarrow: '⇐', Leftrightarrow: '⇔', mapsto: '→',
  langle: '⟨', rangle: '⟩', lceil: '⌈', rceil: '⌉', lfloor: '⌊', rfloor: '⌋',
  Vert: '‖', '|': '‖', mid: '|', ell: 'ℓ', dots: '…', ldots: '…', cdots: '…',
  quad: '  ', qquad: '    ', ',': ' ', ';': ' ', ':': ' ', '!': '',
  emptyset: '∅', varnothing: '∅', degree: '°', prime: '′',
};

const BLACKBOARD = { R: 'ℝ', N: 'ℕ', Z: 'ℤ', Q: 'ℚ', C: 'ℂ' };

function readGroup(s, idx) {
  while (idx < s.length && s[idx] === ' ') idx++;
  if (idx >= s.length) return ['', idx];
  if (s[idx] === '{') {
    let depth = 1;
    let j = idx + 1;
    while (j < s.length && depth > 0) {
      if (s[j] === '\\') { j += 2; continue; }
      if (s[j] === '{') depth++;
      else if (s[j] === '}') depth--;
      j++;
    }
    return [s.slice(idx + 1, Math.max(idx + 1, j - 1)), j];
  }
  if (s[idx] === '\\') {
    let j = idx + 1;
    if (j < s.length && /[a-zA-Z]/.test(s[j])) {
      while (j < s.length && /[a-zA-Z]/.test(s[j])) j++;
    } else if (j < s.length) {
      j++;
    }
    return [s.slice(idx, j), j];
  }
  return [s[idx], idx + 1];
}

export function parseLatex(src) {
  const s = String(src || '').trim();
  const nodes = [];
  let i = 0;

  while (i < s.length) {
    const ch = s[i];
    if (ch === ' ' || ch === '\t' || ch === '\n') {
      i++;
      continue;
    }
    if (ch === '{') {
      const [inner, ni] = readGroup(s, i);
      nodes.push({ kind: 'seq', items: parseLatex(inner) });
      i = ni;
      continue;
    }
    if (ch === '^' || ch === '_') {
      const isSup = ch === '^';
      const [arg, ni] = readGroup(s, i + 1);
      const prev = nodes.length > 0 ? nodes[nodes.length - 1] : { kind: 'sym', text: '', italic: false };
      if (prev.kind === 'script') {
        if (isSup) prev.sup = parseLatex(arg);
        else prev.sub = parseLatex(arg);
      } else {
        const base = nodes.length > 0 ? nodes.pop() : prev;
        nodes.push({
          kind: 'script',
          base,
          sup: isSup ? parseLatex(arg) : null,
          sub: isSup ? null : parseLatex(arg),
        });
      }
      i = ni;
      continue;
    }
    if (ch === '\\') {
      let j = i + 1;
      if (j < s.length && /[a-zA-Z]/.test(s[j])) {
        while (j < s.length && /[a-zA-Z]/.test(s[j])) j++;
      } else if (j < s.length) {
        j++;
      }
      const cmd = s.slice(i + 1, j);
      i = j;

      if (cmd === 'frac' || cmd === 'dfrac' || cmd === 'tfrac') {
        const [num, i1] = readGroup(s, i);
        const [den, i2] = readGroup(s, i1);
        nodes.push({ kind: 'frac', num: parseLatex(num), den: parseLatex(den) });
        i = i2;
      } else if (cmd === 'sqrt') {
        if (s[i] === '[') {
          const endB = s.indexOf(']', i);
          if (endB > i) i = endB + 1;
        }
        const [rad, i1] = readGroup(s, i);
        nodes.push({ kind: 'sqrt', body: parseLatex(rad) });
        i = i1;
      } else if (cmd === 'mathbb') {
        const [arg, i1] = readGroup(s, i);
        const mapped = arg.split('').map((c) => BLACKBOARD[c] || c).join('');
        nodes.push({ kind: 'sym', text: mapped, italic: false, bold: true });
        i = i1;
      } else if (cmd === 'text' || cmd === 'mathrm' || cmd === 'operatorname' || cmd === 'mathsf') {
        const [arg, i1] = readGroup(s, i);
        nodes.push({ kind: 'sym', text: arg, italic: false, bold: false });
        i = i1;
      } else if (cmd === 'mathbf' || cmd === 'boldsymbol' || cmd === 'bm') {
        const [arg, i1] = readGroup(s, i);
        nodes.push({ kind: 'sym', text: arg.replace(/\\/g, ''), italic: false, bold: true });
        i = i1;
      } else if (cmd === 'mathcal' || cmd === 'mathscr') {
        const [arg, i1] = readGroup(s, i);
        nodes.push({ kind: 'sym', text: arg, italic: true, bold: false });
        i = i1;
      } else if (cmd === 'hat' || cmd === 'tilde' || cmd === 'bar' || cmd === 'overline' || cmd === 'vec') {
        const [arg, i1] = readGroup(s, i);
        nodes.push({ kind: 'accent', accent: cmd, body: parseLatex(arg) });
        i = i1;
      } else if (cmd === 'left' || cmd === 'right' || cmd === 'big' || cmd === 'Big' || cmd === 'bigl' || cmd === 'bigr') {
        const [delim, i1] = readGroup(s, i);
        const clean = delim === '.' ? '' : (delim.startsWith('\\') ? (LATEX_SYMBOLS[delim.slice(1)] || delim.slice(1)) : delim);
        if (clean) nodes.push({ kind: 'sym', text: clean, italic: false, op: false });
        i = i1;
      } else if (cmd === 'begin') {
        const [env, i1] = readGroup(s, i);
        const endTok = `\\end{${env}}`;
        const endIdx = s.indexOf(endTok, i1);
        const body = endIdx >= 0 ? s.slice(i1, endIdx) : s.slice(i1);
        i = endIdx >= 0 ? endIdx + endTok.length : s.length;
        const rows = body.split('\\\\').map((r) => r.trim()).filter(Boolean).map((r) =>
          r.split('&').map((cell) => parseLatex(cell.trim()))
        );
        nodes.push({ kind: 'matrix', env, rows });
      } else if (cmd === 'sum' || cmd === 'prod' || cmd === 'int') {
        nodes.push({ kind: 'bigop', text: LATEX_SYMBOLS[cmd] || cmd });
      } else if (cmd in LATEX_SYMBOLS) {
        const sym = LATEX_SYMBOLS[cmd];
        const isOp = '≤≥≠≈≡∼≃≅∝≪≫±∓×⋅÷⊕⊗⊥→←↔⇒⇐⇔∈∉⊂⊆⊃⊇∪∩∧∨'.includes(sym);
        nodes.push({ kind: 'sym', text: sym, italic: false, op: isOp });
      } else if (cmd === '{' || cmd === '}' || cmd === '_' || cmd === '%' || cmd === '&' || cmd === '#') {
        nodes.push({ kind: 'sym', text: cmd, italic: false });
      } else if (cmd === '\\') {
        nodes.push({ kind: 'sym', text: '  ', italic: false });
      } else {
        nodes.push({ kind: 'sym', text: cmd, italic: false });
      }
      continue;
    }
    if (ch === '&') {
      i++;
      continue;
    }
    const isOp = '=+-<>'.includes(ch);
    const isAlpha = /[a-zA-Z]/.test(ch);
    nodes.push({ kind: 'sym', text: ch === '-' ? '−' : ch, italic: isAlpha, op: isOp });
    i++;
  }
  return nodes;
}

export function layoutMathNodes(nodes, fontBank, sizePx, displayMode = false) {
  const glyphs = []; // { text, x, y, size, fontId }
  const lines = [];  // { x0, y0, x1, y1, w }

  function measureAndEmit(list, sz, disp) {
    let cx = 0;
    let ascent = sz * 0.78;
    let descent = sz * 0.24;
    const localG = [];
    const localL = [];

    for (const n of list) {
      if (n.kind === 'seq') {
        const sub = measureAndEmit(n.items, sz, disp);
        for (const g of sub.g) localG.push({ ...g, x: g.x + cx });
        for (const l of sub.l) localL.push({ ...l, x0: l.x0 + cx, x1: l.x1 + cx });
        cx += sub.w;
        ascent = Math.max(ascent, sub.ascent);
        descent = Math.max(descent, sub.descent);
      } else if (n.kind === 'sym') {
        const pad = n.op ? sz * 0.22 : 0;
        const fid = n.bold ? FONT_SANS_BOLD : (n.italic ? FONT_MATH : FONT_SANS);
        const w = fontBank.measureWidth(n.text, fid, sz);
        localG.push({ text: n.text, x: cx + pad, y: 0, size: sz, fontId: fid });
        cx += w + pad * 2;
      } else if (n.kind === 'bigop') {
        const bsz = disp ? sz * 1.48 : sz * 1.18;
        const w = fontBank.measureWidth(n.text, FONT_MATH, bsz);
        localG.push({ text: n.text, x: cx + sz * 0.08, y: bsz * 0.08, size: bsz, fontId: FONT_MATH });
        cx += w + sz * 0.22;
        ascent = Math.max(ascent, bsz * 0.78);
        descent = Math.max(descent, bsz * 0.34);
      } else if (n.kind === 'script') {
        const base = measureAndEmit([n.base], sz, disp);
        const ssz = Math.max(8.5, sz * 0.68);
        const supBox = n.sup ? measureAndEmit(n.sup, ssz, false) : null;
        const subBox = n.sub ? measureAndEmit(n.sub, ssz, false) : null;

        if (n.base.kind === 'bigop' && disp) {
          // Stacked limits above/below ∑, ∏, ∫ in display mode
          const maxW = Math.max(base.w, supBox ? supBox.w : 0, subBox ? subBox.w : 0);
          const bx = cx + (maxW - base.w) * 0.5;
          for (const g of base.g) localG.push({ ...g, x: g.x + bx });
          for (const l of base.l) localL.push({ ...l, x0: l.x0 + bx, x1: l.x1 + bx });
          if (supBox) {
            const sx = cx + (maxW - supBox.w) * 0.5;
            const sy = -(base.ascent + supBox.descent + 2);
            for (const g of supBox.g) localG.push({ ...g, x: g.x + sx, y: g.y + sy });
            for (const l of supBox.l) localL.push({ ...l, x0: l.x0 + sx, y0: l.y0 + sy, x1: l.x1 + sx, y1: l.y1 + sy });
            ascent = Math.max(ascent, base.ascent + supBox.ascent + supBox.descent + 3);
          }
          if (subBox) {
            const sx = cx + (maxW - subBox.w) * 0.5;
            const sy = base.descent + subBox.ascent + 2;
            for (const g of subBox.g) localG.push({ ...g, x: g.x + sx, y: g.y + sy });
            for (const l of subBox.l) localL.push({ ...l, x0: l.x0 + sx, y0: l.y0 + sy, x1: l.x1 + sx, y1: l.y1 + sy });
            descent = Math.max(descent, base.descent + subBox.ascent + subBox.descent + 3);
          }
          cx += maxW + sz * 0.14;
        } else {
          for (const g of base.g) localG.push({ ...g, x: g.x + cx });
          for (const l of base.l) localL.push({ ...l, x0: l.x0 + cx, x1: l.x1 + cx });
          const scX = cx + base.w + 1;
          let extraW = 0;
          if (supBox) {
            const sy = -sz * 0.42;
            for (const g of supBox.g) localG.push({ ...g, x: g.x + scX, y: g.y + sy });
            for (const l of supBox.l) localL.push({ ...l, x0: l.x0 + scX, y0: l.y0 + sy, x1: l.x1 + scX, y1: l.y1 + sy });
            extraW = Math.max(extraW, supBox.w);
            ascent = Math.max(ascent, -sy + supBox.ascent);
          }
          if (subBox) {
            const sy = sz * 0.24;
            for (const g of subBox.g) localG.push({ ...g, x: g.x + scX, y: g.y + sy });
            for (const l of subBox.l) localL.push({ ...l, x0: l.x0 + scX, y0: l.y0 + sy, x1: l.x1 + scX, y1: l.y1 + sy });
            extraW = Math.max(extraW, subBox.w);
            descent = Math.max(descent, sy + subBox.descent);
          }
          cx += base.w + extraW + 2;
          ascent = Math.max(ascent, base.ascent);
          descent = Math.max(descent, base.descent);
        }
      } else if (n.kind === 'frac') {
        const fsz = Math.max(9.5, sz * (disp ? 0.86 : 0.74));
        const num = measureAndEmit(n.num, fsz, false);
        const den = measureAndEmit(n.den, fsz, false);
        const fw = Math.max(num.w, den.w) + sz * 0.36;
        const barY = -sz * 0.28;
        const numY = barY - num.descent - 3.5;
        const denY = barY + den.ascent + 3.5;
        const nx = cx + (fw - num.w) * 0.5;
        const dx = cx + (fw - den.w) * 0.5;
        for (const g of num.g) localG.push({ ...g, x: g.x + nx, y: g.y + numY });
        for (const l of num.l) localL.push({ ...l, x0: l.x0 + nx, y0: l.y0 + numY, x1: l.x1 + nx, y1: l.y1 + numY });
        for (const g of den.g) localG.push({ ...g, x: g.x + dx, y: g.y + denY });
        for (const l of den.l) localL.push({ ...l, x0: l.x0 + dx, y0: l.y0 + denY, x1: l.x1 + dx, y1: l.y1 + denY });
        localL.push({ x0: cx + 2, y0: barY, x1: cx + fw - 2, y1: barY, w: Math.max(1.1, sz * 0.065) });
        cx += fw + sz * 0.14;
        ascent = Math.max(ascent, -numY + num.ascent + 1);
        descent = Math.max(descent, denY + den.descent + 1);
      } else if (n.kind === 'sqrt') {
        const body = measureAndEmit(n.body, sz * 0.94, false);
        const hookW = sz * 0.55;
        const topY = -(body.ascent + 2.5);
        const botY = body.descent * 0.6;
        const lw = Math.max(1.1, sz * 0.065);
        // Analytical radical path: tick -> trough -> peak -> overbar
        localL.push({ x0: cx + 1, y0: -sz * 0.25, x1: cx + hookW * 0.35, y1: botY, w: lw });
        localL.push({ x0: cx + hookW * 0.35, y0: botY, x1: cx + hookW * 0.85, y1: topY, w: lw });
        localL.push({ x0: cx + hookW * 0.85, y0: topY, x1: cx + hookW + body.w + 3, y1: topY, w: lw });
        for (const g of body.g) localG.push({ ...g, x: g.x + cx + hookW });
        for (const l of body.l) localL.push({ ...l, x0: l.x0 + cx + hookW, x1: l.x1 + cx + hookW });
        cx += hookW + body.w + 5;
        ascent = Math.max(ascent, -topY + 2);
        descent = Math.max(descent, body.descent);
      } else if (n.kind === 'accent') {
        const body = measureAndEmit(n.body, sz, false);
        for (const g of body.g) localG.push({ ...g, x: g.x + cx });
        for (const l of body.l) localL.push({ ...l, x0: l.x0 + cx, x1: l.x1 + cx });
        const topY = -(body.ascent + 2);
        if (n.accent === 'bar' || n.accent === 'overline') {
          localL.push({ x0: cx, y0: topY, x1: cx + body.w, y1: topY, w: Math.max(1.0, sz * 0.06) });
        } else {
          const sym = n.accent === 'hat' ? '^' : (n.accent === 'tilde' ? '~' : '→');
          const aw = fontBank.measureWidth(sym, FONT_SANS, sz * 0.72);
          localG.push({ text: sym, x: cx + (body.w - aw) * 0.5, y: topY + sz * 0.22, size: sz * 0.72, fontId: FONT_SANS });
        }
        cx += body.w + 1;
        ascent = Math.max(ascent, body.ascent + sz * 0.28);
        descent = Math.max(descent, body.descent);
      } else if (n.kind === 'matrix') {
        const msz = sz * 0.88;
        const measured = n.rows.map((r) => r.map((cell) => measureAndEmit(cell, msz, false)));
        const cols = Math.max(1, ...measured.map((r) => r.length));
        const colW = new Array(cols).fill(0);
        const rowH = measured.map((r) => {
          let ma = msz * 0.8, md = msz * 0.3;
          r.forEach((c, ci) => { colW[ci] = Math.max(colW[ci], c.w); ma = Math.max(ma, c.ascent); md = Math.max(md, c.descent); });
          return { a: ma, d: md, h: ma + md + 5 };
        });
        const totalH = rowH.reduce((s, r) => s + r.h, 0);
        const totalW = colW.reduce((s, w) => s + w, 0) + (cols - 1) * 14;
        const topY = -totalH * 0.5 - sz * 0.22;
        const botY = topY + totalH;
        const lw = Math.max(1.2, sz * 0.065);
        // Left & right brackets
        const lx = cx + 4;
        const rx = cx + totalW + 16;
        localL.push({ x0: lx + 5, y0: topY, x1: lx, y1: topY, w: lw });
        localL.push({ x0: lx, y0: topY, x1: lx, y1: botY, w: lw });
        localL.push({ x0: lx, y0: botY, x1: lx + 5, y1: botY, w: lw });
        localL.push({ x0: rx - 5, y0: topY, x1: rx, y1: topY, w: lw });
        localL.push({ x0: rx, y0: topY, x1: rx, y1: botY, w: lw });
        localL.push({ x0: rx, y0: botY, x1: rx - 5, y1: botY, w: lw });

        let ry = topY;
        measured.forEach((r, ri) => {
          const baseY = ry + rowH[ri].a;
          let rxCur = cx + 10;
          r.forEach((cell, ci) => {
            const ox = rxCur + (colW[ci] - cell.w) * 0.5;
            for (const g of cell.g) localG.push({ ...g, x: g.x + ox, y: g.y + baseY });
            for (const l of cell.l) localL.push({ ...l, x0: l.x0 + ox, y0: l.y0 + baseY, x1: l.x1 + ox, y1: l.y1 + baseY });
            rxCur += colW[ci] + 14;
          });
          ry += rowH[ri].h;
        });
        cx += totalW + 22;
        ascent = Math.max(ascent, -topY + 2);
        descent = Math.max(descent, botY + 2);
      }
    }
    return { w: cx, ascent, descent, g: localG, l: localL };
  }

  const res = measureAndEmit(nodes, sizePx, displayMode);
  glyphs.push(...res.g);
  lines.push(...res.l);
  return { width: res.w, ascent: res.ascent, descent: res.descent, height: res.ascent + res.descent, glyphs, lines };
}

export function drawLaidOutMath(glEngine, layout, x, baselineY, color) {
  for (const l of layout.lines) {
    glEngine.pushLine2D(x + l.x0, baselineY + l.y0, x + l.x1, baselineY + l.y1, l.w, color);
  }
  for (const g of layout.glyphs) {
    glEngine.pushText(g.text, x + g.x, baselineY + g.y, g.size, g.fontId, color);
  }
}

// =========================================================================
// 2. Analytical SVG Vector Scene Renderer (renders pre-parsed fig1..fig5 SVG JSON)
// =========================================================================
export function parseHexRgba(hex, alpha = 1.0) {
  if (!hex || hex === 'none' || hex === 'transparent') return [0, 0, 0, 0];
  if (Array.isArray(hex)) return hex;
  const s = String(hex).trim();
  const rgbaM = s.match(/^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i);
  if (rgbaM) {
    return [Number(rgbaM[1]) / 255, Number(rgbaM[2]) / 255, Number(rgbaM[3]) / 255, (rgbaM[4] !== undefined ? Number(rgbaM[4]) : 1) * alpha];
  }
  let h = s.replace(/^#/, '');
  if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
  if (h.length !== 6) return [0.85, 0.9, 0.96, alpha];
  return [
    parseInt(h.slice(0, 2), 16) / 255,
    parseInt(h.slice(2, 4), 16) / 255,
    parseInt(h.slice(4, 6), 16) / 255,
    alpha,
  ];
}

export function drawVectorSvgFigure(glEngine, svgData, dstX, dstY, dstW, dstH) {
  if (!svgData || !svgData.items) return;
  const vbW = svgData.w || 800;
  const vbH = svgData.h || 420;
  const scale = Math.min(dstW / vbW, dstH / vbH);
  const ox = dstX + (dstW - vbW * scale) * 0.5;
  const oy = dstY + (dstH - vbH * scale) * 0.5;
  const sx = (v) => ox + v * scale;
  const sy = (v) => oy + v * scale;

  glEngine.pushClip(dstX, dstY, dstW, dstH);
  for (const it of svgData.items) {
    if (it.t === 'rect') {
      const fill = parseHexRgba(it.fill, it.fo ?? 1);
      const stroke = parseHexRgba(it.stroke, it.so ?? 1);
      glEngine.pushBox(sx(it.x), sy(it.y), it.w * scale, it.h * scale, fill, {
        radius: (it.rx || 0) * scale,
        borderW: stroke[3] > 0.01 ? Math.max(0.8, (it.sw || 1) * scale) : 0,
        border: stroke,
      });
    } else if (it.t === 'circle') {
      const fill = parseHexRgba(it.fill, it.fo ?? 1);
      const stroke = parseHexRgba(it.stroke, it.so ?? 1);
      glEngine.pushCircle(sx(it.cx), sy(it.cy), Math.max(1.2, it.r * scale), fill, {
        borderW: stroke[3] > 0.01 ? Math.max(0.8, (it.sw || 1) * scale) : 0,
        border: stroke,
      });
    } else if (it.t === 'line') {
      const stroke = parseHexRgba(it.stroke, it.so ?? 1);
      if (stroke[3] > 0.01) {
        if (it.dash) {
          glEngine.pushPolyline2D([[sx(it.x1), sy(it.y1)], [sx(it.x2), sy(it.y2)]], Math.max(0.9, (it.sw || 1) * scale), stroke, false, true);
        } else {
          glEngine.pushLine2D(sx(it.x1), sy(it.y1), sx(it.x2), sy(it.y2), Math.max(0.9, (it.sw || 1) * scale), stroke);
        }
      }
    } else if (it.t === 'poly') {
      const pts = it.pts.map((p) => [sx(p[0]), sy(p[1])]);
      const fill = parseHexRgba(it.fill, it.fo ?? 1);
      const stroke = parseHexRgba(it.stroke, it.so ?? 1);
      if (fill[3] > 0.01 && pts.length >= 3) glEngine.pushPolyFill2D(pts, fill);
      if (stroke[3] > 0.01 && pts.length >= 2) {
        glEngine.pushPolyline2D(pts, Math.max(1.0, (it.sw || 1.2) * scale), stroke, !!it.closed, !!it.dash);
      }
    } else if (it.t === 'text') {
      const fill = parseHexRgba(it.fill, it.fo ?? 1);
      if (fill[3] <= 0.01 || !it.text) continue;
      const fsz = Math.max(5.8, (it.fs || 12) * scale);
      const fid = it.mono ? (it.bold ? FONT_MONO_BOLD : FONT_MONO) : (it.bold ? FONT_SANS_BOLD : FONT_SANS);
      if (it.rot) {
        // Place rotated -90deg Y-axis title neatly horizontally above its axis without crossing tick values
        const rfsz = Math.max(6.2, fsz * 0.85);
        glEngine.pushText(it.text, sx(it.x) + 16 * scale, sy(Math.max(46, it.y - 108)), rfsz, fid, [fill[0], fill[1], fill[2], Math.min(fill[3], 0.78)]);
        continue;
      }
      const tw = glEngine.fontBank.measureWidth(it.text, fid, fsz);
      let tx = sx(it.x);
      if (it.anchor === 'middle') tx -= tw * 0.5;
      else if (it.anchor === 'end') tx -= tw;
      glEngine.pushText(it.text, tx, sy(it.y), fsz, fid, fill);
    }
  }
  glEngine.popClip();
}

// =========================================================================
// 3. Authentic Archify v3.0.1 Pure-Vector WebGL2 Renderer (Zero <svg>/<iframe> DOM!)
//    Renders all 5 Archify diagram modes (Architecture, Dataflow, Workflow,
//    Sequence, Lifecycle) across all 4 official presets (Blueprint, Signal Flow,
//    Editorial, Classic) x Dark & Light themes directly from compiled Archify SVG!
// =========================================================================
const ARCHIFY_THEMES = {
  blueprint: {
    dark: {
      bg: '#06131f', grid: '#17425a', panel: 'rgba(7, 27, 43, 0.94)', panelBorder: '#27627f',
      laneFill: 'rgba(10, 43, 66, 0.36)', laneStroke: '#34799a',
      text: '#e3f6ff', textMuted: '#91b8ca', textDim: '#557e92', textFaint: '#739caf', mask: '#0a2031',
      frontendFill: 'rgba(26, 157, 193, 0.16)', frontendStroke: '#66d9ef',
      backendFill: 'rgba(31, 155, 124, 0.15)', backendStroke: '#69dfbd',
      databaseFill: 'rgba(120, 105, 196, 0.16)', databaseStroke: '#b4a8ff',
      cloudFill: 'rgba(197, 145, 43, 0.15)', cloudStroke: '#ffd166',
      securityFill: 'rgba(199, 76, 104, 0.15)', securityStroke: '#ff8da1',
      messagebusFill: 'rgba(207, 112, 49, 0.15)', messagebusStroke: '#ffad66',
      externalFill: 'rgba(84, 119, 139, 0.20)', externalStroke: '#a7cad9',
      arrow: '#78a3b7', arrowEmphasis: '#64dfc1',
      regionFill: 'rgba(197, 145, 43, 0.08)',
      toolbarBg: 'rgba(7, 28, 45, 0.94)', toolbarBorder: '#34799a', toolbarText: '#d8f3ff',
      srcBg: 'rgba(31, 155, 124, 0.22)', srcStroke: '#69dfbd', srcText: '#69dfbd',
      badgeLabel: 'BLUEPRINT / REV 01', badgeCol: '#66d9ef', gridAlpha: 0.58,
    },
    light: {
      bg: '#edf7fa', grid: '#b5d5e1', panel: 'rgba(249, 253, 255, 0.97)', panelBorder: '#78aabd',
      laneFill: 'rgba(210, 232, 240, 0.42)', laneStroke: '#83b2c4',
      text: '#123344', textMuted: '#4e7486', textDim: '#7a9ca9', textFaint: '#668c9d', mask: '#f9fdff',
      frontendFill: 'rgba(8, 145, 178, 0.09)', frontendStroke: '#087f9c',
      backendFill: 'rgba(5, 128, 101, 0.09)', backendStroke: '#08755f',
      databaseFill: 'rgba(100, 75, 180, 0.09)', databaseStroke: '#6757a8',
      cloudFill: 'rgba(181, 120, 15, 0.09)', cloudStroke: '#a86609',
      securityFill: 'rgba(190, 48, 80, 0.08)', securityStroke: '#b32f50',
      messagebusFill: 'rgba(196, 81, 22, 0.08)', messagebusStroke: '#b65120',
      externalFill: 'rgba(79, 112, 128, 0.09)', externalStroke: '#506f7e',
      arrow: '#6d93a5', arrowEmphasis: '#087f69',
      regionFill: 'rgba(181, 120, 15, 0.06)',
      toolbarBg: 'rgba(247, 252, 254, 0.96)', toolbarBorder: '#8ab5c5', toolbarText: '#294f61',
      srcBg: 'rgba(5, 128, 101, 0.12)', srcStroke: '#08755f', srcText: '#08755f',
      badgeLabel: 'BLUEPRINT / REV 01', badgeCol: '#087f9c', gridAlpha: 0.65,
    },
  },
  'signal-flow': {
    dark: {
      bg: '#030711', grid: '#15233a', panel: 'rgba(6, 14, 28, 0.92)', panelBorder: '#1d3350',
      laneFill: 'rgba(9, 22, 40, 0.52)', laneStroke: '#2c4564',
      text: '#f5fbff', textMuted: '#9eb0c7', textDim: '#5c728d', textFaint: '#7890ad', mask: '#07101e',
      frontendFill: 'rgba(6, 182, 212, 0.16)', frontendStroke: '#67e8f9',
      backendFill: 'rgba(16, 185, 129, 0.16)', backendStroke: '#5eead4',
      databaseFill: 'rgba(139, 92, 246, 0.18)', databaseStroke: '#c4b5fd',
      cloudFill: 'rgba(245, 158, 11, 0.15)', cloudStroke: '#fcd34d',
      securityFill: 'rgba(244, 63, 94, 0.15)', securityStroke: '#fda4af',
      messagebusFill: 'rgba(249, 115, 22, 0.15)', messagebusStroke: '#fdba74',
      externalFill: 'rgba(71, 85, 105, 0.26)', externalStroke: '#a5b4c7',
      arrow: '#7890ad', arrowEmphasis: '#2dd4bf',
      regionFill: 'rgba(245, 158, 11, 0.06)',
      toolbarBg: 'rgba(7, 16, 30, 0.92)', toolbarBorder: '#29415f', toolbarText: '#e2f1ff',
      srcBg: 'rgba(16, 185, 129, 0.20)', srcStroke: '#5eead4', srcText: '#5eead4',
      badgeLabel: 'SIGNAL FLOW', badgeCol: '#2dd4bf', gridAlpha: 0.42,
    },
    light: {
      bg: '#f4f9fc', grid: '#d4e5ee', panel: 'rgba(255, 255, 255, 0.96)', panelBorder: '#bfd5e2',
      laneFill: 'rgba(232, 243, 248, 0.62)', laneStroke: '#a9c5d5',
      text: '#102638', textMuted: '#587287', textDim: '#7f98aa', textFaint: '#668397', mask: '#ffffff',
      frontendFill: 'rgba(6, 182, 212, 0.10)', frontendStroke: '#0789a1',
      backendFill: 'rgba(5, 150, 105, 0.10)', backendStroke: '#087f69',
      databaseFill: 'rgba(124, 58, 237, 0.10)', databaseStroke: '#7254c7',
      cloudFill: 'rgba(217, 119, 6, 0.09)', cloudStroke: '#b9670b',
      securityFill: 'rgba(225, 29, 72, 0.09)', securityStroke: '#c53a59',
      messagebusFill: 'rgba(234, 88, 12, 0.09)', messagebusStroke: '#c65f27',
      externalFill: 'rgba(100, 116, 139, 0.11)', externalStroke: '#607a8c',
      arrow: '#7b97aa', arrowEmphasis: '#0d9488',
      regionFill: 'rgba(217, 119, 6, 0.05)',
      toolbarBg: 'rgba(255, 255, 255, 0.96)', toolbarBorder: '#bfd5e2', toolbarText: '#1e3a52',
      srcBg: 'rgba(5, 150, 105, 0.12)', srcStroke: '#087f69', srcText: '#087f69',
      badgeLabel: 'SIGNAL FLOW', badgeCol: '#0789a1', gridAlpha: 0.45,
    },
  },
  editorial: {
    dark: {
      bg: '#181611', grid: '#39342a', panel: 'rgba(35, 31, 24, 0.96)', panelBorder: '#625a4a',
      laneFill: 'rgba(52, 46, 35, 0.48)', laneStroke: '#726957',
      text: '#f4eddf', textMuted: '#b9ae9b', textDim: '#8b806f', textFaint: '#9d917e', mask: '#231f18',
      frontendFill: 'rgba(43, 133, 142, 0.18)', frontendStroke: '#7fc6c7',
      backendFill: 'rgba(63, 132, 92, 0.18)', backendStroke: '#8fc29e',
      databaseFill: 'rgba(117, 91, 141, 0.19)', databaseStroke: '#c0a4d0',
      cloudFill: 'rgba(170, 119, 49, 0.18)', cloudStroke: '#d8ad68',
      securityFill: 'rgba(157, 69, 65, 0.19)', securityStroke: '#df9085',
      messagebusFill: 'rgba(174, 79, 42, 0.18)', messagebusStroke: '#df946f',
      externalFill: 'rgba(126, 115, 96, 0.20)', externalStroke: '#b8ad99',
      arrow: '#948978', arrowEmphasis: '#dd6b3d',
      regionFill: 'rgba(170, 119, 49, 0.08)',
      toolbarBg: 'rgba(35, 31, 24, 0.94)', toolbarBorder: '#625a4a', toolbarText: '#eee5d5',
      srcBg: 'rgba(63, 132, 92, 0.22)', srcStroke: '#8fc29e', srcText: '#8fc29e',
      badgeLabel: 'EDITORIAL / FIELD NOTE', badgeCol: '#dd6b3d', gridAlpha: 0.34,
    },
    light: {
      bg: '#f2eee5', grid: '#d8d0c2', panel: 'rgba(251, 248, 241, 0.98)', panelBorder: '#c4b9a6',
      laneFill: 'rgba(229, 221, 207, 0.42)', laneStroke: '#b8aa94',
      text: '#242018', textMuted: '#6f6658', textDim: '#8e8474', textFaint: '#817767', mask: '#fbf8f1',
      frontendFill: 'rgba(31, 117, 126, 0.10)', frontendStroke: '#287e84',
      backendFill: 'rgba(42, 119, 75, 0.10)', backendStroke: '#397b53',
      databaseFill: 'rgba(105, 75, 130, 0.10)', databaseStroke: '#765d86',
      cloudFill: 'rgba(157, 103, 31, 0.11)', cloudStroke: '#9a671f',
      securityFill: 'rgba(153, 58, 52, 0.10)', securityStroke: '#9e463f',
      messagebusFill: 'rgba(182, 70, 27, 0.10)', messagebusStroke: '#ad4b25',
      externalFill: 'rgba(101, 91, 75, 0.10)', externalStroke: '#746b5e',
      arrow: '#8a806f', arrowEmphasis: '#bb4c23',
      regionFill: 'rgba(157, 103, 31, 0.06)',
      toolbarBg: 'rgba(251, 248, 241, 0.96)', toolbarBorder: '#c4b9a6', toolbarText: '#40392f',
      srcBg: 'rgba(42, 119, 75, 0.12)', srcStroke: '#397b53', srcText: '#397b53',
      badgeLabel: 'EDITORIAL / FIELD NOTE', badgeCol: '#bb4c23', gridAlpha: 0.36,
    },
  },
  classic: {
    dark: {
      bg: '#020617', grid: '#1e293b', panel: 'rgba(15, 23, 42, 0.88)', panelBorder: '#1e293b',
      laneFill: 'rgba(15, 23, 42, 0.34)', laneStroke: '#334155',
      text: '#ffffff', textMuted: '#94a3b8', textDim: '#64748b', textFaint: '#7d8da1', mask: '#0f172a',
      frontendFill: 'rgba(8, 51, 68, 0.45)', frontendStroke: '#22d3ee',
      backendFill: 'rgba(6, 78, 59, 0.45)', backendStroke: '#34d399',
      databaseFill: 'rgba(76, 29, 149, 0.45)', databaseStroke: '#a78bfa',
      cloudFill: 'rgba(120, 53, 15, 0.35)', cloudStroke: '#fbbf24',
      securityFill: 'rgba(136, 19, 55, 0.45)', securityStroke: '#fb7185',
      messagebusFill: 'rgba(251, 146, 60, 0.32)', messagebusStroke: '#fb923c',
      externalFill: 'rgba(30, 41, 59, 0.55)', externalStroke: '#94a3b8',
      arrow: '#64748b', arrowEmphasis: '#34d399',
      regionFill: 'rgba(251, 191, 36, 0.06)',
      toolbarBg: 'rgba(15, 23, 42, 0.92)', toolbarBorder: '#334155', toolbarText: '#e2e8f0',
      srcBg: 'rgba(6, 78, 59, 0.45)', srcStroke: '#34d399', srcText: '#34d399',
      badgeLabel: 'ARCHIFY // CLASSIC', badgeCol: '#22d3ee', gridAlpha: 0.45,
    },
    light: {
      bg: '#f4f5f7', grid: '#e2e8f0', panel: '#ffffff', panelBorder: '#d8dee6',
      laneFill: 'rgba(248, 250, 252, 0.72)', laneStroke: '#cbd5e1',
      text: '#111827', textMuted: '#5b6474', textDim: '#8a94a4', textFaint: '#6b7280', mask: '#ffffff',
      frontendFill: 'rgba(34, 211, 238, 0.15)', frontendStroke: '#0891b2',
      backendFill: 'rgba(52, 211, 153, 0.18)', backendStroke: '#059669',
      databaseFill: 'rgba(167, 139, 250, 0.20)', databaseStroke: '#7c3aed',
      cloudFill: 'rgba(251, 191, 36, 0.18)', cloudStroke: '#d97706',
      securityFill: 'rgba(251, 113, 133, 0.15)', securityStroke: '#e11d48',
      messagebusFill: 'rgba(251, 146, 60, 0.15)', messagebusStroke: '#ea580c',
      externalFill: 'rgba(148, 163, 184, 0.18)', externalStroke: '#64748b',
      arrow: '#94a3b8', arrowEmphasis: '#059669',
      regionFill: 'rgba(251, 191, 36, 0.06)',
      toolbarBg: 'rgba(255, 255, 255, 0.95)', toolbarBorder: '#cbd5e1', toolbarText: '#334155',
      srcBg: 'rgba(5, 150, 105, 0.12)', srcStroke: '#059669', srcText: '#059669',
      badgeLabel: 'ARCHIFY // CLASSIC', badgeCol: '#0891b2', gridAlpha: 0.45,
    },
  },
};

const PRESET_ORDER = ['blueprint', 'signal-flow', 'editorial', 'classic'];
const PRESET_NAMES = {
  blueprint: 'Blueprint',
  'signal-flow': 'Signal Flow',
  editorial: 'Editorial',
  classic: 'Classic',
};

function resolveArchifyColor(theme, key, alphaMul = 1.0) {
  const c = parseHexRgba(theme[key] || theme.text, 1.0);
  return [c[0], c[1], c[2], c[3] * alphaMul];
}

function resolveArchifyClassStyle(cls, theme, preset, alphaMul = 1.0) {
  const mk = (fillKey, strokeKey, dash = null) => ({
    fill: fillKey ? resolveArchifyColor(theme, fillKey, alphaMul) : [0, 0, 0, 0],
    stroke: strokeKey ? resolveArchifyColor(theme, strokeKey, alphaMul) : [0, 0, 0, 0],
    dash,
  });
  switch (cls) {
    case 'c-mask': return mk('mask', null);
    case 'c-frontend': return mk('frontendFill', 'frontendStroke');
    case 'c-backend': return mk('backendFill', 'backendStroke');
    case 'c-database': return mk('databaseFill', 'databaseStroke');
    case 'c-cloud': return mk('cloudFill', 'cloudStroke');
    case 'c-security': return mk('securityFill', 'securityStroke');
    case 'c-messagebus': return mk('messagebusFill', 'messagebusStroke');
    case 'c-external': return mk('externalFill', 'externalStroke');
    case 'c-security-group': return mk(null, 'securityStroke', preset === 'blueprint' ? [7, 3] : [4, 4]);
    case 'c-region': return mk('regionFill', 'cloudStroke', preset === 'blueprint' ? [12, 4, 2, 4] : (preset === 'editorial' ? [9, 4] : [8, 4]));
    case 'c-lane': return mk('laneFill', 'laneStroke', preset === 'blueprint' ? [7, 3] : [6, 6]);
    case 'c-lane-wash': return mk('laneFill', null);
    case 'c-lane-rule': return mk(null, 'laneStroke');
    case 'a-default': return mk(null, 'arrow');
    case 'a-emphasis': return mk(null, 'arrowEmphasis');
    case 'a-security': return mk(null, 'securityStroke', [5, 5]);
    case 'a-dashed': return mk(null, 'databaseStroke', [4, 4]);
    case 'm-default': return mk('arrow', null);
    case 'm-emphasis': return mk('arrowEmphasis', null);
    case 'm-security': return mk('securityStroke', null);
    case 'm-dashed': return mk('databaseStroke', null);
    case 's-frontend': return mk(null, 'frontendStroke');
    case 's-backend': return mk(null, 'backendStroke');
    case 's-database': return mk(null, 'databaseStroke');
    case 's-cloud': return mk(null, 'cloudStroke');
    case 's-security': return mk(null, 'securityStroke');
    case 's-messagebus': return mk(null, 'messagebusStroke');
    case 's-external': return mk(null, 'externalStroke');
    case 't-primary': return mk('text', null);
    case 't-muted': return mk('textMuted', null);
    case 't-dim': return mk('textDim', null);
    case 't-frontend': return mk('frontendStroke', null);
    case 't-backend': return mk('backendStroke', null);
    case 't-database': return mk('databaseStroke', null);
    case 't-cloud': return mk('cloudStroke', null);
    case 't-security': return mk('securityStroke', null);
    case 't-messagebus': return mk('messagebusStroke', null);
    case 't-external': return mk('externalStroke', null);
    case 't-edge-default': return mk('arrow', null);
    case 't-edge-emphasis': return mk('arrowEmphasis', null);
    case 't-edge-security': return mk('securityStroke', null);
    case 't-edge-dashed': return mk('databaseStroke', null);
    default: return mk(null, 'arrow');
  }
}

function resolveStyleVar(varName, theme, alphaMul = 1.0) {
  const map = {
    mask: 'mask',
    arrow: 'arrow',
    'arrow-emphasis': 'arrowEmphasis',
    'frontend-stroke': 'frontendStroke',
    'backend-stroke': 'backendStroke',
    'database-stroke': 'databaseStroke',
    'cloud-stroke': 'cloudStroke',
    'security-stroke': 'securityStroke',
    'messagebus-stroke': 'messagebusStroke',
    'external-stroke': 'externalStroke',
  };
  const key = map[varName];
  return key ? resolveArchifyColor(theme, key, alphaMul) : parseHexRgba(varName, alphaMul);
}

function samplePolylinePoint(pts, frac) {
  if (!pts || pts.length < 2) return pts ? pts[0] : [0, 0];
  let total = 0;
  const lens = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const L = Math.hypot(pts[i + 1][0] - pts[i][0], pts[i + 1][1] - pts[i][1]);
    lens.push(L);
    total += L;
  }
  if (total < 1e-4) return pts[0];
  let target = Math.max(0, Math.min(1, frac)) * total;
  for (let i = 0; i < lens.length; i++) {
    if (target <= lens[i] || i === lens.length - 1) {
      const t = lens[i] > 1e-4 ? target / lens[i] : 0;
      return [
        pts[i][0] + (pts[i + 1][0] - pts[i][0]) * t,
        pts[i][1] + (pts[i + 1][1] - pts[i][1]) * t,
      ];
    }
    target -= lens[i];
  }
  return pts[pts.length - 1];
}

function drawArrowhead(gl, pts, col, scale) {
  if (!pts || pts.length < 2) return;
  const tip = pts[pts.length - 1];
  let prev = pts[pts.length - 2];
  for (let i = pts.length - 2; i >= 0; i--) {
    if (Math.hypot(tip[0] - pts[i][0], tip[1] - pts[i][1]) > 0.5) {
      prev = pts[i];
      break;
    }
  }
  const dx = tip[0] - prev[0];
  const dy = tip[1] - prev[1];
  const L = Math.hypot(dx, dy);
  if (L < 1e-4) return;
  const ux = dx / L, uy = dy / L;
  const nx = -uy, ny = ux;
  const len = Math.max(6.0, 9.5 * scale);
  const halfW = Math.max(2.6, 3.6 * scale);
  const bx = tip[0] - ux * len;
  const by = tip[1] - uy * len;
  gl.pushTri2D(tip[0], tip[1], bx + nx * halfW, by + ny * halfW, bx - nx * halfW, by - ny * halfW, col);
}

export class ArchifyVectorWidget {
  constructor(blueprintJson = null) {
    this.spec = null;
    this.activeViewIdx = 0;
    this.panX = 0;
    this.panY = 0;
    this.zoom = 1.0;
    this.hoveredId = null;
    this.selectedId = null;
    this.pathMode = true;
    this.liveMotion = true;
    this.themeOverride = null; // null = sync seamlessly with portal dark/light; 'dark'|'light' = user toggle
    this.presetOverride = null; // null = use diagram's authored Archify preset
    this._dragging = false;
    this._lastMx = 0;
    this._lastMy = 0;
    this._canvasRect = null;
    this.nodes = [];
    this.edges = [];
    this.nodeMap = new Map();
    this.adjMap = new Map();
    if (blueprintJson) this.load(blueprintJson);
  }

  load(blueprintJson) {
    this.spec = blueprintJson;
    this.activeViewIdx = 0;
    this.panX = 0;
    this.panY = 0;
    this.zoom = 1.0;
    this.selectedId = null;
    this.presetOverride = null;
    this.nodes = (blueprintJson && Array.isArray(blueprintJson.nodes)) ? blueprintJson.nodes : [];
    this.edges = (blueprintJson && Array.isArray(blueprintJson.edges)) ? blueprintJson.edges : [];
    this.nodeMap = new Map();
    this.adjMap = new Map();
    for (const n of this.nodes) {
      this.nodeMap.set(n.id, n);
      this.adjMap.set(n.id, new Set([n.id]));
    }
    for (const e of this.edges) {
      if (e.from && e.to) {
        if (!this.adjMap.has(e.from)) this.adjMap.set(e.from, new Set([e.from]));
        if (!this.adjMap.has(e.to)) this.adjMap.set(e.to, new Set([e.to]));
        this.adjMap.get(e.from).add(e.to);
        this.adjMap.get(e.to).add(e.from);
      }
    }
  }

  handlePointerDown(mx, my) {
    const r = this._canvasRect;
    if (!r || mx < r.x || mx > r.x + r.w || my < r.y || my > r.y + r.h) return false;
    this._dragging = true;
    this._lastMx = mx;
    this._lastMy = my;
    return true;
  }

  handlePointerMove(mx, my) {
    if (!this._dragging) return false;
    this.panX += (mx - this._lastMx);
    this.panY += (my - this._lastMy);
    this._lastMx = mx;
    this._lastMy = my;
    return true;
  }

  handlePointerUp() {
    this._dragging = false;
  }

  handleWheel(deltaY) {
    const step = deltaY < 0 ? 1.10 : 0.91;
    this.zoom = Math.max(0.55, Math.min(2.40, this.zoom * step));
    return true;
  }

  render(gl, x, y, w, h, timeSec, lightMix, registerHit) {
    const spec = this.spec;
    const isLight = this.themeOverride ? (this.themeOverride === 'light') : (lightMix > 0.5);
    const themeKey = isLight ? 'light' : 'dark';
    const preset = this.presetOverride || (spec && spec.preset) || 'blueprint';
    const theme = (ARCHIFY_THEMES[preset] || ARCHIFY_THEMES.blueprint)[themeKey];
    const cBg = parseHexRgba(theme.bg);
    const cGrid = parseHexRgba(theme.grid, theme.gridAlpha);
    const cPanel = parseHexRgba(theme.panel);
    const cPanelBorder = parseHexRgba(theme.panelBorder);
    const cText = parseHexRgba(theme.text);
    const cMuted = parseHexRgba(theme.textMuted);
    const cDim = parseHexRgba(theme.textDim);
    const cToolbarBg = parseHexRgba(theme.toolbarBg);
    const cToolbarBorder = parseHexRgba(theme.toolbarBorder);
    const cToolbarText = parseHexRgba(theme.toolbarText);
    const cBadge = parseHexRgba(theme.badgeCol);
    const cEm = parseHexRgba(theme.arrowEmphasis);
    const cSrcBg = parseHexRgba(theme.srcBg);
    const cSrcStroke = parseHexRgba(theme.srcStroke);
    const cSrcText = parseHexRgba(theme.srcText);
    const cMask = parseHexRgba(theme.mask);

    // Outer Archify stage backdrop (clipped cleanly)
    gl.pushBox(x, y, w, h, cBg, {
      radius: 8,
      borderW: 1,
      border: [cPanelBorder[0], cPanelBorder[1], cPanelBorder[2], 0.72],
    });
    gl.pushClip(x + 1, y + 1, w - 2, h - 2);

    // Outer preset drafting sheet grid (matches Archify Blueprint & Editorial framing!)
    if (preset === 'blueprint' || preset === 'editorial') {
      const outerStep = 36;
      const gCol = [cGrid[0], cGrid[1], cGrid[2], preset === 'blueprint' ? 0.34 : 0.22];
      for (let gx = x + outerStep; gx < x + w; gx += outerStep) {
        gl.pushLine2D(gx, y, gx, y + h, 0.75, gCol);
      }
      for (let gy = y + outerStep; gy < y + h; gy += outerStep) {
        gl.pushLine2D(x, gy, x + w, gy, 0.75, gCol);
      }
    }

    if (!spec || !spec.items) {
      gl.pushText('Loading Archify v3.0.1 blueprint...', x + 22, y + 36, 12.5, FONT_MONO, cMuted);
      gl.popClip();
      return;
    }

    const meta = spec.meta || {};
    const views = meta.views || [];
    const activeView = views[this.activeViewIdx] || null;
    const focusSet = (activeView && Array.isArray(activeView.focus) && activeView.focus.length > 0 && this.activeViewIdx > 0)
      ? new Set(activeView.focus)
      : null;
    const selPathSet = (this.selectedId && this.pathMode)
      ? (this.adjMap.get(this.selectedId) || new Set([this.selectedId]))
      : null;

    const isCompact = w < 760;
    const padOuter = isCompact ? 10 : 18;
    const showCards = (h >= 660 && Array.isArray(spec.cards) && spec.cards.length > 0 && !isCompact);
    const cardsH = showCards ? 104 : 0;

    // -----------------------------------------------------------------------
    // 1. Authentic Archify Header (Title + Preset Stamp + Floating Toolbar Pill)
    // -----------------------------------------------------------------------
    const hdrY = y + (isCompact ? 10 : 14);
    const titleX = x + padOuter;

    // Preset semantic diamond / dot mark before title
    if (preset === 'blueprint' || preset === 'editorial') {
      const dm = 5;
      const dcx = titleX + 6;
      const dcy = hdrY + 11;
      if (preset === 'editorial') {
        gl.pushTri2D(dcx, dcy - dm, dcx + dm, dcy, dcx, dcy + dm, cBadge);
        gl.pushTri2D(dcx, dcy - dm, dcx, dcy + dm, dcx - dm, dcy, cBadge);
      } else {
        gl.pushPolyline2D([[dcx, dcy - dm], [dcx + dm, dcy], [dcx, dcy + dm], [dcx - dm, dcy]], 1.35, cBadge, true);
      }
    } else {
      gl.pushCircle(titleX + 6, hdrY + 11, 4.2, cBadge);
    }

    const titleSz = isCompact ? 14 : 17.5;
    const titleTxt = meta.title || 'Archify Interactive Blueprint';
    const titleW = gl.pushText(titleTxt, titleX + 18, hdrY + 16, titleSz, FONT_SANS_BOLD, cText);

    // Preset Stamp Badge next to title (BLUEPRINT / REV 01, SIGNAL FLOW, EDITORIAL / FIELD NOTE)
    const stampTxt = theme.badgeLabel;
    const stampW = gl.fontBank.measureWidth(stampTxt, FONT_MONO_BOLD, 8.6, 0.7) + 14;
    const stampX = titleX + 28 + titleW;
    if (!isCompact && stampX + stampW < x + w - 310) {
      if (preset === 'blueprint') {
        gl.pushBox(stampX, hdrY + 2, stampW, 1.2, cBadge);
        gl.pushText(stampTxt, stampX + 7, hdrY + 14, 8.6, FONT_MONO_BOLD, cBadge, { letterSpacing: 0.7 });
        gl.pushBox(stampX, hdrY + 19, stampW, 1.2, cBadge);
      } else if (preset === 'editorial') {
        gl.pushText(stampTxt, stampX + 4, hdrY + 14, 8.6, FONT_MONO_BOLD, cBadge, { letterSpacing: 0.7 });
        gl.pushBox(stampX + 4, hdrY + 18, stampW - 8, 1.4, cBadge);
      } else {
        gl.pushBox(stampX, hdrY + 1, stampW, 20, [cBadge[0], cBadge[1], cBadge[2], 0.10], {
          radius: 10, borderW: 1, border: [cBadge[0], cBadge[1], cBadge[2], 0.65],
        });
        gl.pushText(stampTxt, stampX + 7, hdrY + 14, 8.4, FONT_MONO_BOLD, cBadge, { letterSpacing: 0.65 });
      }
    }

    // Floating Top-Right Archify Toolbar Pill (Theme Toggle | Preset | Live) with crisp analytical vector icons (ZERO '?' glyphs!)
    const tbH = 28;
    const tbY = hdrY - 2;
    const presetTxt = PRESET_NAMES[preset] || 'Blueprint';
    const themeTxt = isLight ? 'Dark' : 'Light';
    const liveTxt = this.liveMotion ? 'Live' : 'Still';
    const btnThemeW = gl.fontBank.measureWidth(themeTxt, FONT_MONO_BOLD, 9.4) + 28;
    const btnPresetW = gl.fontBank.measureWidth(presetTxt, FONT_MONO_BOLD, 9.4) + 28;
    const btnLiveW = gl.fontBank.measureWidth(liveTxt, FONT_MONO_BOLD, 9.4) + 26;
    const pillGap = 4;
    const pillTotalW = btnThemeW + btnPresetW + btnLiveW + pillGap * 4 + 4;
    const pillX = x + w - padOuter - pillTotalW;

    if (pillX > titleX + 140) {
      gl.pushBox(pillX, tbY, pillTotalW, tbH, cToolbarBg, {
        radius: 8, borderW: 1, border: cToolbarBorder, glow: isLight ? 0 : 6,
      });
      let bx = pillX + 4;
      const midBtnY = tbY + tbH * 0.5;
      // Theme button (analytical vector moon / sun icon!)
      gl.pushBox(bx, tbY + 3, btnThemeW, tbH - 6, [cToolbarBorder[0], cToolbarBorder[1], cToolbarBorder[2], 0.14], { radius: 5 });
      if (isLight) {
        gl.pushCircle(bx + 11, midBtnY, 4.0, [0, 0, 0, 0], { borderW: 1.35, border: cToolbarText });
        gl.pushCircle(bx + 12.6, midBtnY - 1.0, 2.7, cToolbarBg);
      } else {
        gl.pushCircle(bx + 11, midBtnY, 3.0, [0, 0, 0, 0], { borderW: 1.35, border: cToolbarText });
        gl.pushCircle(bx + 11, midBtnY, 1.2, cToolbarText);
      }
      gl.pushText(themeTxt, bx + 20, tbY + 17.5, 9.4, FONT_MONO_BOLD, cToolbarText);
      if (registerHit) {
        registerHit({
          id: `arch-theme-${spec.id}`, x: bx, y: tbY + 2, w: btnThemeW, h: tbH - 4, cursor: 'pointer',
          onClick: () => { this.themeOverride = isLight ? 'dark' : 'light'; },
        });
      }
      bx += btnThemeW + pillGap;

      // Preset switcher button (analytical vector diamond icon!)
      gl.pushBox(bx, tbY + 3, btnPresetW, tbH - 6, [cBadge[0], cBadge[1], cBadge[2], 0.14], {
        radius: 5, borderW: 1, border: [cBadge[0], cBadge[1], cBadge[2], 0.45],
      });
      const px0 = bx + 11;
      gl.pushPolyline2D([[px0, midBtnY - 4], [px0 + 4, midBtnY], [px0, midBtnY + 4], [px0 - 4, midBtnY]], 1.25, cBadge, true);
      gl.pushText(presetTxt, bx + 20, tbY + 17.5, 9.4, FONT_MONO_BOLD, cBadge);
      if (registerHit) {
        registerHit({
          id: `arch-preset-${spec.id}`, x: bx, y: tbY + 2, w: btnPresetW, h: tbH - 4, cursor: 'pointer',
          onClick: () => {
            const ci = PRESET_ORDER.indexOf(preset);
            this.presetOverride = PRESET_ORDER[(ci + 1) % PRESET_ORDER.length];
          },
        });
      }
      bx += btnPresetW + pillGap;

      // Live trace animation toggle (analytical glowing status dot!)
      gl.pushBox(bx, tbY + 3, btnLiveW, tbH - 6, this.liveMotion ? [cEm[0], cEm[1], cEm[2], 0.16] : [0, 0, 0, 0], {
        radius: 5, borderW: this.liveMotion ? 1 : 0, border: [cEm[0], cEm[1], cEm[2], 0.50],
      });
      gl.pushCircle(bx + 11, midBtnY, 3.0, this.liveMotion ? cEm : [0, 0, 0, 0], {
        borderW: this.liveMotion ? 0 : 1.2, border: cMuted, glow: this.liveMotion ? 5 : 0,
      });
      gl.pushText(liveTxt, bx + 19, tbY + 17.5, 9.4, FONT_MONO_BOLD, this.liveMotion ? cEm : cMuted);
      if (registerHit) {
        registerHit({
          id: `arch-live-${spec.id}`, x: bx, y: tbY + 2, w: btnLiveW, h: tbH - 4, cursor: 'pointer',
          onClick: () => { this.liveMotion = !this.liveMotion; },
        });
      }
    }

    // Subtitle + Guided View Switcher Row
    const subY = hdrY + 26;
    const subTxt = meta.subtitle || '';
    let viewsRightX = x + w - padOuter;
    let viewStripLeft = viewsRightX;
    if (views.length > 1) {
      for (let vi = views.length - 1; vi >= 0; vi--) {
        const vw = views[vi];
        const lbl = vw.label || `View ${vi + 1}`;
        const bw = Math.max(58, gl.fontBank.measureWidth(lbl, FONT_MONO_BOLD, 9.0) + 14);
        viewStripLeft -= bw + 5;
        if (viewStripLeft < titleX + 180) { viewStripLeft += bw + 5; break; }
        const isAct = vi === this.activeViewIdx;
        gl.pushBox(viewStripLeft, subY - 3, bw, 20, isAct ? [cBadge[0], cBadge[1], cBadge[2], 0.18] : cToolbarBg, {
          radius: 4, borderW: 1, border: isAct ? cBadge : [cToolbarBorder[0], cToolbarBorder[1], cToolbarBorder[2], 0.6],
        });
        gl.pushText(lbl, viewStripLeft + 7, subY + 10.5, 9.0, isAct ? FONT_MONO_BOLD : FONT_MONO, isAct ? cText : cMuted);
        if (registerHit) {
          const idxCopy = vi;
          registerHit({
            id: `arch-view-${spec.id}-${vi}`, x: viewStripLeft, y: subY - 3, w: bw, h: 20, cursor: 'pointer',
            onClick: () => { this.activeViewIdx = idxCopy; this.selectedId = null; },
          });
        }
      }
    }
    const maxSubW = Math.max(120, viewStripLeft - (titleX + 18) - 12);
    if (subTxt && maxSubW > 140) {
      let clippedSub = subTxt;
      while (clippedSub.length > 16 && gl.fontBank.measureWidth(clippedSub, FONT_SANS, 10.5) > maxSubW) {
        clippedSub = clippedSub.slice(0, -4) + '…';
      }
      gl.pushText(clippedSub, titleX + 18, subY + 10.5, 10.5, FONT_SANS, cMuted);
    }

    // -----------------------------------------------------------------------
    // 2. Authentic Archify Inner Diagram Card Frame
    // -----------------------------------------------------------------------
    const cardX = x + padOuter;
    const cardY = subY + 24;
    const cardW = w - padOuter * 2;
    const footerH = 26;
    const cardH = Math.max(180, h - (cardY - y) - padOuter - footerH - cardsH - (showCards ? 10 : 0));
    this._canvasRect = { x: cardX, y: cardY, w: cardW, h: cardH };

    gl.pushBox(cardX, cardY, cardW, cardH, cPanel, {
      radius: preset === 'blueprint' ? 4 : 10,
      borderW: 1.2,
      border: cPanelBorder,
      glow: isLight ? 0 : 8,
    });
    gl.pushClip(cardX + 1, cardY + 1, cardW - 2, cardH - 2);

    // Compute exact viewBox fit transform (with pan & zoom)
    const vbW = (spec.viewBox && spec.viewBox[0]) || 1140;
    const vbH = (spec.viewBox && spec.viewBox[1]) || 720;
    const innerPad = isCompact ? 10 : 18;
    const baseScale = Math.min((cardW - innerPad * 2) / vbW, (cardH - innerPad * 2) / vbH) * this.zoom;
    const ox = cardX + (cardW - vbW * baseScale) * 0.5 + this.panX;
    const oy = cardY + (cardH - vbH * baseScale) * 0.5 + this.panY;
    const sx = (v) => ox + v * baseScale;
    const sy = (v) => oy + v * baseScale;

    // Inner SVG 40px drafting grid
    const gStep = Math.max(14, 40 * baseScale);
    const inGridCol = [cGrid[0], cGrid[1], cGrid[2], preset === 'blueprint' ? 0.36 : 0.24];
    const gxStart = cardX + (((ox - cardX) % gStep) + gStep) % gStep;
    const gyStart = cardY + (((oy - cardY) % gStep) + gStep) % gStep;
    for (let gx = gxStart; gx < cardX + cardW; gx += gStep) {
      gl.pushLine2D(gx, cardY, gx, cardY + cardH, 0.7, inGridCol);
    }
    for (let gy = gyStart; gy < cardY + cardH; gy += gStep) {
      gl.pushLine2D(cardX, gy, cardX + cardW, gy, 0.7, inGridCol);
    }

    // Blueprint 4-corner L-bracket crop registration marks (exact Archify Blueprint signature!)
    if (preset === 'blueprint') {
      const m = 10, arm = 16;
      const mc = [cPanelBorder[0], cPanelBorder[1], cPanelBorder[2], 0.85];
      gl.pushPolyline2D([[cardX + m, cardY + m + arm], [cardX + m, cardY + m], [cardX + m + arm, cardY + m]], 1.25, mc);
      gl.pushPolyline2D([[cardX + cardW - m - arm, cardY + m], [cardX + cardW - m, cardY + m], [cardX + cardW - m, cardY + m + arm]], 1.25, mc);
      gl.pushPolyline2D([[cardX + m, cardY + cardH - m - arm], [cardX + m, cardY + cardH - m], [cardX + m + arm, cardY + cardH - m]], 1.25, mc);
      gl.pushPolyline2D([[cardX + cardW - m - arm, cardY + cardH - m], [cardX + cardW - m, cardY + cardH - m], [cardX + cardW - m, cardY + cardH - m - arm]], 1.25, mc);
    } else if (preset === 'editorial') {
      // Authentic Editorial top-right plate stamp (`ARCHIFY / PLATE 04`)
      const pTxt = 'ARCHIFY / PLATE';
      const pw = gl.fontBank.measureWidth(pTxt, FONT_MONO_BOLD, 8.2, 0.7) + 12;
      const px = cardX + cardW - pw - 12;
      const py = cardY + 10;
      gl.pushBox(px, py, pw, 18, cMask, { radius: 2, borderW: 1, border: cPanelBorder });
      gl.pushText(pTxt, px + 6, py + 12, 8.2, FONT_MONO_BOLD, cBadge, { letterSpacing: 0.7 });
    }

    // Helper: compute focus/selection alpha multiplier for any item
    const itemAlpha = (it) => {
      if (it.leg) return 1.0;
      let a = 1.0;
      if (focusSet) {
        if (it.nid) a = focusSet.has(it.nid) ? 1.0 : 0.22;
        else if (it.ef && it.et) a = (focusSet.has(it.ef) && focusSet.has(it.et)) ? 1.0 : 0.16;
      }
      if (selPathSet) {
        if (it.nid) a *= selPathSet.has(it.nid) ? 1.0 : 0.24;
        else if (it.ef && it.et) {
          const hit = (it.ef === this.selectedId || it.et === this.selectedId);
          a *= hit ? 1.0 : 0.16;
        }
      }
      return a;
    };

    // Flush grid & backdrop chrome before rendering exact painter-ordered SVG display list!
    gl.flush();

    // -----------------------------------------------------------------------
    // 3. Render Compiled Authentic Archify v3.0.1 SVG Display List (Exact Painter Z-Order!)
    //    Flushes cleanly across box <-> path transitions so c-mask pills, activation bars,
    //    and phase-header masks ALWAYS occlude earlier edge lines/lifelines cleanly!
    // -----------------------------------------------------------------------
    const drawnSrcBadges = new Set();
    for (const it of spec.items) {
      const aMul = itemAlpha(it);
      const st = resolveArchifyClassStyle(it.cls, theme, preset, aMul);

      if (it.t === 'rect') {
        if (gl.vecVerts > 0 || gl.glyphLen > 0) gl.flush();
        const rx = sx(it.x), ry = sy(it.y), rw = it.w * baseScale, rh = it.h * baseScale;
        const rad = (it.rx || 0) * baseScale;
        if (it.cls === 'c-mask') {
          gl.pushBox(rx, ry, rw, rh, [cMask[0], cMask[1], cMask[2], 0.99], { radius: rad });
          continue;
        }
        if (it.sigil) {
          const sc = st.stroke;
          if (it.sfill) gl.pushBox(rx, ry, rw, rh, sc, { radius: rad });
          else gl.pushBox(rx, ry, rw, rh, [0, 0, 0, 0], { radius: rad, borderW: Math.max(0.9, 1.2 * baseScale), border: [sc[0], sc[1], sc[2], sc[3] * 0.85] });
          continue;
        }
        const isDashed = !!(it.dash || st.dash);
        const isSelNode = !!(it.nid && this.selectedId === it.nid && !it.frame && rw >= 40 * baseScale);
        // Sequence activation bars (tall narrow non-frame semantic rects): mask dotted lifeline cleanly underneath!
        const isActivationBar = (!it.frame && !it.leg && it.w <= 16 && it.h >= 24 && it.cls.startsWith('c-'));
        if (isActivationBar) {
          gl.pushBox(rx, ry, rw, rh, [cMask[0], cMask[1], cMask[2], 0.99], { radius: rad });
          gl.flush();
        }
        if (isDashed) {
          if (st.fill[3] > 0.005) gl.pushBox(rx, ry, rw, rh, st.fill, { radius: rad });
          if (st.stroke[3] > 0.005) {
            const dp = (it.dash || st.dash).map((d) => Math.max(2.0, d * baseScale));
            gl.pushDashedRoundedRect(rx, ry, rw, rh, rad, Math.max(0.95, (it.sw || 1.0) * baseScale), st.stroke, dp);
          }
        } else {
          const bw = st.stroke[3] > 0.005 ? Math.max(1.0, (it.sw || 1.4) * baseScale * (isSelNode ? 1.5 : 1.0)) : 0;
          gl.pushBox(rx, ry, rw, rh, st.fill, {
            radius: rad,
            borderW: bw,
            border: st.stroke,
            glow: isSelNode ? 12 : ((!isLight && it.nid && rw >= 60 * baseScale) ? 4 : 0),
          });
        }
        // Emit Archify top-right SRC N citation badge pill on each node card
        if (it.nid && !it.frame && !drawnSrcBadges.has(it.nid) && rw >= 64 * baseScale && rh >= 32 * baseScale) {
          const nd = this.nodeMap.get(it.nid);
          if (nd && nd.sources && nd.sources.length > 0) {
            drawnSrcBadges.add(it.nid);
            const sTxt = `SRC ${nd.sources.length}`;
            const sFs = Math.max(6.2, Math.min(8.4, 7.6 * baseScale));
            const sW = gl.fontBank.measureWidth(sTxt, FONT_MONO_BOLD, sFs) + 8 * baseScale;
            const sH = Math.max(11, 14 * baseScale);
            const sX = rx + rw - sW - 5 * baseScale;
            const sY = ry + 4.5 * baseScale;
            gl.pushBox(sX, sY, sW, sH, [cSrcBg[0], cSrcBg[1], cSrcBg[2], cSrcBg[3] * aMul], {
              radius: Math.max(2, 3 * baseScale),
              borderW: 0.9,
              border: [cSrcStroke[0], cSrcStroke[1], cSrcStroke[2], 0.72 * aMul],
            });
            gl.pushText(sTxt, sX + 4 * baseScale, sY + sH * 0.74, sFs, FONT_MONO_BOLD, [cSrcText[0], cSrcText[1], cSrcText[2], aMul]);
          }
        }
      } else if (it.t === 'circle') {
        if (gl.vecVerts > 0 || gl.glyphLen > 0) gl.flush();
        const cx = sx(it.cx), cy = sy(it.cy), r = Math.max(1.2, it.r * baseScale);
        if (it.fillVar) {
          gl.pushCircle(cx, cy, r, resolveStyleVar(it.fillVar, theme, aMul));
        } else if (it.sigil) {
          const col = [st.stroke[0], st.stroke[1], st.stroke[2], st.stroke[3] * 0.85];
          if (it.sfill) gl.pushCircle(cx, cy, Math.max(1.0, r), col);
          else gl.pushCircle(cx, cy, r, [0, 0, 0, 0], { borderW: Math.max(0.9, 1.15 * baseScale), border: col });
        } else {
          gl.pushCircle(cx, cy, r, st.fill[3] > 0.01 ? st.fill : st.stroke, {
            borderW: st.stroke[3] > 0.01 ? Math.max(0.9, (it.sw || 1.2) * baseScale) : 0,
            border: st.stroke,
          });
        }
      } else if (it.t === 'path') {
        if (gl.boxLen > 0 || gl.glyphLen > 0) gl.flush();
        const pts = it.pts.map((p) => [sx(p[0]), sy(p[1])]);
        if (it.underlay) {
          gl.pushPolyline2D(pts, Math.max(3.0, (it.sw || 5.5) * baseScale), [cMask[0], cMask[1], cMask[2], 0.98], false, false);
          continue;
        }
        const strokeCol = it.strokeVar
          ? resolveStyleVar(it.strokeVar, theme, aMul)
          : [st.stroke[0], st.stroke[1], st.stroke[2], st.stroke[3] * (it.sigil ? 0.85 : 1.0)];
        const fillCol = it.fillVar
          ? resolveStyleVar(it.fillVar, theme, aMul)
          : (it.nofill ? [0, 0, 0, 0] : (it.sfill ? strokeCol : st.fill));

        if (fillCol[3] > 0.01 && pts.length >= 3) {
          gl.pushPolyFill2D(pts, fillCol);
        }
        if (strokeCol[3] > 0.01 && pts.length >= 2) {
          const isSelEdge = !!(this.selectedId && (it.ef === this.selectedId || it.et === this.selectedId));
          const lw = Math.max(it.sigil ? 0.9 : 1.1, (it.sw || 1.5) * baseScale * (isSelEdge ? 1.35 : 1.0));
          const dpRaw = it.dash || st.dash;
          const dp = dpRaw ? dpRaw.map((d) => Math.max(2.0, d * baseScale)) : false;
          let drawPts = pts;
          if (it.arrow && pts.length >= 2) {
            const last = pts[pts.length - 1];
            const prev = pts[pts.length - 2];
            const L = Math.hypot(last[0] - prev[0], last[1] - prev[1]);
            const trim = Math.min(L * 0.4, Math.max(4.0, 6.0 * baseScale));
            if (L > trim + 1) {
              drawPts = pts.slice(0, -1).concat([[last[0] - ((last[0] - prev[0]) / L) * trim, last[1] - ((last[1] - prev[1]) / L) * trim]]);
            }
          }
          gl.pushPolyline2D(drawPts, lw, strokeCol, !!it.closed, dp);
        }
        if (it.arrow) {
          const aCol = resolveArchifyClassStyle(`m-${it.arrow}`, theme, preset, aMul).fill;
          drawArrowhead(gl, pts, aCol, baseScale);
        }
      } else if (it.t === 'text') {
        const col = st.fill[3] > 0.01 ? st.fill : cText;
        let fsz = Math.max(6.2, (it.fs || 10) * baseScale);
        // Legend labels use proportional sans just like genuine Archify!
        const isMono = !it.leg && (it.cls === 't-muted' || it.cls === 't-dim' || it.cls.startsWith('t-edge-') || (it.fs <= 9 && !it.bold));
        const fid = isMono ? (it.bold ? FONT_MONO_BOLD : FONT_MONO) : (it.bold ? FONT_SANS_BOLD : FONT_SANS);
        if (it.vert) {
          const laneFs = Math.max(7.2, 8.8 * baseScale);
          const lbl = it.text.toUpperCase();
          gl.pushText(lbl, sx(60), sy(it.y - 44), laneFs, FONT_MONO_BOLD, [col[0], col[1], col[2], 0.85], { letterSpacing: 0.7 });
          continue;
        }
        // Gracefully auto-fit node card text inside its card width so sublabels never brush card borders!
        let tw = gl.fontBank.measureWidth(it.text, fid, fsz);
        if (it.nid && !it.leg) {
          const nd = this.nodeMap.get(it.nid);
          if (nd && nd.w >= 60) {
            const maxW = (nd.w - 14) * baseScale;
            if (tw > maxW && maxW > 20) {
              fsz *= maxW / tw;
              tw = gl.fontBank.measureWidth(it.text, fid, fsz);
            }
          }
        }
        let tx = sx(it.x);
        let ty = sy(it.y);
        if (it.anchor === 'middle') tx -= tw * 0.5;
        else if (it.anchor === 'end') tx -= tw;
        gl.pushText(it.text, tx, ty, fsz, fid, col);

        // Render authentic Archify Legend count badge strictly AFTER actual measured label width (0 overlap!)
        if (it.lcnt) {
          const lx = tx + tw + 4.5 * baseScale;
          const bh = Math.max(10.5, 13 * baseScale);
          const bw = Math.max(11.5, 13.5 * baseScale);
          const ly = ty - bh * 0.78;
          gl.pushBox(lx, ly, bw, bh, cToolbarBg, { radius: 2.5, borderW: 0.8, border: cPanelBorder });
          const cfs = Math.max(6.2, 7.8 * baseScale);
          const cTxt = String(it.lcnt);
          const cw = gl.fontBank.measureWidth(cTxt, FONT_MONO, cfs);
          gl.pushText(cTxt, lx + (bw - cw) * 0.5, ty - 0.6 * baseScale, cfs, FONT_MONO, cMuted);
        }
      }
    }
    gl.flush();

    // -----------------------------------------------------------------------
    // 4. Live Archify Trace Motion Pulses (following EXACT orthogonal SVG routes!)
    // -----------------------------------------------------------------------
    if (this.liveMotion) {
      for (let ei = 0; ei < this.edges.length; ei++) {
        const e = this.edges[ei];
        if (focusSet && !(focusSet.has(e.from) && focusSet.has(e.to))) continue;
        if (selPathSet && !(e.from === this.selectedId || e.to === this.selectedId)) continue;
        const pts = e.pts.map((p) => [sx(p[0]), sy(p[1])]);
        const frac = (timeSec * 0.34 + ei * 0.19) % 1.0;
        const pt = samplePolylinePoint(pts, frac);
        const pCol = resolveArchifyClassStyle(e.cls, theme, preset, 0.95).stroke;
        gl.pushCircle(pt[0], pt[1], Math.max(2.2, 3.0 * baseScale), pCol, { glow: 8 });
      }
    }

    // Register node click hitboxes & hover inspection
    for (const nd of this.nodes) {
      const nx = sx(nd.x), ny = sy(nd.y), nw = nd.w * baseScale, nh = nd.h * baseScale;
      if (registerHit && nx + nw > cardX && nx < cardX + cardW && ny + nh > cardY && ny < cardY + cardH) {
        const ix0 = Math.max(cardX, nx), iy0 = Math.max(cardY, ny);
        const ix1 = Math.min(cardX + cardW, nx + nw), iy1 = Math.min(cardY + cardH, ny + nh);
        if (ix1 > ix0 + 4 && iy1 > iy0 + 4) {
          registerHit({
            id: `arch-node-${spec.id}-${nd.id}`,
            x: ix0, y: iy0, w: ix1 - ix0, h: iy1 - iy0,
            cursor: 'pointer',
            onClick: () => { this.selectedId = (this.selectedId === nd.id) ? null : nd.id; },
          });
        }
      }
    }

    // -----------------------------------------------------------------------
    // 5. Authentic Archify Bottom-Right Floating HUD Pill (PATH | - 100% + | FIT)
    // -----------------------------------------------------------------------
    const hudH = 26;
    const hudW = isCompact ? 142 : 200;
    const hudX = cardX + cardW - hudW - 12;
    const hudY = cardY + cardH - hudH - 10;
    gl.pushBox(hudX, hudY, hudW, hudH, cToolbarBg, {
      radius: 8, borderW: 1, border: cToolbarBorder, glow: isLight ? 0 : 6,
    });
    let hx = hudX + 6;
    if (!isCompact) {
      const pathW = 46;
      const pAct = this.pathMode;
      gl.pushBox(hx, hudY + 3, pathW, hudH - 6, pAct ? [cBadge[0], cBadge[1], cBadge[2], 0.16] : [0, 0, 0, 0], {
        radius: 5, borderW: pAct ? 1 : 0, border: [cBadge[0], cBadge[1], cBadge[2], 0.5],
      });
      gl.pushText('PATH', hx + 9, hudY + 16.5, 8.8, FONT_MONO_BOLD, pAct ? cBadge : cMuted);
      if (registerHit) {
        registerHit({
          id: `arch-path-${spec.id}`, x: hx, y: hudY + 2, w: pathW, h: hudH - 4, cursor: 'pointer',
          onClick: () => { this.pathMode = !this.pathMode; },
        });
      }
      hx += pathW + 6;
      gl.pushBox(hx, hudY + 6, 1, hudH - 12, cToolbarBorder);
      hx += 7;
    }
    // Zoom -
    gl.pushText('−', hx + 5, hudY + 17, 11.5, FONT_MONO_BOLD, cToolbarText);
    if (registerHit) {
      registerHit({
        id: `arch-zout-${spec.id}`, x: hx, y: hudY + 2, w: 20, h: hudH - 4, cursor: 'pointer',
        onClick: () => { this.zoom = Math.max(0.55, this.zoom * 0.85); },
      });
    }
    hx += 22;
    // Zoom %
    const pctTxt = `${Math.round(this.zoom * 100)}%`;
    const pctW = gl.fontBank.measureWidth(pctTxt, FONT_MONO_BOLD, 9.2);
    gl.pushText(pctTxt, hx + (40 - pctW) * 0.5, hudY + 16.5, 9.2, FONT_MONO_BOLD, cToolbarText);
    hx += 42;
    // Zoom +
    gl.pushText('+', hx + 5, hudY + 17, 11.5, FONT_MONO_BOLD, cToolbarText);
    if (registerHit) {
      registerHit({
        id: `arch-zin-${spec.id}`, x: hx, y: hudY + 2, w: 20, h: hudH - 4, cursor: 'pointer',
        onClick: () => { this.zoom = Math.min(2.40, this.zoom * 1.18); },
      });
    }
    hx += 24;
    gl.pushBox(hx, hudY + 6, 1, hudH - 12, cToolbarBorder);
    hx += 6;
    // FIT / RESET
    const fitW = 34;
    gl.pushBox(hx, hudY + 3, fitW, hudH - 6, [cBadge[0], cBadge[1], cBadge[2], 0.14], { radius: 5 });
    gl.pushText('FIT', hx + 7, hudY + 16.5, 8.8, FONT_MONO_BOLD, cBadge);
    if (registerHit) {
      registerHit({
        id: `arch-fit-${spec.id}`, x: hx, y: hudY + 2, w: fitW, h: hudH - 4, cursor: 'pointer',
        onClick: () => { this.panX = 0; this.panY = 0; this.zoom = 1.0; this.selectedId = null; },
      });
    }

    gl.popClip(); // End inner diagram card clip

    // -----------------------------------------------------------------------
    // 6. Clipped Footer Inspector / Source Citation Strip (ZERO horizontal overflow!)
    // -----------------------------------------------------------------------
    const footY = cardY + cardH + 6;
    gl.pushBox(cardX, footY, cardW, footerH - 4, cToolbarBg, {
      radius: 5, borderW: 1, border: [cPanelBorder[0], cPanelBorder[1], cPanelBorder[2], 0.72],
    });
    const selNode = this.selectedId ? this.nodeMap.get(this.selectedId) : null;
    let footerTxt = (activeView && activeView.note)
      ? activeView.note
      : `${this.nodes.length} nodes · ${this.edges.length} routed edges · Click any node to trace path & inspect repo source`;
    if (selNode) {
      const srcStr = (selNode.sources || []).map((s) => `${s.path}:${s.line || 1}`).join(' · ');
      footerTxt = `INSPECT [${selNode.label}]  ->  ${srcStr || selNode.sublabel || 'Verified Archify node'}`;
    }
    const maxFootW = cardW - 24;
    let clippedFoot = footerTxt;
    while (clippedFoot.length > 20 && gl.fontBank.measureWidth(clippedFoot, FONT_MONO, 9.6) > maxFootW) {
      clippedFoot = clippedFoot.slice(0, -4) + '…';
    }
    gl.pushText(clippedFoot, cardX + 10, footY + 14.5, 9.6, FONT_MONO, selNode ? cEm : cMuted);

    // -----------------------------------------------------------------------
    // 7. Authentic Archify Bottom Summary Cards (Standalone / Fullscreen View)
    // -----------------------------------------------------------------------
    if (showCards) {
      const cy = footY + footerH + 4;
      const cards = spec.cards.slice(0, 3);
      const cGap = 12;
      const cw = (cardW - cGap * (cards.length - 1)) / cards.length;
      const ch = cardsH - 6;
      const dotColors = {
        cyan: theme.frontendStroke,
        emerald: theme.backendStroke,
        amber: theme.cloudStroke,
        violet: theme.databaseStroke,
        rose: theme.securityStroke,
      };
      cards.forEach((cd, ci) => {
        const cx = cardX + ci * (cw + cGap);
        gl.pushBox(cx, cy, cw, ch, cPanel, { radius: 8, borderW: 1, border: cPanelBorder });
        const dc = parseHexRgba(dotColors[cd.dot] || theme.badgeCol);
        gl.pushCircle(cx + 14, cy + 16, 3.4, dc);
        gl.pushText(cd.title || '', cx + 24, cy + 20, 11.2, FONT_SANS_BOLD, cText);
        (cd.items || []).slice(0, 3).forEach((line, li) => {
          const ly = cy + 39 + li * 18;
          gl.pushCircle(cx + 15, ly - 3.5, 1.6, cDim);
          let tLine = String(line);
          while (tLine.length > 16 && gl.fontBank.measureWidth(tLine, FONT_SANS, 9.8) > cw - 34) {
            tLine = tLine.slice(0, -4) + '…';
          }
          gl.pushText(tLine, cx + 23, ly, 9.8, FONT_SANS, cMuted);
        });
      });
    }

    gl.popClip(); // End outer Archify container clip
  }
}
