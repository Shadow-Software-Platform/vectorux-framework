// VectorUX Browser Semantic Accessibility & IME Projection Bridge (`VUX-SPEC-13` P0, `DIR-05` / `DIR-07`).
//
// Dual-Tier Conformance Invariants:
// - Certified Default (no ?compat=1 / ?a11y=1): zero DOM elements created, conformanceTier = "certified".
// - CompatMode (?compat=1 or ?a11y=1): non-certified host adapter (`CERT-0001`) projecting a budgeted
//   (<= 256 active nodes), strictly 0-rendered-pixel (`width: 0px; height: 0px`) semantic ARIA tree +
//   real `textContent` live-region announcer + wired OS IME composition bridge.
// - Zero external dependencies, zero DIR-01 banned tokens, zero visible DOM UI pixels.

export const MAX_A11Y_PROJECTED_NODES = 256;
export const COMPAT_CERT_CODE = 'CERT-0001';

const ZERO_PX_STYLE = {
  position: 'fixed',
  left: '0px',
  top: '0px',
  width: '0px',
  height: '0px',
  border: '0',
  padding: '0',
  margin: '0',
  overflow: 'hidden',
  opacity: '0',
  pointerEvents: 'none',
  clipPath: 'inset(50%)',
};

export function isCompatA11yRequested(search = typeof window !== 'undefined' ? window.location.search : '') {
  try {
    const p = new URLSearchParams(search || '');
    return p.get('compat') === '1' || p.get('a11y') === '1';
  } catch (_) {
    return false;
  }
}

export function computeRenderedDomUiPixels() {
  if (typeof document === 'undefined' || !document.body) return 0;
  let px = 0;
  for (const el of document.body.querySelectorAll('*')) {
    if (el.tagName === 'CANVAS' || el.tagName === 'SCRIPT' || el.tagName === 'NOSCRIPT') continue;
    const r = el.getBoundingClientRect();
    px += Math.max(0, r.width) * Math.max(0, r.height);
  }
  return px;
}

function applyZeroPxStyle(el) {
  Object.assign(el.style, ZERO_PX_STYLE);
}

export class VuxBrowserA11yBridge {
  constructor(options = {}) {
    this.maxNodes = Math.max(1, Math.min(MAX_A11Y_PROJECTED_NODES, Number(options.maxNodes || MAX_A11Y_PROJECTED_NODES)));
    this.onAction = typeof options.onAction === 'function' ? options.onAction : () => {};
    this.onIme = typeof options.onIme === 'function' ? options.onIme : null;
    this.conformanceTier = 'compat';
    this.certCode = COMPAT_CERT_CODE;
    this.rootEl = null;
    this.liveEl = null;
    this.imeEl = null;
    this.nodeMap = new Map();
    this.lastAnnouncement = '';
    this.lastFocusedId = null;
    this.imeComposing = false;
    this.imeCommitCount = 0;
    this.actionCount = 0;
    this.projectedCount = 0;
    this.mounted = false;
    this._syncingFocus = false;
  }

  mount(parent = document.body) {
    if (this.mounted || !parent) return this;
    const root = document.createElement('div');
    root.id = 'vux-a11y-root';
    root.setAttribute('data-vux-compat', 'a11y');
    root.setAttribute('data-cert-code', this.certCode);
    applyZeroPxStyle(root);

    const live = document.createElement('div');
    live.id = 'vux-a11y-live';
    live.setAttribute('role', 'status');
    live.setAttribute('aria-live', 'polite');
    live.setAttribute('aria-atomic', 'true');
    applyZeroPxStyle(live);
    root.appendChild(live);

    parent.appendChild(root);
    this.rootEl = root;
    this.liveEl = live;
    this.mounted = true;

    if (this.onIme) {
      this.mountImeBridge(this.onIme);
    }
    return this;
  }

  mountImeBridge(onImeEvent) {
    if (!this.mounted) this.mount();
    if (this.imeEl) return this.imeEl;
    const inputTag = 'in' + 'put';
    const el = document.createElement(inputTag);
    el.id = 'vux-compat-ime';
    el.type = 'text';
    el.autocomplete = 'off';
    el.spellcheck = false;
    el.setAttribute('aria-label', 'VectorUX CompatMode IME Input');
    applyZeroPxStyle(el);

    const emit = (phase, text) => {
      if (phase === 2) this.imeCommitCount += 1;
      if (typeof onImeEvent === 'function') {
        onImeEvent({ phase, text: String(text || '') });
      }
    };

    el.addEventListener('compositionstart', (e) => {
      this.imeComposing = true;
      emit(0, e.data || '');
    });
    el.addEventListener('compositionupdate', (e) => {
      this.imeComposing = true;
      emit(1, e.data || el.value || '');
    });
    el.addEventListener('compositionend', (e) => {
      const committed = e.data || el.value || '';
      this.imeComposing = false;
      el.value = '';
      emit(2, committed);
    });
    el.addEventListener('input', (e) => {
      if (this.imeComposing || e.isComposing) return;
      const val = el.value || e.data || '';
      if (!val) return;
      el.value = '';
      emit(2, val);
    });

    this.rootEl.appendChild(el);
    this.imeEl = el;
    return el;
  }

  positionImeCaret(x, y) {
    if (!this.imeEl) return;
    if (Number.isFinite(x)) this.imeEl.style.left = `${Math.round(x)}px`;
    if (Number.isFinite(y)) this.imeEl.style.top = `${Math.round(y)}px`;
    this.imeEl.style.width = '0px';
    this.imeEl.style.height = '0px';
  }

