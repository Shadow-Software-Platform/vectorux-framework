// Universal Theme Sync & Ctrl+K Command Palette across all VectorUX Docs pages
(() => {
  const rootPrefix = document.documentElement.dataset.rootPrefix || './';
  const savedTheme = (() => {
    try { return localStorage.getItem('vux_docs_theme'); } catch { return null; }
  })();
  if (savedTheme === 'light' || savedTheme === 'dark') {
    document.documentElement.setAttribute('data-theme', savedTheme);
  }

  const themeBtn = document.getElementById('themeBtn');
  function syncThemeLabel() {
    if (!themeBtn) return;
    const isDark = document.documentElement.getAttribute('data-theme') !== 'light';
    themeBtn.textContent = isDark ? 'Porcelain' : 'Obsidian';
  }
  syncThemeLabel();

  if (themeBtn) {
    themeBtn.addEventListener('click', () => {
      const next = document.documentElement.getAttribute('data-theme') === 'light' ? 'dark' : 'light';
      document.documentElement.setAttribute('data-theme', next);
      try { localStorage.setItem('vux_docs_theme', next); } catch {}
      syncThemeLabel();
      window.dispatchEvent(new CustomEvent('vux-theme-change', { detail: { theme: next } }));
    });
  }

  // Search overlay
  const overlay = document.getElementById('searchOverlay');
  const input = document.getElementById('searchInput');
  const list = document.getElementById('searchList');
  const searchBtn = document.getElementById('searchBtn');
  const closeBtn = document.getElementById('closeSearchBtn');

  let indexItems = null;
  let loading = false;

  async function ensureIndex() {
    if (indexItems) return indexItems;
    if (loading) return [];
    loading = true;
    try {
      const resp = await fetch(`${rootPrefix}assets/search-index.json`);
      if (resp.ok) {
        indexItems = await resp.json();
      } else {
        indexItems = [];
      }
    } catch {
      indexItems = [];
    }
    loading = false;
    return indexItems;
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch]));
  }

  async function renderResults(q) {
    if (!list) return;
    const items = await ensureIndex();
    const ql = q.trim().toLowerCase();
    const tokens = ql ? ql.split(/\s+/).filter(Boolean) : [];
    const matched = items.filter((it) => {
      if (!tokens.length) return it.featured;
      const hay = `${it.title} ${it.category} ${it.summary || ''}`.toLowerCase();
      return tokens.every((tok) => hay.includes(tok));
    }).slice(0, 28);

    if (!matched.length) {
      list.innerHTML = `<div class="muted mono" style="padding:14px 4px;font-size:12px;">No matches for "${escapeHtml(q)}". Try: vux-math, Atari, Archify, whitepaper, Studio, Q16, BSP.</div>`;
      return;
    }
    list.innerHTML = matched.map((it) => {
      const href = `${rootPrefix}${it.url}`;
      return `<a class="search-row" href="${escapeHtml(href)}">
        <span><strong>${escapeHtml(it.title)}</strong>${it.summary ? `<br/><span class="muted" style="font-size:12px;">${escapeHtml(it.summary)}</span>` : ''}</span>
        <span class="search-meta c-cyan">${escapeHtml(it.category)}</span>
      </a>`;
    }).join('');
  }

  function openSearch() {
    if (!overlay || !input) return;
    overlay.classList.add('open');
    input.value = '';
    renderResults('');
    setTimeout(() => input.focus(), 30);
  }
  function closeSearch() {
    if (!overlay) return;
    overlay.classList.remove('open');
  }

  if (searchBtn) searchBtn.addEventListener('click', openSearch);
  if (closeBtn) closeBtn.addEventListener('click', closeSearch);
  if (overlay) overlay.addEventListener('click', (e) => { if (e.target === overlay) closeSearch(); });
  if (input) input.addEventListener('input', () => renderResults(input.value));

  window.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      openSearch();
    } else if (e.key === 'Escape') {
      closeSearch();
    }
  });
})();
