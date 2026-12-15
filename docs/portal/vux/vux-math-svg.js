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
// 3. Interactive Archify 5-Mode Blueprint Pure-Vector Renderer (Zero <svg>/<iframe> DOM!)
// =========================================================================
const ARCH_TYPE_COLORS = {
  backend:  { fill: [0.06, 0.14, 0.24, 0.94], border: [0.22, 0.74, 0.97, 0.85], tag: [0.22, 0.74, 0.97, 1.0] },
  database: { fill: [0.05, 0.16, 0.15, 0.94], border: [0.20, 0.83, 0.60, 0.85], tag: [0.20, 0.83, 0.60, 1.0] },
  frontend: { fill: [0.16, 0.11, 0.05, 0.94], border: [0.96, 0.62, 0.04, 0.85], tag: [0.96, 0.62, 0.04, 1.0] },
  cloud:    { fill: [0.10, 0.10, 0.24, 0.94], border: [0.65, 0.55, 0.98, 0.85], tag: [0.65, 0.55, 0.98, 1.0] },
  security: { fill: [0.18, 0.07, 0.12, 0.94], border: [0.98, 0.44, 0.52, 0.85], tag: [0.98, 0.44, 0.52, 1.0] },
  external: { fill: [0.08, 0.12, 0.18, 0.94], border: [0.58, 0.64, 0.72, 0.80], tag: [0.75, 0.82, 0.90, 1.0] },
  default:  { fill: [0.07, 0.12, 0.20, 0.94], border: [0.22, 0.74, 0.97, 0.75], tag: [0.22, 0.74, 0.97, 1.0] },
};

const ARCH_LIGHT_COLORS = {
  backend:  { fill: [0.89, 0.96, 1.00, 0.96], border: [0.05, 0.58, 0.82, 0.88], tag: [0.02, 0.45, 0.70, 1.0] },
  database: { fill: [0.88, 0.98, 0.94, 0.96], border: [0.04, 0.62, 0.45, 0.88], tag: [0.02, 0.48, 0.35, 1.0] },
  frontend: { fill: [1.00, 0.96, 0.88, 0.96], border: [0.85, 0.47, 0.04, 0.88], tag: [0.72, 0.36, 0.02, 1.0] },
  cloud:    { fill: [0.94, 0.92, 1.00, 0.96], border: [0.48, 0.36, 0.90, 0.88], tag: [0.38, 0.25, 0.78, 1.0] },
  security: { fill: [1.00, 0.92, 0.94, 0.96], border: [0.88, 0.24, 0.42, 0.88], tag: [0.75, 0.14, 0.32, 1.0] },
  external: { fill: [0.95, 0.96, 0.98, 0.96], border: [0.38, 0.46, 0.56, 0.85], tag: [0.28, 0.36, 0.46, 1.0] },
  default:  { fill: [0.92, 0.97, 1.00, 0.96], border: [0.08, 0.55, 0.82, 0.85], tag: [0.02, 0.45, 0.70, 1.0] },
};

export class ArchifyVectorWidget {
  constructor(blueprintJson = null) {
    this.spec = blueprintJson;
    this.activeViewIdx = 0;
    this.panX = 0;
    this.panY = 0;
    this.zoom = 1.0;
    this.hoveredId = null;
    this.selectedId = null;
    this.paperLight = true; // Exact Archify light-blueprint paper matching prod_architecture.png!
    this.nodes = this._computeNodes();
    this.edges = this._computeEdges();
    this.hitZones = [];
  }

  load(blueprintJson) {
    this.spec = blueprintJson;
    this.activeViewIdx = 0;
    this.panX = 0;
    this.panY = 0;
    this.zoom = 1.0;
    this.nodes = this._computeNodes();
    this.edges = this._computeEdges();
  }