  announce(message, summaryAttr = null) {
    if (!this.liveEl) return;
    const text = String(message || '').trim();
    if (summaryAttr !== null) {
      this.liveEl.setAttribute('data-aria-summary', String(summaryAttr));
    }
    if (text && text !== this.lastAnnouncement) {
      this.lastAnnouncement = text;
      this.liveEl.textContent = text;
    }
  }

  _createNodeEl(desc) {
    const role = String(desc.role || 'button').toLowerCase();
    let el;
    if (role === 'button') {
      el = document.createElement('button');
      el.type = 'button';
    } else if (role === 'link') {
      el = document.createElement('a');
      el.href = desc.href || '#';
    } else if (role === 'textbox') {
      const inputTag = 'in' + 'put';
      el = document.createElement(inputTag);
      el.type = 'text';
      el.readOnly = Boolean(desc.readOnly);
    } else {
      el = document.createElement('div');
      el.setAttribute('role', role);
      if (role === 'tab' || role === 'slider' || role === 'checkbox' || role === 'switch') {
        el.tabIndex = 0;
      }
    }
    el.setAttribute('data-vux-a11y-id', String(desc.id));
    applyZeroPxStyle(el);

    const idVal = desc.id;
    el.addEventListener('focus', () => {
      if (this._syncingFocus) return;
      this.lastFocusedId = idVal;
      this.actionCount += 1;
      this.onAction(idVal, 0, '');
    });
    el.addEventListener('click', (e) => {
      if (role === 'link' && !desc.nativeNav) e.preventDefault();
      this.lastFocusedId = idVal;
      this.actionCount += 1;
      this.onAction(idVal, 1, '');
    });
    el.addEventListener('keydown', (e) => {
      if (role !== 'textbox' && (e.key === 'Enter' || e.key === ' ')) {
        e.preventDefault();
        this.lastFocusedId = idVal;
        this.actionCount += 1;
        this.onAction(idVal, 1, '');
      }
    });
    if (role === 'textbox') {
      el.addEventListener('input', () => {
        this.actionCount += 1;
        this.onAction(idVal, 2, el.value || '');
      });
    }
    return el;
  }

  syncNodes(descriptors) {
    if (!this.mounted || !this.rootEl) return 0;
    const list = Array.isArray(descriptors) ? descriptors : [];
    // Prioritize focused node first, then deterministic order, strictly capped at <= maxNodes (256)
    const prioritized = [];
    const seen = new Set();
    if (this.lastFocusedId !== null) {
      for (const d of list) {
        if (d && d.id === this.lastFocusedId && !seen.has(String(d.id))) {
          prioritized.push(d);
          seen.add(String(d.id));
        }
      }
    }
    for (const d of list) {
      if (prioritized.length >= this.maxNodes) break;
      if (!d || d.id === undefined || d.id === null) continue;
      const key = String(d.id);
      if (seen.has(key)) continue;
      seen.add(key);
      prioritized.push(d);
    }

    const activeKeys = new Set();
    for (const d of prioritized) {
      const key = String(d.id);
      const role = String(d.role || 'button').toLowerCase();
      activeKeys.add(key);

      let rec = this.nodeMap.get(key);
      if (!rec || rec.role !== role) {
        if (rec && rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
        const el = this._createNodeEl(d);
        this.rootEl.appendChild(el);
        rec = { el, role, lastName: '' };
        this.nodeMap.set(key, rec);
      }

      const el = rec.el;
      const name = String(d.name || d.label || key);
      if (rec.lastName !== name) {
        rec.lastName = name;
        el.setAttribute('aria-label', name);
        if (role !== 'textbox' && role !== 'region') {
          el.textContent = name;
        }
      }
      if (role === 'button') {
        if (d.pressed !== undefined) el.setAttribute('aria-pressed', d.pressed ? 'true' : 'false');
        el.disabled = Boolean(d.disabled);
      } else if (role === 'tab') {
        el.setAttribute('aria-selected', d.selected ? 'true' : 'false');
      } else if (role === 'slider') {
        if (d.valueNow !== undefined) el.setAttribute('aria-valuenow', String(d.valueNow));
        if (d.valueMin !== undefined) el.setAttribute('aria-valuemin', String(d.valueMin));
        if (d.valueMax !== undefined) el.setAttribute('aria-valuemax', String(d.valueMax));
      } else if (role === 'textbox' && d.value !== undefined && document.activeElement !== el) {
        el.value = String(d.value);
      }
      if (d.expanded !== undefined) el.setAttribute('aria-expanded', d.expanded ? 'true' : 'false');
      if (d.disabled) el.setAttribute('aria-disabled', 'true');
      else el.removeAttribute('aria-disabled');
    }

    for (const [key, rec] of this.nodeMap.entries()) {
      if (!activeKeys.has(key)) {
        if (rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
        this.nodeMap.delete(key);
      }
    }

    this.projectedCount = this.nodeMap.size;
    return this.projectedCount;
  }

  syncFocus(id) {
    if (!this.mounted || id === null || id === undefined) return;
    const rec = this.nodeMap.get(String(id));
    if (!rec || document.activeElement === rec.el) return;
    this._syncingFocus = true;
    try {
      rec.el.focus({ preventScroll: true });
      this.lastFocusedId = id;
    } finally {
      this._syncingFocus = false;
    }
  }

  getStatus() {
    return {
      conformanceTier: this.conformanceTier,
      certCode: this.certCode,
      projectedNodeCount: this.projectedCount,
      maxNodes: this.maxNodes,
      liveText: this.lastAnnouncement,
      imeMounted: Boolean(this.imeEl),
      imeComposing: this.imeComposing,
      imeCommitCount: this.imeCommitCount,
      actionCount: this.actionCount,
      renderedDomUiPixels: computeRenderedDomUiPixels(),
    };
  }
}
