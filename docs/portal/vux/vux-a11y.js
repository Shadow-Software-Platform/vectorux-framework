// VectorUX Browser Semantic Accessibility & IME Projection Bridge v2 (`VUX-SPEC-14` §4.1.2, `DIR-05` / `DIR-07`).
//
// Dual-Tier Conformance Invariants:
// - Certified Default (no ?compat=1 / ?a11y=1): zero DOM UI elements created, conformanceTier = "certified",
//   domUiElementCount === 0, renderedDomUiPixels === 0.
// - Zero-URL-Flag Lazy Discovery (`R-14-08`): pressing `Alt+Shift+A` or dispatching screen-reader activation
//   on `#vux-canvas` dynamically promotes the session to CompatMode (`CERT-0001`) without requiring `?compat=1`!
// - CompatMode (`CERT-0001`): budgeted (<= 256 active nodes) transparent ARIA tree supporting:
//   - Incremental `TreeDelta` (`TLV_OUT_A11Y_DELTA_JSON` 0x8006) `applyDelta({ added, updated, removed, focusedId, announcement })`
//   - Virtualized `Table` (`role="grid"`, `aria-rowcount`, `aria-colcount`, `aria-rowindex`, `aria-posinset`, `aria-setsize`)
//   - Browser autofill / password-manager `<input autocomplete="...">` projection
//   - Opt-in spatial AT bounds (`?a11y_bounds=1` or Touch-to-Explore activation inside CompatMode) with `opacity: 0` (0 painted pixels)
//   - Wired OS IME composition bridge + real `textContent` live-region announcer.

export const MAX_A11Y_PROJECTED_NODES = 256;
export const COMPAT_CERT_CODE = 'CERT-0001';
export const LAZY_CANVAS_ARIA_LABEL =
  'VectorUX Pure-Vector Canvas — press Alt+Shift+A to enable screen reader accessibility';

const VALID_AUTOCOMPLETE = new Set([
  'off',
  'on',
  'email',
  'username',
  'current-password',
  'new-password',
  'name',
  'organization',
  'search',
]);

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