  _computeNodes() {
    const spec = this.spec || {};
    const layout = spec.layout || {};
    const comps = spec.components || spec.nodes || spec.actors || spec.stages || [];
    const ox = (layout.origin && layout.origin[0]) || 60;
    const oy = (layout.origin && layout.origin[1]) || 100;
    const cellW = layout.cellW || 210;
    const cellH = layout.cellH || 84;
    const gapX = layout.gapX || 52;
    const gapY = layout.gapY || 82;
    const cols = layout.cols || Math.max(3, Math.ceil(Math.sqrt(comps.length)));

    return comps.map((c, idx) => {
      const col = c.col !== undefined ? c.col : (idx % cols);
      const row = c.row !== undefined ? c.row : Math.floor(idx / cols);
      const w = (c.size && c.size[0]) || 184;
      const h = (c.size && c.size[1]) || 70;
      const x = c.pos ? c.pos[0] : (c.x !== undefined ? c.x : ox + col * (cellW + gapX));
      const y = c.pos ? c.pos[1] : (c.y !== undefined ? c.y : oy + row * (cellH + gapY));
      return {
        id: c.id || `n${idx}`,
        label: c.label || c.name || c.id || `Node ${idx + 1}`,
        sublabel: c.sublabel || c.role || c.description || '',
        tag: c.tag || c.tier || c.type || '',
        type: c.type || 'default',
        x, y, w, h,
        cx: x + w * 0.5,
        cy: y + h * 0.5,
        sources: c.sources || [],
      };
    });
  }

  _computeEdges() {
    const spec = this.spec || {};
    const raw = spec.connections || spec.edges || spec.flows || spec.messages || spec.transitions || [];
    return raw.map((e, i) => ({
      from: e.from || e.source || e.sender || '',
      to: e.to || e.target || e.receiver || '',
      label: e.label || e.protocol || e.name || '',
      style: e.style || 'solid',
      idx: i,
    }));
  }

  render(gl, x, y, w, h, timeSec, lightMix, registerHit) {
    this.hitZones = [];
    const spec = this.spec || {};
    const meta = spec.meta || {};
    const views = meta.views || [];
    const activeView = views[this.activeViewIdx] || null;
    const focusSet = activeView && Array.isArray(activeView.focus) ? new Set(activeView.focus) : null;

    const isPaper = this.paperLight;
    const bgCol = isPaper ? [0.965, 0.980, 0.996, 0.98] : [0.024, 0.043, 0.086, 0.96];
    const hdrCol = isPaper ? [0.925, 0.955, 0.985, 0.98] : [0.035, 0.062, 0.118, 0.98];
    const ink = isPaper ? [0.06, 0.09, 0.16, 1.0] : [0.95, 0.97, 0.99, 1.0];
    const muted = isPaper ? [0.28, 0.35, 0.45, 1.0] : [0.58, 0.64, 0.72, 1.0];
    const cyan = isPaper ? [0.01, 0.52, 0.78, 1.0] : [0.22, 0.74, 0.97, 1.0];
    const em = isPaper ? [0.02, 0.59, 0.41, 1.0] : [0.20, 0.83, 0.60, 1.0];

    // Outer container
    gl.pushBox(x, y, w, h, bgCol, {
      radius: 4,
      borderW: 1,
      border: [cyan[0], cyan[1], cyan[2], isPaper ? 0.45 : 0.35],
    });

    // Blueprint header toolbar (view switcher + paper mode + zoom reset)
    const barH = 38;
    gl.pushBox(x + 1, y + 1, w - 2, barH, hdrCol, {
      borderW: 1,
      flags: 1,
      border: [0.58, 0.64, 0.72, 0.25],
    });
    const title = meta.title || 'Archify Interactive Blueprint';
    gl.pushText(title, x + 12, y + 23, 12.5, FONT_SANS_BOLD, ink);

    // View tabs on right of header
    let tx = x + w - 12;
    const resetW = 54;
    tx -= resetW;
    gl.pushBox(tx, y + 7, resetW, 24, [cyan[0], cyan[1], cyan[2], 0.12], {
      radius: 3, borderW: 1, border: [cyan[0], cyan[1], cyan[2], 0.45],
    });
    gl.pushText('RESET', tx + 9, y + 22, 10, FONT_MONO_BOLD, cyan);
    if (registerHit) {
      registerHit({ x: tx, y: y + 7, w: resetW, h: 24, cursor: 'pointer', onClick: () => { this.panX = 0; this.panY = 0; this.zoom = 1; } });
    }
    const modeW = 58;
    tx -= modeW + 6;
    gl.pushBox(tx, y + 7, modeW, 24, isPaper ? [0.05, 0.10, 0.18, 0.08] : [0.95, 0.97, 1.0, 0.12], {
      radius: 3, borderW: 1, border: [0.58, 0.64, 0.72, 0.35],
    });
    gl.pushText(isPaper ? 'DARK' : 'PAPER', tx + 11, y + 22, 9.8, FONT_MONO_BOLD, ink);
    if (registerHit) {
      registerHit({ x: tx, y: y + 7, w: modeW, h: 24, cursor: 'pointer', onClick: () => { this.paperLight = !this.paperLight; } });
    }

    for (let vi = views.length - 1; vi >= 0; vi--) {
      const vw = views[vi];
      const lbl = vw.label || `View ${vi + 1}`;
      const bw = Math.max(64, gl.fontBank.measureWidth(lbl, FONT_MONO, 10) + 16);
      tx -= bw + 6;
      if (tx < x + 220) break;
      const isAct = vi === this.activeViewIdx;
      gl.pushBox(tx, y + 7, bw, 24, isAct ? [cyan[0], cyan[1], cyan[2], 0.20] : [0, 0, 0, 0], {
        radius: 3, borderW: 1, border: isAct ? cyan : [0.58, 0.64, 0.72, 0.28],
      });
      gl.pushText(lbl, tx + 8, y + 22, 10, FONT_MONO, isAct ? ink : muted);
      if (registerHit) {
        const idxCopy = vi;
        registerHit({ x: tx, y: y + 7, w: bw, h: 24, cursor: 'pointer', onClick: () => { this.activeViewIdx = idxCopy; } });
      }
    }

    // Blueprint canvas viewport
    const vx = x + 2;
    const vy = y + barH + 2;
    const vw = w - 4;
    const vh = h - barH - 28;
    gl.pushClip(vx, vy, vw, vh);

    // Technical blueprint drafting grid matching prod_architecture.png
    const step = 32 * this.zoom;
    const gridC = isPaper ? [0.08, 0.45, 0.78, 0.11] : [0.22, 0.74, 0.97, 0.08];
    for (let gx = vx + (this.panX % step); gx < vx + vw; gx += step) {
      gl.pushLine2D(gx, vy, gx, vy + vh, 0.8, gridC);
    }
    for (let gy = vy + (this.panY % step); gy < vy + vh; gy += step) {
      gl.pushLine2D(vx, gy, vx + vw, gy, 0.8, gridC);
    }

    // Fit diagram bounds into viewport
    let minX = 1e9, minY = 1e9, maxX = -1e9, maxY = -1e9;
    for (const n of this.nodes) {
      minX = Math.min(minX, n.x);
      minY = Math.min(minY, n.y);
      maxX = Math.max(maxX, n.x + n.w);
      maxY = Math.max(maxY, n.y + n.h);
    }
    if (!this.nodes.length) { minX = 0; minY = 0; maxX = 1000; maxY = 600; }
    const pad = 34;
    const bwSpan = Math.max(100, maxX - minX + pad * 2);
    const bhSpan = Math.max(100, maxY - minY + pad * 2);
    const baseScale = Math.min(vw / bwSpan, vh / bhSpan) * this.zoom;
    const ox = vx + (vw - bwSpan * baseScale) * 0.5 - (minX - pad) * baseScale + this.panX;
    const oy = vy + (vh - bhSpan * baseScale) * 0.5 - (minY - pad) * baseScale + this.panY;

    const nodeMap = new Map();
    for (const n of this.nodes) nodeMap.set(n.id, n);

    // Draw animated trace edges first (0-byte Z-buffer back-to-front)
    for (const e of this.edges) {
      const a = nodeMap.get(e.from);
      const b = nodeMap.get(e.to);
      if (!a || !b) continue;
      const inFocus = !focusSet || (focusSet.has(a.id) && focusSet.has(b.id));
      const ax = ox + a.cx * baseScale;
      const ay = oy + a.cy * baseScale;
      const bx = ox + b.cx * baseScale;
      const by = oy + b.cy * baseScale;
      const alpha = inFocus ? 0.62 : 0.16;
      const edgeC = [cyan[0], cyan[1], cyan[2], alpha];
      gl.pushLine2D(ax, ay, bx, by, inFocus ? 1.5 : 1.0, edgeC);

      // Animated dataflow pulse particle along edge
      if (inFocus) {
        const pt = (timeSec * 0.42 + e.idx * 0.17) % 1.0;
        const px = ax + (bx - ax) * pt;
        const py = ay + (by - ay) * pt;
        gl.pushCircle(px, py, 3.2, em);
      }
    }

    // Draw component cards
    for (const n of this.nodes) {
      const nx = ox + n.x * baseScale;
      const ny = oy + n.y * baseScale;
      const nw = n.w * baseScale;
      const nh = n.h * baseScale;
      const inFocus = !focusSet || focusSet.has(n.id);
      const pal = (isPaper ? ARCH_LIGHT_COLORS : ARCH_TYPE_COLORS)[n.type] || (isPaper ? ARCH_LIGHT_COLORS : ARCH_TYPE_COLORS).default;
      const isSel = this.selectedId === n.id;
      const aMul = inFocus ? 1.0 : 0.30;

      const fill = [pal.fill[0], pal.fill[1], pal.fill[2], pal.fill[3] * aMul];
      const border = [pal.border[0], pal.border[1], pal.border[2], (isSel ? 1.0 : 0.88) * aMul];

      gl.pushBox(nx, ny, nw, nh, fill, {
        radius: Math.max(3, 6 * baseScale),
        borderW: isSel ? 2.0 : 1.2,
        border,
        glow: isSel ? 10 : 0,
      });

      const fsTitle = Math.max(8.5, Math.min(14, 13 * baseScale));
      const fsSub = Math.max(7.2, Math.min(11, 10 * baseScale));
      const fsTag = Math.max(6.8, Math.min(9.5, 9 * baseScale));
      const padX = Math.max(6, 10 * baseScale);

      if (n.tag) {
        gl.pushText(n.tag.toUpperCase(), nx + padX, ny + fsTag + 5 * baseScale, fsTag, FONT_MONO_BOLD, [pal.tag[0], pal.tag[1], pal.tag[2], aMul]);
      }
      gl.pushText(n.label, nx + padX, ny + nh * 0.54, fsTitle, FONT_SANS_BOLD, [ink[0], ink[1], ink[2], aMul]);
      if (n.sublabel) {
        const subClip = n.sublabel.length > 26 ? n.sublabel.slice(0, 25) + '…' : n.sublabel;
        gl.pushText(subClip, nx + padX, ny + nh - 8 * baseScale, fsSub, FONT_MONO, [muted[0], muted[1], muted[2], aMul]);
      }

      if (registerHit && nx + nw > vx && nx < vx + vw && ny + nh > vy && ny < vy + vh) {
        registerHit({
          x: Math.max(vx, nx),
          y: Math.max(vy, ny),
          w: Math.min(vx + vw, nx + nw) - Math.max(vx, nx),
          h: Math.min(vy + vh, ny + nh) - Math.max(vy, ny),
          cursor: 'pointer',
          onClick: () => { this.selectedId = n.id; },
        });
      }
    }

    gl.popClip();

    // Bottom status bar (view note or selected component source citation)
    const fy = y + h - 24;
    gl.pushBox(x + 1, fy, w - 2, 23, hdrCol, { borderW: 1, flags: 3, border: [0.58, 0.64, 0.72, 0.22] });
    const selNode = this.selectedId ? nodeMap.get(this.selectedId) : null;
    let footerTxt = (activeView && activeView.note) ? activeView.note : `${this.nodes.length} components · ${this.edges.length} dataflows · Pure-Vector Archify Blueprint`;
    if (selNode && selNode.sources && selNode.sources.length) {
      const s0 = selNode.sources[0];
      footerTxt = `SELECTED: ${selNode.label} -> ${s0.path}:${s0.line || 1} (${s0.label || 'source anchor'})`;
    }
    gl.pushText(footerTxt, x + 12, fy + 15, 10.2, FONT_MONO, selNode ? em : muted);
  }
}