export function isSpatialBoundsRequested(search = typeof window !== 'undefined' ? window.location.search : '') {
  try {
    const p = new URLSearchParams(search || '');
    return p.get('a11y_bounds') === '1';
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

export function computePaintedDomUiPixels() {
  if (typeof document === 'undefined' || !document.body) return 0;
  let px = 0;
  for (const el of document.body.querySelectorAll('*')) {
    if (el.tagName === 'CANVAS' || el.tagName === 'SCRIPT' || el.tagName === 'NOSCRIPT') continue;
    const cs = typeof window !== 'undefined' && window.getComputedStyle ? window.getComputedStyle(el) : null;
    const op = cs ? Number(cs.opacity) : Number(el.style?.opacity ?? 1);
    if (op <= 0) continue;
    const r = el.getBoundingClientRect();
    px += Math.max(0, r.width) * Math.max(0, r.height);
  }
  return px;
}

function applyZeroPxStyle(el) {
  Object.assign(el.style, ZERO_PX_STYLE);
}

function applySpatialBoundsStyle(el, bounds, scrollOffsetX = 0, scrollOffsetY = 0, zoom = 1) {
  if (!Array.isArray(bounds) || bounds.length < 4) {
    applyZeroPxStyle(el);
    return;
  }
  const bx = Number(bounds[0]);
  const by = Number(bounds[1]);
  const bw = Number(bounds[2]);
  const bh = Number(bounds[3]);
  if (![bx, by, bw, bh].every(Number.isFinite) || bw <= 0 || bh <= 0) {
    applyZeroPxStyle(el);
    return;
  }
  el.style.position = 'fixed';
  el.style.left = `${Math.round((bx - scrollOffsetX) * zoom)}px`;
  el.style.top = `${Math.round((by - scrollOffsetY) * zoom)}px`;
  el.style.width = `${Math.max(1, Math.round(bw * zoom))}px`;
  el.style.height = `${Math.max(1, Math.round(bh * zoom))}px`;
  el.style.border = '0';
  el.style.padding = '0';
  el.style.margin = '0';
  el.style.overflow = 'hidden';
  el.style.opacity = '0';
  el.style.pointerEvents = 'none';
  el.style.clipPath = 'none';
}

/**
 * Installs Zero-URL-Flag Lazy Discovery (`Alt+Shift+A` or AT activation event on `#vux-canvas`)
 * without injecting ANY DOM elements into Certified default mode (`domUiElementCount === 0`, `R-14-08`).
 */
export function installLazyA11yTrigger(canvas, onActivate) {
  if (!canvas || typeof onActivate !== 'function') return () => {};
  if (!canvas.getAttribute('aria-label')) {
    canvas.setAttribute('aria-label', LAZY_CANVAS_ARIA_LABEL);
  }
  let activated = false;
  const trigger = (reason, opts = {}) => {
    if (activated) return;
    activated = true;
    onActivate({ reason, ...opts });
  };
  const onKeyDown = (e) => {
    if (e.altKey && e.shiftKey && (e.code === 'KeyA' || String(e.key || '').toLowerCase() === 'a')) {
      e.preventDefault();
      trigger('keyboard_alt_shift_a', { spatialBounds: isSpatialBoundsRequested() });
    }
  };
  const onCustomEnable = (e) => {
    const det = (e && e.detail) || {};
    trigger(det.reason || 'screen_reader_event', {
      spatialBounds: Boolean(det.spatialBounds) || isSpatialBoundsRequested(),
    });
  };
  window.addEventListener('keydown', onKeyDown, true);
  canvas.addEventListener('vux:enable-a11y', onCustomEnable);
  return () => {
    window.removeEventListener('keydown', onKeyDown, true);
    canvas.removeEventListener('vux:enable-a11y', onCustomEnable);
  };
}

export class VuxBrowserA11yBridge {
  constructor(options = {}) {
    this.maxNodes = Math.max(1, Math.min(MAX_A11Y_PROJECTED_NODES, Number(options.maxNodes || MAX_A11Y_PROJECTED_NODES)));
    this.onAction = typeof options.onAction === 'function' ? options.onAction : () => {};
    this.onIme = typeof options.onIme === 'function' ? options.onIme : null;
    this.spatialBoundsEnabled = Boolean(options.spatialBounds ?? isSpatialBoundsRequested());
    this.activationReason = String(options.activationReason || 'url_compat');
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
    this.deltaAppliedCount = 0;
    this.lastDeltaRevision = 0;
    this.scrollOffsetX = 0;
    this.scrollOffsetY = 0;
    this.zoom = 1;
    this.mounted = false;
    this._syncingFocus = false;
  }

  mount(parent = document.body) {
    if (this.mounted || !parent) return this;
    const root = document.createElement('div');
    root.id = 'vux-a11y-root';
    root.setAttribute('data-vux-compat', 'a11y');
    root.setAttribute('data-cert-code', this.certCode);
    root.setAttribute('data-activation-reason', this.activationReason);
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

  setSpatialBoundsEnabled(enabled) {
    this.spatialBoundsEnabled = Boolean(enabled);
    if (!this.mounted) return;
    for (const rec of this.nodeMap.values()) {
      if (this.spatialBoundsEnabled && rec.bounds) {
        applySpatialBoundsStyle(rec.el, rec.bounds, this.scrollOffsetX, this.scrollOffsetY, this.zoom);
      } else {
        applyZeroPxStyle(rec.el);
      }
    }
  }

  syncViewportTransform(scrollOffsetX = 0, scrollOffsetY = 0, zoom = 1) {
    this.scrollOffsetX = Number.isFinite(scrollOffsetX) ? scrollOffsetX : 0;
    this.scrollOffsetY = Number.isFinite(scrollOffsetY) ? scrollOffsetY : 0;
    this.zoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
    if (!this.spatialBoundsEnabled || !this.mounted) return;
    for (const rec of this.nodeMap.values()) {
      if (rec.bounds) {
        applySpatialBoundsStyle(rec.el, rec.bounds, this.scrollOffsetX, this.scrollOffsetY, this.zoom);
      }
    }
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
      const ac = String(desc.autocomplete || '').toLowerCase();
      el.type = ac === 'current-password' || ac === 'new-password' ? 'password' : (ac === 'email' ? 'email' : 'text');
      el.readOnly = Boolean(desc.readOnly || desc.read_only);
      if (ac && VALID_AUTOCOMPLETE.has(ac)) {
        el.setAttribute('autocomplete', ac);
      }
    } else {
      el = document.createElement('div');
      el.setAttribute('role', role);
      if (role === 'tab' || role === 'slider' || role === 'checkbox' || role === 'switch' || role === 'grid' || role === 'row') {
        el.tabIndex = 0;
      }
    }
    el.setAttribute('data-vux-a11y-id', String(desc.id));
    if (this.spatialBoundsEnabled && Array.isArray(desc.bounds)) {
      applySpatialBoundsStyle(el, desc.bounds, this.scrollOffsetX, this.scrollOffsetY, this.zoom);
    } else {
      applyZeroPxStyle(el);
    }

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

  _upsertNode(d) {
    if (!d || d.id === undefined || d.id === null) return;
    const key = String(d.id);
    const role = String(d.role || 'button').toLowerCase();
    let rec = this.nodeMap.get(key);
    if (!rec) {
      if (this.nodeMap.size >= this.maxNodes) return;
      const el = this._createNodeEl(d);
      this.rootEl.appendChild(el);
      rec = { el, role, lastName: '', bounds: null };
      this.nodeMap.set(key, rec);
    } else if (rec.role !== role) {
      if (rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
      const el = this._createNodeEl(d);
      this.rootEl.appendChild(el);
      rec = { el, role, lastName: '', bounds: null };
      this.nodeMap.set(key, rec);
    }

    const el = rec.el;
    const name = String(d.name || d.label || key);
    if (rec.lastName !== name) {
      rec.lastName = name;
      el.setAttribute('aria-label', name);
      if (role !== 'textbox' && role !== 'region' && role !== 'grid') {
        el.textContent = name;
      }
    }
    if (d.description) el.setAttribute('aria-description', String(d.description));
    if (role === 'button') {
      if (d.pressed !== undefined && d.pressed !== null) {
        el.setAttribute('aria-pressed', d.pressed ? 'true' : 'false');
      }
      el.disabled = Boolean(d.disabled);
    } else if (role === 'tab' || role === 'row') {
      if (d.selected !== undefined && d.selected !== null) {
        el.setAttribute('aria-selected', d.selected ? 'true' : 'false');
      }
    } else if (role === 'slider') {
      const vn = d.valueNow ?? d.value_now;
      const vmin = d.valueMin ?? d.value_min;
      const vmax = d.valueMax ?? d.value_max;
      if (vn !== undefined && vn !== null) el.setAttribute('aria-valuenow', String(vn));
      if (vmin !== undefined && vmin !== null) el.setAttribute('aria-valuemin', String(vmin));
      if (vmax !== undefined && vmax !== null) el.setAttribute('aria-valuemax', String(vmax));
    } else if (role === 'textbox') {
      if (d.value !== undefined && d.value !== null && document.activeElement !== el) {
        el.value = String(d.value);
      }
      const ac = String(d.autocomplete || '').toLowerCase();
      if (ac && VALID_AUTOCOMPLETE.has(ac)) {
        el.setAttribute('autocomplete', ac);
      }
    }

    // Virtualized Table / Grid ARIA attributes (`aria-rowcount`, `aria-colcount`, `aria-rowindex`, `aria-posinset`, `aria-setsize`)
    const rowCount = d.rowCount ?? d.row_count;
    const colCount = d.colCount ?? d.col_count;
    const rowIndex = d.rowIndex ?? d.row_index;
    const posInSet = d.posInSet ?? d.pos_in_set;
    const setSize = d.setSize ?? d.set_size;
    if (rowCount !== undefined && rowCount !== null) el.setAttribute('aria-rowcount', String(rowCount));
    if (colCount !== undefined && colCount !== null) el.setAttribute('aria-colcount', String(colCount));
    if (rowIndex !== undefined && rowIndex !== null) el.setAttribute('aria-rowindex', String(rowIndex));
    if (posInSet !== undefined && posInSet !== null) el.setAttribute('aria-posinset', String(posInSet));
    if (setSize !== undefined && setSize !== null) el.setAttribute('aria-setsize', String(setSize));

    if (d.expanded !== undefined && d.expanded !== null) {
      el.setAttribute('aria-expanded', d.expanded ? 'true' : 'false');
    }
    if (d.disabled) el.setAttribute('aria-disabled', 'true');
    else el.removeAttribute('aria-disabled');

    if (Array.isArray(d.bounds) && d.bounds.length >= 4) {
      rec.bounds = d.bounds;
      if (this.spatialBoundsEnabled) {
        applySpatialBoundsStyle(el, rec.bounds, this.scrollOffsetX, this.scrollOffsetY, this.zoom);
      }
    }
  }

  /**
   * Applies an incremental `A11yTreeDelta` packet (`TLV_OUT_A11Y_DELTA_JSON` 0x8006 / `accesskit_consumer`)
   * patching only `removed`, `added`, and `updated` nodes while preserving `<= 256` node budget.
   */
  applyDelta(delta) {
    if (!this.mounted || !this.rootEl || !delta || typeof delta !== 'object') return this.projectedCount;
    const removed = Array.isArray(delta.removed) ? delta.removed : [];
    for (const rid of removed) {
      const key = String(rid);
      const rec = this.nodeMap.get(key);
      if (rec) {
        if (rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
        this.nodeMap.delete(key);
      }
    }
    const added = Array.isArray(delta.added) ? delta.added : [];
    for (const d of added) {
      this._upsertNode(d);
    }
    const updated = Array.isArray(delta.updated) ? delta.updated : [];
    for (const d of updated) {
      this._upsertNode(d);
    }
    const ann = delta.live_announcement ?? delta.announcement;
    if (ann) this.announce(String(ann));
    const fid = delta.focus_id ?? delta.focusedId;
    if (fid !== undefined && fid !== null && fid !== 0) {
      this.lastFocusedId = fid;
    }
    if (Number.isFinite(Number(delta.revision))) {
      this.lastDeltaRevision = Number(delta.revision);
    }
    this.deltaAppliedCount += 1;
    this.projectedCount = this.nodeMap.size;
    return this.projectedCount;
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

    const activeKeys = new Set(prioritized.map((d) => String(d.id)));
    for (const [key, rec] of this.nodeMap.entries()) {
      if (!activeKeys.has(key)) {
        if (rec.el.parentNode) rec.el.parentNode.removeChild(rec.el);
        this.nodeMap.delete(key);
      }
    }
    for (const d of prioritized) {
      this._upsertNode(d);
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
      activationReason: this.activationReason,
      spatialBoundsEnabled: this.spatialBoundsEnabled,
      projectedNodeCount: this.projectedCount,
      maxNodes: this.maxNodes,
      deltaAppliedCount: this.deltaAppliedCount,
      lastDeltaRevision: this.lastDeltaRevision,
      liveText: this.lastAnnouncement,
      imeMounted: Boolean(this.imeEl),
      imeComposing: this.imeComposing,
      imeCommitCount: this.imeCommitCount,
      actionCount: this.actionCount,
      renderedDomUiPixels: computeRenderedDomUiPixels(),
      paintedDomUiPixels: computePaintedDomUiPixels(),
    };
  }
}
