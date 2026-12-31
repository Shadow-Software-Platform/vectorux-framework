# VUX-SPEC-13 — Gap Closure, Browser A11y/SEO Parity, Tier-1 Motion/Enterprise Ergonomics & High-Entity/Codegen Architecture

**Status:** Normative Specification (Phase 0 Gate — Pre-Implementation)  
**Version:** `1.0.0` (targeting `VectorUXFramework v0.3.0 -> v0.4.0`)  
**Author:** Raul Astudillo Markoch  
**Governance Basis:** Number One Arbitration `seq #2771` (`APPROVE_WITH_CONDITIONS`), `DIR-01`..`DIR-07`, `ADR-01`..`ADR-25`, `VUX-SPEC-06`, `VUX-SPEC-08`..`12`

---

## Section 1 — Verified Repository Baseline & Mandatory Governance Invariants

### 1.1 Grounded Pre-Implementation Baseline (`v0.3.0`)

Every target file, symbol, and baseline receipt below was verified directly against the workspace prior to authoring this specification:

| Subsystem | Verified Source Path(s) | Exact Baseline State |
|---|---|---|
| **Workspace Topology** | `Cargo.toml` | `17` workspace member crates + `3` excluded target shims (`vux-thumb-harness`, `vux-wasm-shim`, `vux-studio-compat-wasm`), Rust `2024`, `#![forbid(unsafe_code)]` on all workspace crates (`scripts/audit_workflows.py:251-285`). Root `keywords` has `5` entries: `["vector-graphics", "ui", "gui", "genui", "no-std"]`. |
| **Crate Dependency DAG** | `crates/vux-runtime/Cargo.toml`, `crates/vux-semantic/Cargo.toml`, `crates/vux-studio-core/Cargo.toml` | Acyclic tier order: `Tier 0 (vux-math, vux-font, vux-bsp, vux-html, vux-render, vux-dsl)` -> `Tier 1 (vux-runtime, vux-splat)` -> `Tier 2 (vux-genui, vux-studio-core, vux-platform, vux-cli)` & `Tier 3 (vux-semantic -> vux-runtime; vux-web/vux-viz3d/vux-present3d -> vux-semantic)`. **Critical constraint:** `vux-runtime` MUST NOT depend on `vux-semantic` (would create a Cargo cycle); `vux-runtime` imports kinematics/motion primitives directly from `vux-math`. |
| **Browser A11y & IME** | `crates/vux-wasm-shim/src/workbench_abi.rs:43-58,660-668`, `studio/vux_studio.html:27,173-200,296-303`, `docs/portal/vux/vux-portal.js:18,750-776`, `docs/portal/vux/vux-ide.js:4318-4320`, `proofs/dsl/dsl_ide_e2e.json:10-14` | Native desktop has full `accesskit 0.25` + `accesskit_winit 0.34` covering all `35/35` `UiNodeKind` variants (`crates/vux-runtime/src/a11y.rs:124-166`). Browser surfaces have **zero** interactive DOM ARIA projection: Certified portal/IDE enforce `domUiElementCount === 0`, `domInnerTextLen === 0`, `bodyChildTags ⊆ {CANVAS, SCRIPT}`; `studio/vux_studio.html?compat=1` creates only an unwired `<input type="text">` (`imeEl`, zero `input`/`composition*` listeners) and an empty `<div role="status" aria-live="polite">` (`ariaMirrorEl`) writing raw JSON to `data-aria-summary` instead of `textContent`. |
| **Portal SEO & Governance** | `scripts/build_docs_site.py:178-186,252-298,2624-2690`, `scripts/verify_docs_site.py:199-206,353-360` | `make_vux_shell(...)` emits only `<title>`, `<meta name="description">`, `<meta name="author">`, and an empty `<canvas>`. Zero `<link rel="canonical">`, zero OpenGraph (`og:*`)/Twitter cards, zero JSON-LD (`SoftwareSourceCode`), zero `sitemap.xml`, zero `robots.txt`, and zero `<noscript>` route summaries. `_BodyTagCollector` (`build_docs_site.py:2624-2672`) currently rejects any body tag outside `("canvas", "script")`. |
| **Tier-1 Widgets, Motion & Enterprise** | `crates/vux-runtime/src/scene.rs:580-766,2330-2385,3137-3146`, `icons.rs`, `renderer.rs:1557-1660`, `app.rs`, `crates/vux-math/src/kinematics.rs`, `perceptual.rs` | `35` `UiNodeKind` variants, `36` static stroke icons (`VectorIconName::ALL`). Tier-0 `vux-math` has `SpringParams`/`spring_eval_f64`/`SpringStepperQ30`/`EasingCurve`/`MotionProfile`/`resolve_motion_profile`, but `vux-runtime` has `0` animation imports and emits `VUX-BRIDGE-SPRING` (`scene.rs:3141`). `UiNodeKind::Table` supports virtual scroll, single-col sort, single-row select only (no inline edit, multi-select, column resize, filter, or grid keyboard nav). No `SlideToConfirm`, `PermissionAware`, or `Optimistic<T>`. |
| **GenUI Catalog & Agent Skills** | `crates/vux-genui/src/a2ui.rs:348-520`, `gate.rs`, `mcp_apps.rs:95-115` | `16` `A2uiCatalogKind` variants (`15` base + `SplatView`); omits `Table`, `TreeView`, `Tabs`, `Select`, `Combobox`. `0` first-party `.agents/skills/` files in workspace. |
| **High-Entity Ceilings & Codegen** | `crates/vux-runtime/examples/live_dashboard_1000.rs`, `crates/vux-runtime/src/layout.rs:1295-1395`, `crates/vux-runtime/src/splat_gpu.rs:2478-2488`, `proofs/adr/adr14_gaussian_splat_runtime_codecs.json`, `docs/portal/vux/vux-gl.js:837`, `crates/vux-cli/src/dsl_cmd.rs` | Proven interactive ceilings: `3,005` culled native nodes (`gpu_p95 = 7.62 ms`), `1,000` scroll rows + `10,000` virtual table rows (`< 8.33 ms` median), `1,000` WASM buttons. `100,000` GPU splats proof (`581.062 ms`) times cold `SplatGpuCompositor::new_offscreen()` init + upload + 64×64 readback (no warm steady-state FPS receipt). `TaffyLayoutEngine::compute` walks the full tree and `collect_rects` on scroll/affine-only frames. Browser strictly calls `getContext("webgl2")` (`0` `navigator.gpu`). No 3-way-merge `src-gen/` vs `src/` codegen in `vux-studio-core` / `vux-cli`. |

### 1.2 Mandatory Arbitration Conditions (`seq #2771`, `DIR-01`..`DIR-07`)

Every phase (`P0`–`P3`) MUST preserve all seven standing invariants without exception:

1. **`DIR-01` (Vector Law & Zero-Raster/Zero-OS-Font Invariant):** Zero occurrences of `fillText`, `strokeText`, `measureText`, `drawImage`, `putImageData`, `tailwindcss`, or `<text` (including `<textarea`!) across `studio/*.html`, `docs/portal/vux/*.js`, and generated `_site/` HTML/JS (`scripts/audit_workflows.py:42-50`, `scripts/build_docs_site.py:184-186`). Zero `BANNED_PORTAL_TERMS` (`scripts/build_docs_site.py:178-182`).
2. **`DIR-02` (Strict Ring-0 Isolation & Zero-Unsafe):** All `6` Tier-0 kernel crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-dsl`) and `vux-splat` retain `0` external runtime crates (`scripts/audit_workflows.py:210-250`); all `17` workspace crates retain `#![forbid(unsafe_code)]` with `0` `\bunsafe\b` tokens; `crates/vux-wasm-shim` retains `#![deny(unsafe_code)]`, `0` `unsafe {}` blocks, and `WebAssembly.Module.imports(mod).length === 0`.
3. **`DIR-03` (Bare-Metal Cortex-M0+ Isolation):** `thumbv6m-none-eabi` ELF audit (`proofs/cross_isa/thumbv6m_elf_audit.json`) MUST remain `15/15` PASS with `q16_class1a_core <= 32,768 B` Flash (baseline `25,895 B`), `0` `__aeabi_d*`/`f*`, and `0` heap alloc symbols. Zero `P0`–`P3` runtime/platform/codegen additions may touch `vux-thumb-harness` or inflate Tier-0 `no_std` Q16 symbols.
4. **`DIR-04` (Empirical Burden of Proof):** Every phase produces deterministic machine-readable JSON receipts in `proofs/`, verified by automated unit/integration/Playwright E2E tests and sealed into `proofs/ledger_manifest.json`. Zero simulated numbers, zero unmeasured FPS claims, zero mock-only passes.
5. **`DIR-05` & `DIR-07` (Zero Visible DOM UI + Dual-Tier Conformance):**
   - **Certified Mode (default):** `domUiElementCount === 0`, `domInnerTextLen === 0`, `renderedDomUiPixels === 0`, `depthBits === 0`, `stencilBits === 0`, `conformanceTier === "certified"`. Static HTML `<body>` outside `<noscript>` contains strictly `<canvas>` and `<script>` (and optional `<noscript>` crawler fallback with `0` rendered pixels in JS-enabled browsers).
   - **Compat Mode (explicit opt-in `?compat=1` or `?a11y=1`):** Non-certified host adapter (`conformanceTier === "compat"`, diagnostic tag `CERT-0001` matching `vux_math::ConformanceTier::Compat`) authorized exclusively for browser screen-reader ARIA projection (`<= 256` active nodes) and OS IME candidate composition, while strictly enforcing **`renderedDomUiPixels === 0`** (`getBoundingClientRect().width * height === 0` on every non-canvas element), `depthBits === 0`, `stencilBits === 0`, and `0` WASM host imports on Module A.
6. **`DIR-06` (Living Whitepaper Synchronization):** After completing all phases, synchronize and verify `docs/whitepaper/VECTORUX_WHITEPAPER.md` and `proofs/ledger_manifest.json` via `vux whitepaper sync|verify` and `n1 whitepaper sync|verify --json` (`0` drift).
7. **Host Build & Crates.io Constraints:** Set `$env:CARGO_BUILD_JOBS = "8"` on every `cargo` invocation on KAGE. Root `Cargo.toml` `[workspace.package] keywords` MUST contain **at most `5` keywords**, each `<= 20` ASCII characters (`[a-z0-9_-]`); place extended discovery keywords in crate `description`s, `README.md`, and portal JSON-LD/meta tags.

---

## Section 2 — Phase P0: Browser Semantic Accessibility & IME Projection (`DIR-05`/`DIR-07`)

### 2.1 Objective & Defect Eliminated

Eliminate the browser accessibility deficit identified in the internal baseline audit (`studio/vux_studio.html:175-199,296-303`, `docs/portal/vux/vux-portal.js`, `docs/portal/vux/vux-ide.js`) by replacing inert `data-aria-summary` and unwired `imeEl` stubs with a budgeted (`<= 256` active nodes), `0`-rendered-pixel transparent DOM ARIA projection and working OS IME composition bridge across `vux-wasm-shim`, `studio/vux_studio.html`, and the WebGL2 portal/IDE.

### 2.2 Exact File & API Specification

#### 2.2.1 `crates/vux-wasm-shim/src/workbench_abi.rs` (Ring-0 Shim: `#![no_std]`, `0` `unsafe {}`, `0` WASM imports)

1. **Constants & TLV Opcodes (extending existing `0x0001..0x0008` and `0x8001..0x8004`):**
   ```rust
   /// Maximum interactive/landmark ARIA nodes projected in one TLV frame (`P0` budget).
   pub const MAX_A11Y_PROJECTED_NODES: usize = 256;

   // New Inbound TLV Opcodes (Host JS CompatMode -> Module A)
   /// Payload: `[u8 phase (0=start, 1=update, 2=commit, 3=cancel)][utf8_bytes...]`
   pub const TLV_IN_IME_COMPOSITION_UTF8: u16 = 0x0009;
   /// Payload: `[u32 target_hit_id][u8 action (0=focus, 1=activate, 2=set_value)][optional utf8]`
   pub const TLV_IN_A11Y_ACTION: u16 = 0x000A;

   // New Outbound TLV Opcode (Module A -> Host JS CompatMode)
   /// Payload: Compact UTF-8 JSON `{ "focusedId": u32, "announcement": str, "nodes": [ ... <= 256 ] }`
   pub const TLV_OUT_A11Y_TREE_JSON: u16 = 0x8005;
   ```
2. **Retained IME & A11y State (atomic static buffers — zero `unsafe {}`):**
   - `WB_IME_PREEDIT_BUF: [AtomicU8; 256]` + `WB_IME_PREEDIT_LEN: AtomicU32` + `WB_IME_ACTIVE: AtomicU32` + `WB_IME_COMMIT_COUNT: AtomicU32` + `WB_FOCUSED_HIT_ID: AtomicU32` + `WB_A11Y_ACTION_COUNT: AtomicU32`.
   - `TLV_IN_IME_COMPOSITION_UTF8 (0x0009)`:
     - Validates `payload_len >= 1`, `phase <= 3`, and `core::str::from_utf8(&raw[1..])` BEFORE mutating retained state. Invalid UTF-8 or invalid phase returns `WASM_ERR_INVALID_INPUT (-22)`, increments `WB_DROPPED_PACKETS`, emits `TLV_OUT_ERROR`, and leaves `arena_delta == 0 B`.
     - `phase == 0` (`start`): sets `WB_IME_ACTIVE = 1`, stores preedit UTF-8.
     - `phase == 1` (`update`): updates `WB_IME_PREEDIT_BUF` without advancing `WB_CURSOR_COL`.
     - `phase == 2` (`commit`): appends UTF-8 char count to `WB_CURSOR_COL`, clears preedit (`WB_IME_ACTIVE = 0`, `WB_IME_PREEDIT_LEN = 0`), increments `WB_IME_COMMIT_COUNT`, bumps `WB_INCREMENTAL_TICKS` (zero DSL full reparse!).
     - `phase == 3` (`cancel`): clears preedit cleanly (`WB_IME_ACTIVE = 0`, `WB_IME_PREEDIT_LEN = 0`).
   - `TLV_IN_A11Y_ACTION (0x000A)`:
     - Validates `payload_len >= 5`; parses `target_hit_id: u32` and `action: u8`.
     - `action == 0` (`focus`): sets `WB_FOCUSED_HIT_ID = target_hit_id`, bumps `WB_A11Y_ACTION_COUNT`.
     - `action == 1` (`activate`): dispatches exact hit-zone semantics matching pointer-down (`WB_HIT_MODE_BASE..+3` switches `BuilderMode`, `WB_HIT_PANE_BASE..+7` switches `WorkbenchPane`, `WB_HIT_RENDER_BASE` cycles `WB_RENDER_MODE`), sets `WB_FOCUSED_HIT_ID`, bumps `WB_A11Y_ACTION_COUNT` and `WB_INCREMENTAL_TICKS`.
     - `action == 2` (`set_value`): validates UTF-8 payload and inserts text identically to `TLV_IN_TEXT_INSERT_UTF8`.
3. **Outbound `TLV_OUT_A11Y_TREE_JSON (0x8005)` & Enriched `0x8003` in `wasm_wb_step_frame`:**
   - Emits `0x8003` JSON including a human-readable `"announcement"` string (e.g., `"VUX-Studio Engineer mode, Canvas pane, 13 entities, 0 diagnostics"`).
   - Emits `0x8005` JSON containing at most `MAX_A11Y_PROJECTED_NODES` (`256`) entries derived deterministically from `frame.hit_zones` plus landmark entries (`main`, active pane `region`, `textbox` editor), each serialized as:
     ```json
     {"id":1001,"role":"button","name":"Mode: Engineer","pressed":true,"selected":false,"disabled":false,"focused":false,"bounds":[12,8,88,26]}
     ```
   - `WB_STATUS_JSON_BUF` adds `"imeActive"`, `"imeCommitCount"`, `"focusedHitId"`, `"a11yActionCount"`, `"a11yNodeCount"`.

#### 2.2.2 Shared Zero-Pixel Browser AT-Bridge Module: `docs/portal/vux/vux-a11y.js` (and Inlined Adapter in `studio/vux_studio.html`)

- **Serving-Root Boundary:** `docs/portal/vux/vux-a11y.js` is a single reusable ES module (zero external dependencies, `0` `DIR01_BANNED_TOKENS`, `0` `BANNED_PORTAL_TERMS`) imported as `./vux-a11y.js` by `docs/portal/vux/vux-portal.js` and `docs/portal/vux/vux-ide.js` (served at `/vux/vux-a11y.js` in both `vux serve` and `_site/vux/`). Because `studio/verify_unified_workbench_e2e.py` serves `studio/` as its HTTP root (`http://127.0.0.1:<port>/vux_studio.html`), `studio/vux_studio.html` **inlines** the identical budgeted `VuxBrowserA11yBridge` adapter directly (zero cross-root `../docs/portal/vux/` imports, zero HTTP `404`s).
- **Activation Gate & Dual-Tier Metric Separation (`DIR-05` / `DIR-07`):**
  - Instantiated **ONLY** when URL query contains `?compat=1` or `?a11y=1` (`const COMPAT_A11Y = params.get('compat') === '1' || params.get('a11y') === '1'`).
  - **Certified Default (`!COMPAT_A11Y`):** creates **zero** ARIA/IME DOM nodes; strictly enforces `domUiElementCount === 0`, `domInnerTextLen === 0`, `renderedDomUiPixels === 0`; exports `conformanceTier: "certified"`, `certCode: null`.
  - **CompatMode (`COMPAT_A11Y`):** non-certified host adapter exporting `conformanceTier: "compat"`, `certCode: "CERT-0001"`. Strictly enforces **`renderedDomUiPixels === 0`** and **`projectedNodeCount <= 256`**, while `domUiElementCount` (`<= 256 + live/ime`) and live-region/button `textContent` are **intentionally non-empty** so screen readers and Playwright `getByRole()` can announce and operate projected controls.
- **Zero-Rendered-Pixel CSS Invariant (`getRenderedDomUiPixels() === 0`):**
  - Root `<div id="vux-a11y-root" data-vux-compat="a11y" data-cert-code="CERT-0001">` and every projected child carries strictly:
    ```css
    position: fixed; left: 0px; top: 0px; width: 0px; height: 0px;
    border: 0; padding: 0; margin: 0; overflow: hidden; opacity: 0;
    pointer-events: none; clip-path: inset(50%);
    ```
  - Guarantees `el.getBoundingClientRect().width === 0 && el.getBoundingClientRect().height === 0` (so `renderedDomUiPixels === 0` strictly!), while remaining live in Chromium's Accessibility Tree (never `display: none`, never `visibility: hidden`, never `aria-hidden="true"`).
- **Budgeted Reconciliation (`MAX_NODES = 256`):**
  - `export class VuxBrowserA11yBridge`:
    - `syncNodes(descriptors)` — deterministically truncates to `<= 256` active nodes (`prioritized: focused -> topbar/nav -> active pane/viewport interactive hits`), keyed-reconciles semantic tags (`button`, `a`, `input` — NEVER `<textarea` to obey `DIR-01` `<text` banlist — `div[role="tab"|"region"|"heading"|"status"|"slider"]`), updates `aria-label`, `aria-pressed`, `aria-selected`, `aria-expanded`, `aria-valuenow`/`min`/`max`, `aria-disabled`, and `tabIndex = 0`.
    - `announce(message)` — writes real **`liveEl.textContent = message`** (never empty `data-*` attribute!) on `<div id="vux-a11y-live" role="status" aria-live="polite" aria-atomic="true">`, deduplicating identical consecutive announcements so screen readers are not spammed at 60 Hz.
    - `syncFocus(id)` — moves DOM focus to projected node `id` using `el.focus({ preventScroll: true })` when canvas focus changes without feedback loops.
    - **Action Dispatch:** Binds `focus`, `click`, and `keydown` (`Enter` / `Space` -> activate; `Arrow*` -> navigate) on each projected element, invoking `onAction(id, actionKind, value)` back into Module A (`0x000A TLV_IN_A11Y_ACTION`), `vux-portal.js` (`shell.namedZones.get(id)?.onClick(...)`), or `vux-ide.js` (`ide.hits.find((h) => h.id === id)?.onClick(...)`).
    - `mountImeBridge(onImeEvent)` — mounts `0×0 px` `<input type="text" aria-label="VectorUX CompatMode IME Input">` (created via `"in" + "put"` where studio static scan applies) with **all 4 real event listeners** wired:
      - `compositionstart` -> `onImeEvent({ phase: 0, text: e.data || '' })`
      - `compositionupdate` -> `onImeEvent({ phase: 1, text: e.data || '' })`
      - `compositionend` -> `onImeEvent({ phase: 2, text: e.data || '' })` + clears `imeEl.value = ''`
      - `input` (non-composing fallback) -> `onImeEvent({ phase: 2, text: imeEl.value })` + clears `imeEl.value = ''`
    - `positionImeCaret(x, y)` — updates `imeEl.style.left`/`top` from `0x8002 ImeCaretRect` (keeping `width: 0px; height: 0px`).

#### 2.2.3 Integration Points

1. **`studio/vux_studio.html`:**
   - Default (`!COMPAT_MODE`): `domUiElementCount === 0`, `renderedDomUiPixels === 0`, `conformanceTier === "certified"`.
   - `?compat=1` / `?a11y=1`: wires `TLV_OUT_A11Y_TREE_JSON (0x8005)` into budgeted `<= 256`-node `#vux-a11y-root`, writes real `ariaMirrorEl.textContent = announcement` from `0x8003`/`0x8005` (retaining `data-aria-summary` for backward compat), wires `compositionstart`/`compositionupdate`/`compositionend`/`input` on `imeEl` to `pushTlv(0x0009, ...)` + `renderOnce()`, and routes projected DOM `focus`/`click`/`Enter` to `pushTlv(0x000A, ...)` + `renderOnce()`.
   - Exposes `window.__VUX_WORKBENCH__.getA11yStatus()` returning `{ conformanceTier, certCode, projectedNodeCount, liveText, imeCommitCount, renderedDomUiPixels }`.
2. **`docs/portal/vux/vux-portal.js` & `docs/portal/vux/vux-ide.js`:**
   - Import `VuxBrowserA11yBridge` from `./vux-a11y.js`.
   - When `?compat=1` or `?a11y=1`: project topbar nav links, theme toggle, X-Ray toggle/slider, search trigger, and visible `shell.namedZones` (portal) or toolbar presets, editor `textbox`, QuickFix buttons, and preview entities (IDE) into `<= 256` `0`-rendered-pixel ARIA nodes + live-region `textContent` + IME bridge on `/ide/`.
   - Expose `conformanceTier`, `certCode`, `renderedDomUiPixels`, `a11yNodeCount`, `a11yLiveText` in `getStatus()`.

### 2.3 Gherkin Acceptance Criteria (P0)

```gherkin
Feature: P0 Browser Semantic Accessibility & IME Projection (DIR-05 / DIR-07)

  Scenario: Certified default mode preserves zero DOM UI elements
    Given VUX-Studio (/vux_studio.html), Portal (/), and DSL IDE (/ide/) load without ?compat=1 or ?a11y=1
    When initial WebGL2 rendering completes
    Then domUiElementCount equals 0 and renderedDomUiPixels equals 0
    And conformanceTier equals "certified" and depthBits equals 0 and stencilBits equals 0
    And Module A WebAssembly.Module.imports(mod).length equals 0

  Scenario: CompatMode projects budgeted 0-pixel interactive ARIA tree operable via Playwright getByRole
    Given /vux_studio.html?compat=1, /?compat=1, and /ide/?compat=1 are loaded in Playwright Chromium
    When the frame stabilizes
    Then conformanceTier equals "compat" and certCode equals "CERT-0001"
    And renderedDomUiPixels equals 0 and projectedNodeCount is between 1 and 256 (with intentional non-empty AT textContent)
    And page.getByRole("button") locates real named interactive controls
    When keyboard focus moves to a projected mode/pane button and presses Enter
    Then Module A receives TLV_IN_A11Y_ACTION (0x000A) and updates active mode/pane state
    And page.getByRole("status") exposes non-empty textContent describing the new state

  Scenario: CompatMode IME composition round-trip commits multi-byte UTF-8 with 0 B arena leak
    Given /vux_studio.html?compat=1 is loaded
    When compositionstart, compositionupdate("にほん"), and compositionend("日本語") dispatch on the IME bridge input
    Then Module A processes TLV_IN_IME_COMPOSITION_UTF8 (0x0009) with imeCommitCount >= 1
    And fullReparses delta equals 0 and arenaHead leak equals 0 B
    When malformed UTF-8 bytes [0x02, 0xFF, 0xFE] are sent to 0x0009
    Then wasm_wb_push_tlv_frame returns WASM_ERR_INVALID_INPUT (-22) with 0 B arena delta

  Scenario: Budget overflow truncation negative control
    Given a scene emitting 400 candidate hit-zones
    When VuxBrowserA11yBridge.syncNodes runs
    Then projected DOM node count is strictly <= 256 with focused element preserved
```

### 2.4 P0 Verification Commands & Proof Receipts

```powershell
$env:CARGO_BUILD_JOBS = "8"
cargo test --manifest-path crates/vux-wasm-shim/Cargo.toml --features host_parity --release
cargo build --manifest-path crates/vux-wasm-shim/Cargo.toml --target wasm32-unknown-unknown --release
python studio/verify_unified_workbench_e2e.py
python studio/verify_dsl_ide_e2e.py
python scripts/audit_workflows.py
```
- **Receipts:** `proofs/a11y/browser_a11y_ime_e2e.json` (new) + updated `proofs/renders/studio_unified_workbench_e2e.json` + updated `proofs/dsl/dsl_ide_e2e.json`.

---

## Section 3 — Phase P1: Portal SEO/Crawlability & Brand Disambiguation

### 3.1 Objective & Defect Eliminated

Eliminate the portal crawlability blind spot (`scripts/build_docs_site.py:252-298`) and brand/SEO collision surface (`vectorux.com` studio, `JingMatrix/Vector`, `VectoJS`, `Vector UI`, `Vectora`, Eclipse/Vector Informatik `VAF`) while strictly preserving `DIR-01`, `DIR-05` (`0` visible DOM UI in JS-enabled Certified loads), and crates.io `max 5 keywords`.

### 3.2 Exact File & Metadata Specification

#### 3.2.1 Canonical Brand Positioning

- **Canonical Brand Title:** `VUX (VectorUXFramework)`
- **Canonical One-Line Qualifier:** `Rust Zero-DOM Pure-Vector UI, Bare-Metal Embedded & Verified GenUI Engine (0 B Z-Buffer, A2UI v1.0 / AG-UI / MCP Apps, Gaussian Splats)`
- **Explicit Disambiguation Notice (README.md + JSON-LD + Portal Home `<noscript>`):** States succinctly that **VUX (`VectorUXFramework`, `Shadow-Software-Platform/vectorux-framework`)** is an open-source MIT/Apache-2.0 Rust pure-vector UI & GenUI engine and is unrelated to `vectorux.com` (digital design studio), `JingMatrix/Vector` (Android ART hooking framework), `Vector UI` (React shadcn registry), `VectoJS`, `Vectora`, or Eclipse/Vector Informatik `VAF`.

#### 3.2.2 `scripts/build_docs_site.py`

1. **Constants:**
   ```python
   PAGES_BASE_URL = "https://shadow-software-platform.github.io/vectorux-framework"
   BRAND_SITE_NAME = "VUX (VectorUXFramework)"
   ```
2. **Upgraded `make_vux_shell(...)` Signature & Head/Body Emission:**
   - Adds optional `canonical_path: str = ""` (relative path e.g. `""`, `"guide/"`, `"api/vux_runtime/index.html"`) and `noscript_html: str = ""`.
   - Emits in `<head>`:
     - `<link rel="canonical" href="{PAGES_BASE_URL}/{canonical_path}" />`
     - `<meta property="og:type" content="website" />`
     - `<meta property="og:site_name" content="VUX (VectorUXFramework)" />`
     - `<meta property="og:title" content="{title} — VUX (VectorUXFramework) v{VERSION}" />`
     - `<meta property="og:description" content="{description}" />`
     - `<meta property="og:url" content="{PAGES_BASE_URL}/{canonical_path}" />`
     - `<meta name="twitter:card" content="summary" />`
     - `<meta name="twitter:title" content="{title} — VUX (VectorUXFramework)" />`
     - `<meta name="twitter:description" content="{description}" />`
     - `<script type="application/ld+json">{json_ld}</script>` emitting valid Schema.org `SoftwareSourceCode` (on home/reference/api) and `TechArticle` / `WebPage` (on guide/whitepaper/course/diagrams) with `name`, `alternateName: ["VUX", "VectorUXFramework"]`, `codeRepository: REPO_URL`, `programmingLanguage: "Rust"`, `license: "https://spdx.org/licenses/MIT.html"`, `version: VERSION`, `author: {"@type": "Person", "name": "Raul Astudillo Markoch"}`, `keywords: ["VUX", "VectorUXFramework", "zero-DOM UI", "Rust GUI", "GenUI", "A2UI", "AG-UI", "MCP Apps", "Gaussian Splatting", "AccessKit", "no_std", "WebGL2", "ARM Cortex-M0+"]` — all passed through `scrub_text(...)`.
   - Emits inside `<body>` after `<script type="module" ...></script>`:
     - `<noscript><main><h1>{title}</h1><p>{description}</p>{route_links_ul}</main></noscript>` containing strictly safe semantic text tags (`noscript`, `main`, `h1`, `h2`, `p`, `ul`, `li`, `a`, `code`), zero inline `style=`, zero `<img>`/`<svg>`, zero `<script>`, and scrubbed via `scrub_text(...)`.
3. **Crawler Discovery Files (`build_site`):**
   - Generate `_site/sitemap.xml` (valid Sitemaps 0.9 XML enumerating every generated `.html` route under `PAGES_BASE_URL`, excluding 404/non-HTML binary assets).
   - Generate `_site/robots.txt`:
     ```text
     User-agent: *
     Allow: /
     Sitemap: https://shadow-software-platform.github.io/vectorux-framework/sitemap.xml
     ```
4. **Updated `_BodyTagCollector` & `assert_compliance_and_dir01(out_dir)` (`scripts/build_docs_site.py:2624-2690`):**
   - Tracks `noscript_depth: int` (`handle_starttag` increments on `"noscript"`, `handle_endtag` decrements).
   - **Outside `<noscript>`:** strictly permits ONLY `{"canvas", "script", "noscript"}` and requires `"canvas"`.
   - **Inside `<noscript>`:** strictly permits ONLY `{"main", "h1", "h2", "p", "ul", "li", "a", "code"}` and forbids `{"script", "img", "svg", "style", "iframe", "form", "input", "button", "div", "span"}`.
   - Validates every generated HTML file has `<link rel="canonical">`, `og:title`, `twitter:card`, parseable `<script type="application/ld+json">`, non-empty `<noscript>`, AND validates `_site/sitemap.xml` (well-formed XML with `>= 29` route `<loc>` URLs) and `_site/robots.txt` (`Sitemap:` line present).
   - Enriches `_site/ide/index.html` during site packaging (`scripts/build_docs_site.py:2753-2755`, injecting canonical/OG/Twitter/JSON-LD/`<noscript>` summary while leaving local `studio/dsl_ide.html` untouched so `studio/verify_dsl_ide_e2e.py` retains `body_children: ["CANVAS", "SCRIPT"]` and `audit_workflows.py` `BANNED_STUDIO_TOKENS` stays clean).

#### 3.2.3 `scripts/verify_docs_site.py`

- Update `bodyChildTags` check (lines 203 & 357) from `("CANVAS", "SCRIPT")` to `("CANVAS", "SCRIPT", "NOSCRIPT")`.
- Keep **all** existing Certified DOM invariants untouched: `domUiElementCount === 0`, `domInnerTextLen === 0`, `imgTags === 0`, `depthBits === 0`, `stencilBits === 0`.
- Add automated SEO/Crawlability assertions across all desktop routes:
  - `document.querySelector('link[rel="canonical"]')?.href` starts with `https://shadow-software-platform.github.io/vectorux-framework/`.
  - `meta[property="og:title"]`, `meta[property="og:description"]`, `meta[name="twitter:card"]` all non-empty.
  - `JSON.parse(document.querySelector('script[type="application/ld+json"]').textContent)` parses cleanly and contains `"VectorUXFramework"`.
  - `document.querySelector('noscript')?.innerHTML.length >= 60` while `document.querySelector('noscript').getBoundingClientRect().width === 0`.
  - `GET {base}/sitemap.xml` -> HTTP `200`, valid XML containing every tested route URL; `GET {base}/robots.txt` -> HTTP `200` referencing `sitemap.xml`.
- Emit deterministic JSON summary to `proofs/portal/seo_and_brand_audit.json`.

#### 3.2.4 `Cargo.toml`, Crate Descriptions & `README.md`

1. **`Cargo.toml:34` (crates.io `max 5 keywords` strict compliance):**
   ```toml
   keywords = ["vector-ui", "zero-dom", "genui", "gaussian-splatting", "no-std"]
   categories = ["gui", "graphics", "rendering"]
   ```
   - Verified count: `5 <= 5`; max length: `"gaussian-splatting"` = `18 <= 20` chars; all valid crates.io slugs.
2. **Enriched Crate `description` Fields (preserving Ring-0 zero deps):**
   - `crates/vux-runtime/Cargo.toml`: add `VUX (VectorUXFramework)`, `zero-DOM`, `0 B Z-buffer`, `wgpu 30`, `AccessKit`.
   - `crates/vux-genui/Cargo.toml`: add `VUX (VectorUXFramework)`, `A2UI v1.0`, `AG-UI`, `MCP Apps`, `Pre-Render Equation Verification Gate`.
   - `crates/vux-cli/Cargo.toml`, `crates/vux-dsl/Cargo.toml`, `crates/vux-platform/Cargo.toml`: prefix with `VUX (VectorUXFramework)` and disambiguating Rust zero-DOM terms.
3. **`README.md`:**
   - Update H1/subtitle to `VUX (VectorUXFramework)` with explicit **Disambiguation** callout (unrelated to `vectorux.com`, `JingMatrix/Vector`, `Vector UI`, `VectoJS`, `Vectora`, Eclipse/Vector Informatik `VAF`).

### 3.3 Gherkin Acceptance Criteria (P1)

```gherkin
Feature: P1 Portal SEO/Crawlability & Canonical Brand Disambiguation

  Scenario: Cargo.toml enforces crates.io 5-keyword ceiling
    Given root Cargo.toml is parsed via Python tomllib
    Then workspace.package.keywords length is strictly <= 5
    And every keyword matches ^[a-z0-9][a-z0-9_-]{0,19}$

  Scenario: Portal build emits complete SEO/JSON-LD/sitemap/robots while preserving DIR-05 Certified zero-DOM
    Given python scripts/build_docs_site.py --doc-dir target/doc --out _site executes
    Then _site/sitemap.xml and _site/robots.txt exist and pass schema checks
    And every HTML route contains canonical, og:title, og:description, twitter:card, valid JSON-LD SoftwareSourceCode/TechArticle, and scrubbed <noscript> summary
    When python scripts/verify_docs_site.py --site _site runs in Playwright Chromium
    Then every route passes with domUiElementCount === 0, domInnerTextLen === 0, depthBits === 0, stencilBits === 0
    And bodyChildTags is a subset of {CANVAS, SCRIPT, NOSCRIPT} with 0 rendered pixels on <noscript>

  Scenario: Governance negative controls reject illegal tags inside <noscript> or banned terms in JSON-LD
    Given a test HTML shell containing <noscript><img src="x"></noscript> or a BANNED_PORTAL_TERMS entry
    When assert_compliance_and_dir01 executes
    Then the build fails non-zero with an explicit DIR-05 or BANNED TERM diagnostic
```

### 3.4 P1 Verification Commands & Proof Receipts

```powershell
$env:CARGO_BUILD_JOBS = "8"
cargo metadata --no-deps --format-version 1 > $null
python scripts/audit_workflows.py
python scripts/build_docs_site.py --doc-dir target/doc --out _site
python scripts/verify_docs_site.py --site _site --receipt proofs/portal/seo_and_brand_audit.json
```
- **Receipt:** `proofs/portal/seo_and_brand_audit.json` (remember: delete `_site/` before committing per `AGENTS.md`).

---

## Section 4 — Phase P2: Tier-1 Spring Motion, Animated Icons, High-Intent Micro-Interactions, Dense Enterprise/GenUI Primitives & Agent Skill Pack

### 4.1 Acyclic Dependency Contract

Because `crates/vux-semantic/Cargo.toml` depends on `vux-runtime`, **`crates/vux-runtime` MUST NOT depend on `vux-semantic`**. All spring/easing/reduced-motion equations live in Ring-0 `crates/vux-math` (`SpringParams`, `SpringState`, `SpringStepperQ30`, `spring_eval_f64`, `EasingCurve`, `sample_easing`, `MotionProfile`, `resolve_motion_profile`), which `vux-runtime` already imports. `crates/vux-semantic/src/cinematics.rs` adds a one-way bridge (`ChoreographyClock::sync_to_runtime_motion(&self, ctrl: &mut vux_runtime::MotionController)`) preserving the clean DAG.

### 4.2 Exact File & API Specification

#### 4.2.1 Tier-1 Motion Engine & `VUX-BRIDGE-SPRING` Resolution (`crates/vux-runtime/src/motion.rs`, `scene.rs`, `renderer.rs`, `app.rs`, `window.rs`)

1. **New Module `crates/vux-runtime/src/motion.rs` (`#![forbid(unsafe_code)]`, zero new crates):**
   ```rust
   use vux_math::{
       EasingCurve, MotionProfile, Q16, SpringParams, SpringStepperQ30,
       resolve_motion_profile, sample_easing,
   };

   /// Pure 2D affine render transform applied without triggering Taffy layout rebuilds (`P2` + `P3`).
   #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
   pub struct RenderTransform2D {
       pub tx: f32,
       pub ty: f32,
       pub sx: f32,
       pub sy: f32,
       pub opacity: f32,
   }
   // Default: tx=0, ty=0, sx=1, sy=1, opacity=1; finite-clamped before render.

   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
   pub enum AnimProperty {
       TranslateX,
       TranslateY,
       ScaleX,
       ScaleY,
       Opacity,
       IconProgress,
       SlideProgress,
   }

   /// Serde-serializable Tier-1 DTO for persisted spring specs on `UiTree` (since Ring-0
   /// `vux_math::SpringParams` intentionally carries zero external crates / no `serde` derives).
   #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
   pub struct RuntimeSpringSpec {
       pub property: AnimProperty,
       pub omega0: f64,
       pub zeta: f64,
       pub eps_pos: f64,
       pub eps_vel: f64,
       pub target: f64,
   }

   impl RuntimeSpringSpec {
       pub fn to_spring_params(&self) -> SpringParams {
           SpringParams {
               omega0: self.omega0,
               zeta: self.zeta,
               eps_pos: self.eps_pos,
               eps_vel: self.eps_vel,
           }
       }
       pub fn from_spring_params(property: AnimProperty, p: SpringParams, target: f64) -> Self {
           Self { property, omega0: p.omega0, zeta: p.zeta, eps_pos: p.eps_pos, eps_vel: p.eps_vel, target }
       }
   }

   /// Live per-node spring driver backed by Tier-0 `SpringStepperQ30` (exact fixed-point recurrence)
   /// + finite `f64` target tracking, strictly gated by `K-P-4` `MotionProfile`.
   #[derive(Debug, Clone, PartialEq)]
   pub struct NodeSpringDriver {
       pub node_id: UiNodeId,
       pub property: AnimProperty,
       pub params: SpringParams,
       pub stepper: SpringStepperQ30,
       pub current: f64,
       pub velocity: f64,
       pub target: f64,
       pub settled: bool,
   }

   /// Bounded easing transition (`vux_math::EasingCurve`).
   #[derive(Debug, Clone, PartialEq)]
   pub struct NodeEasingTransition {
       pub node_id: UiNodeId,
       pub property: AnimProperty,
       pub from: f64,
       pub to: f64,
       pub duration_s: f64,
       pub elapsed_s: f64,
       pub easing: EasingCurve,
   }

   /// Deterministic Tier-1 motion coordinator honoring `K-P-4` `resolve_motion_profile`.
   pub struct MotionController {
       pub app_profile: MotionProfile,
       pub ua_prefers_reduced: bool,
       pub override_profile: Option<MotionProfile>,
       pub springs: Vec<NodeSpringDriver>,
       pub transitions: Vec<NodeEasingTransition>,
   }

   impl MotionController {
       pub const fn effective_profile(&self) -> MotionProfile;
       pub fn set_spring_target(&mut self, node_id: UiNodeId, prop: AnimProperty, params: SpringParams, current: f64, target: f64, dt_s: f64) -> Result<(), String>;
       pub fn start_transition(&mut self, tr: NodeEasingTransition);
       /// Advances all springs/transitions deterministically by `dt_s`, mutating `UiTree`
       /// affine transforms/icon/slide progress and bumping ONLY `tree.affine_version`!
       /// Under `MotionProfile::Still`: snaps immediately to target in 1 step (`settled == true`).
       /// Under `MotionProfile::Reduce`: enforces critical/overdamping (`zeta >= 1.0`) to eliminate overshoot.
       pub fn step(&mut self, tree: &mut UiTree, dt_s: f64) -> usize;
       pub fn has_active_motion(&self) -> bool;
   }
   ```
2. **DSL Bridge Resolution (`crates/vux-runtime/src/scene.rs:3069,3137-3146`):**
   - `UiTree` gains `#[serde(default)] pub node_transforms: BTreeMap<UiNodeId, RenderTransform2D>` and `#[serde(default)] pub node_spring_specs: BTreeMap<UiNodeId, RuntimeSpringSpec>` (both deriving `Serialize, Deserialize` cleanly without adding `serde` to Ring-0 `vux-math`!).
   - Inside `UiTree::from_dsl_world_with_diagnostics` (`scene.rs:3069,3137-3146`), when an entity carries `vux_render::screen_sor::SpringBinding` (`ent.node.spring`) and `ent.spring_target` (`crates/vux-dsl/src/runtime.rs:86`), convert it into `RuntimeSpringSpec` and validate via `to_spring_params().validate()`. Valid specs register directly in `tree.node_spring_specs` (ready for `MotionController::attach_from_tree`) and do **NOT** emit `VUX-BRIDGE-SPRING`. `VUX-BRIDGE-SPRING` is emitted only if the DSL spring carries invalid/non-finite parameters.
3. **`crates/vux-semantic/src/cinematics.rs` Integration:**
   - Add `ChoreographyClock::sync_to_runtime_motion(&self, ctrl: &mut vux_runtime::MotionController)` propagating `app_profile`, `ua_prefers_reduced`, and `override_profile` so Tier-3 apps share the exact `K-P-4` effective motion profile with Tier-1 widget springs.

#### 4.2.2 Animated Vector Icons & `SlideToConfirm` Widget (`crates/vux-runtime/src/{icons,scene,builder,layout,renderer,a11y,reconcile,harness}.rs`)

1. **Animated Vector Icons (`crates/vux-runtime/src/icons.rs`):**
   - Add:
     ```rust
     #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
     pub enum IconAnimKind {
         #[default]
         None,
         StrokeTrim,
         Pulse,
         Spin,
         MorphTo(VectorIconName),
     }

     #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
     pub struct IconAnimation {
         pub kind: IconAnimKind,
         /// Normalized animation progress in `[0.0, 1.0]`.
         pub progress: f32,
         pub loop_mode: bool,
     }

     /// Analytical arclength sub-path trimmer on `kurbo::BezPath` (0 raster assets, Wireframe-compatible).
     pub fn trim_bezpath(path: &BezPath, start: f64, end: f64) -> BezPath;
     /// Deterministic animated icon path generator (`StrokeTrim`, `Pulse`, `Spin`, `MorphTo`).
     pub fn animated_icon_to_bezpath(icon: VectorIconName, anim: IconAnimation, ox: f64, oy: f64, size: f64, profile: MotionProfile) -> BezPath;
     ```
   - Extend `UiNodeKind::VectorIcon` with `#[serde(default)] anim: IconAnimation` (backward-compatible). Under `MotionProfile::Still`, `animated_icon_to_bezpath` deterministically resolves to static endpoint (`progress = 1.0`).
2. **`UiNodeKind::SlideToConfirm` (36th `UiNodeKind` variant):**
   - In `crates/vux-runtime/src/scene.rs`:
     ```rust
     SlideToConfirm {
         label: String,
         confirm_label: String,
         action_id: String,
         /// Clamped thumb progress in `[0.0, 1.0]`.
         progress: f32,
         /// Activation threshold in `[0.5, 0.99]`, default `0.85`.
         threshold: f32,
         confirmed: bool,
     },
     ```
   - Add `UiEvent::SlideConfirmed { node_id: UiNodeId, action_id: String }` and `UiEvent::SlideProgressChanged { node_id: UiNodeId, progress: f32 }`.
   - Builder helper in `builder.rs` + `prelude`: `pub fn slide_to_confirm(label: impl Into<String>, confirm_label: impl Into<String>, action_id: impl Into<String>) -> Element`.
   - **Geometry & WCAG 2.2:** Minimum height `44.0 px` (`>= 24×24 px` target), thumb handle `>= 36×36 px` inside rail, minimum width `220.0 px`, OKLCH high-contrast track/fill/thumb, full `RenderMode::Wireframe` vector outline rendering.
   - **Interaction & Keyboard Fallback:**
     - Pointer press on thumb captures drag (`active_node`); dragging updates `progress = ((x - track_x0) / track_span).clamp(0.0, 1.0)`.
     - Releasing at `progress >= threshold`: latches `progress = 1.0`, `confirmed = true`, emits `UiEvent::SlideConfirmed`.
     - Releasing at `progress < threshold`: queues `SpringStepperQ30` snap-back to `0.0` (immediate `0.0` under `MotionProfile::Still`).
     - Keyboard fallback (WCAG 2.1.1): when focused, `ArrowRight` advances `progress` by `+0.2` (confirming upon crossing `threshold`), `Enter`/`Space` confirms directly, `Escape`/`ArrowLeft` resets to `0.0`.
   - **AccessKit (`crates/vux-runtime/src/a11y.rs`):** Maps `UiNodeKind::SlideToConfirm` to `Role::Slider` with `Action::Focus`, `Action::Click` (keyboard/AT confirm), `Action::Increment`, `Action::Decrement`, `ak.set_numeric_value(progress as f64 * 100.0)`, `ak.set_min_numeric_value(0.0)`, `ak.set_max_numeric_value(100.0)`, and `ak.set_description("Slide right or press Enter to confirm")`. (Updates exhaustive `a11y.rs` match to `36/36` variants.)

#### 4.2.3 `PermissionAware` (RBAC Layout Invariance) & `Optimistic<T>` (`crates/vux-runtime/src/enterprise.rs`)

1. **New Module `crates/vux-runtime/src/enterprise.rs` (`#![forbid(unsafe_code)]`, zero new crates):**
   ```rust
   /// UI-level authorization state enforcing **RBAC Layout Invariance**:
   /// Permission changes interaction/affordance — NEVER layout geometry (`LayoutRect` delta == 0.0 px).
   #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
   pub enum PermissionPolicy {
       #[default]
       Allowed,
       ReadOnly { reason: String },
       Denied { reason: String },
   }

   impl PermissionPolicy {
       pub const fn allows_mutation(&self) -> bool { matches!(self, Self::Allowed) }
       pub fn denial_reason(&self) -> Option<&str>;
   }

   /// Deterministic local optimistic-update overlay with bounded rollback timeout (`ClockPort`-driven).
   #[derive(Debug, Clone, PartialEq)]
   pub struct OptimisticRollback<T> {
       pub tx_id: u64,
       pub reverted_to: T,
       pub reason: String,
   }

   #[derive(Debug, Clone, PartialEq)]
   pub struct Optimistic<T: Clone + PartialEq> {
       committed: T,
       pending: Option<PendingOptimistic<T>>,
       timeout_ms: u64, // default 5_000 ms
       next_tx_id: u64,
   }

   impl<T: Clone + PartialEq> Optimistic<T> {
       pub fn new(initial: T, timeout_ms: u64) -> Self;
       pub fn display_value(&self) -> &T;
       pub fn committed_value(&self) -> &T;
       pub fn is_pending(&self) -> bool;
       pub fn apply(&mut self, optimistic_next: T, now_ms: u64) -> u64;
       pub fn commit(&mut self, tx_id: u64, authoritative: T) -> bool;
       pub fn rollback(&mut self, tx_id: u64, reason: impl Into<String>) -> Option<OptimisticRollback<T>>;
       /// Deterministic timeout enforcement via `ClockPort` / `VirtualClock`.
       pub fn tick(&mut self, now_ms: u64) -> Option<OptimisticRollback<T>>;
   }
   ```
2. **Wiring onto `UiNode`, `a11y.rs`, `scene.rs`, `renderer.rs`, `builder.rs`:**
   - Add `#[serde(default)] pub permission: PermissionPolicy` to `UiNode`.
   - `Element::permission(self, policy: PermissionPolicy) -> Self` and `Element::permission_aware(self, allowed: bool, reason: impl Into<String>) -> Self`.
   - **Layout Invariance Enforcement:** `node_layout_fingerprint` and `to_taffy_style` MUST NOT branch on `node.permission`! Therefore toggling `Allowed <-> ReadOnly <-> Denied` produces bit-identical `LayoutRect { x, y, w, h }` (`0.0 px` layout shift).
   - **Interaction & A11y Gating:** `UiTree` click/toggle/input/slider/slide-to-confirm/table-edit dispatchers check `node.permission.allows_mutation()`; when denied/read-only, mutations are blocked, `UiEvent::PermissionDenied { node_id, reason }` is emitted, `a11y.rs` sets `ak.set_disabled()` (for `Denied`) or `ak.set_read_only()` (for `ReadOnly`) plus appends `reason` to `ak.set_description(...)`, and `renderer.rs` paints a deterministic muted/lock vector indicator inside existing bounds without altering box geometry.

#### 4.2.4 Enhanced Enterprise `UiNodeKind::Table` (`crates/vux-runtime/src/{scene,layout,renderer,reconcile,harness,a11y}.rs`)

Extend `UiNodeKind::Table` with backward-compatible `#[serde(default)]` fields:
```rust
Table {
    columns: Vec<TableColumn>,
    rows: Vec<Vec<String>>,
    sort_col: Option<usize>,
    sort_asc: bool,
    selected_row: Option<usize>,
    scroll_y: f32,
    row_height: f32,
    // --- VUX-SPEC-13 P2 Enterprise Extensions ---
    #[serde(default)]
    selected_rows: BTreeSet<usize>,
    #[serde(default)]
    focused_cell: Option<(usize, usize)>,
    #[serde(default)]
    editing_cell: Option<(usize, usize)>,
    #[serde(default)]
    edit_buffer: Option<TextBuffer>,
    #[serde(default)]
    col_width_overrides: BTreeMap<usize, f32>,
    #[serde(default)]
    filter_query: String,
    #[serde(default)]
    editable: bool,
}
```
- **Exact Capabilities & Events:**
  1. **Row Filter Predicate (`table_visible_row_indices`):** Deterministic case-insensitive substring filter over row cells; empty `filter_query` returns `0..rows.len()` with zero extra allocation on hot path. All visual/hit/keyboard indices map back to original row index `orig_row` so sorting/filtering never corrupts edits!
  2. **Multi-Row Selection:** Plain click selects single row (`selected_rows = {orig_row}`, `selected_row = Some(orig_row)`); `Ctrl/Cmd+Click` toggles membership; `Shift+Click` selects inclusive visible range; emits `UiEvent::TableSelectionChanged { node_id, rows: Vec<usize> }` alongside `TableRowSelected`.
  3. **Column Width Overrides & Resize:** `StructuredHit::TableColumnResize { col }` hits within `±4 px` of column divider in header; drag calls `UiTree::resize_table_column(node_id, col, new_width.clamp(40.0, 1200.0))` and emits `UiEvent::TableColumnResized { node_id, col, width }`.
  4. **Permission-Aware Inline Cell Editing:** Double-click or `Enter`/`F2` on `focused_cell` when `editable && node.permission.allows_mutation()` opens `editing_cell = Some((orig_row, col))` with `TextBuffer` initialized to current cell string (if `!node.permission.allows_mutation()`, emits `UiEvent::PermissionDenied` with `0` layout shift!). Typing edits `edit_buffer`; `Enter` commits into `rows[orig_row][col]` and emits `UiEvent::TableCellEdited { node_id, row: orig_row, col, old_value, new_value }`; `Escape` cancels cleanly.
  5. **Keyboard Grid Navigation:** When Table is focused and not editing: `ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight` moves `focused_cell` across visible rows & columns (auto-scrolling `scroll_y` to keep active row visible), `Home`/`End` jumps column `0`/`cols-1`, `Space` toggles `selected_rows`, `Enter`/`F2` starts inline edit.
  6. **Reconciliation (`reconcile.rs`):** Preserves `selected_rows`, `focused_cell`, `editing_cell`, `edit_buffer`, `col_width_overrides`, and `filter_query` across `view()` rebuilds by node `key`.

#### 4.2.5 Expand `crates/vux-genui` A2UI Catalog from `16` to `21` Components (`a2ui.rs`, `gate.rs`, `mcp_apps.rs`)

1. **New Variants on `enum A2uiCatalogKind` (`crates/vux-genui/src/a2ui.rs`):**
   - `Table { columns: Vec<A2uiTableColumn>, rows: Vec<Vec<A2uiTextValue>>, rows_path: Option<String>, editable: bool, filter_query: Option<String>, row_height: Option<f32>, height: Option<f32> }` (bounded: `columns.len() <= 32`, `rows.len() <= 4_096`).
   - `TreeView { items: Vec<A2uiTreeItem>, selected: Option<String>, selected_path: Option<String>, height: Option<f32> }` (bounded: `items.len() <= 1_024`).
   - `Tabs { tabs: Vec<A2uiTextValue>, active: usize, active_path: Option<String> }` (bounded: `1 <= tabs.len() <= 32`).
   - `Select { label: A2uiTextValue, options: Vec<String>, selected: Option<usize>, selected_path: Option<String>, placeholder: String }` (bounded: `options.len() <= 256`).
   - `Combobox { label: A2uiTextValue, options: Vec<String>, selected: Option<usize>, query: Option<String>, query_path: Option<String>, placeholder: String }` (bounded: `options.len() <= 256`).
   - Total `A2uiCatalogKind` count: **`21`** (`16` existing + `5` new).
2. **Pre-Render Gate (`crates/vux-genui/src/gate.rs`):**
   - Validates all `5` new variants through `TaffyLayoutEngine` + `audit_ux_equations` + `build_accesskit_tree_update`:
     - Non-empty accessible labels (`WCAG 4.1.2`), finite dimensions, `>= 24×24px` interactive targets, `>= 4.5:1` contrast, `0` sibling overlap, bounded row/option/item caps (rejecting oversized payloads before lowering!).
     - Verifies AccessKit roles: `Role::Table`, `Role::Tree`, `Role::TabList`, `Role::ComboBox`.
3. **JSON Schema Draft 2020-12 (`crates/vux-genui/src/mcp_apps.rs`):**
   - Update `export_a2ui_json_schema()` to emit strict schema branches (`additionalProperties: false`) for all **21** `A2uiCatalogKind` components.

#### 4.2.6 First-Party Agent Skill Pack (`.agents/skills/vux-genui/`)

Author versioned, repo-grounded agent skill files (concise, zero marketing fluff, zero `BANNED_PORTAL_TERMS`):
1. `.agents/skills/vux-genui/SKILL.md` — Master operational protocol for AI agents generating VUX GenUI (`A2UI v1.0`, `AG-UI`, `MCP Apps`) and `vux-runtime` / `vux-dsl` UIs: 21-component catalog selection rules, `GenUiVerificationGate` single-turn repair loop, `K-P-4` reduced-motion contract, and mandatory links to the 3 reference docs below.
2. `.agents/skills/vux-genui/references/rbac-and-optimistic.md` — `PermissionPolicy` RBAC layout invariance (`0.0 px` geometry delta across `Allowed`/`ReadOnly`/`Denied`) and `Optimistic<T>` overlay + deterministic `5,000 ms` `ClockPort` rollback pattern.
3. `.agents/skills/vux-genui/references/numeric-state-space-audit.md` — Headless mathematical verification protocol (`AppTestHarness::audit_ux()`, `GenUiVerificationGate::verify_and_seal`, `vux dsl test` equation VM, AccessKit tree assertions) enabling AI agents to prove layout, contrast, focus, and state transitions numerically without pixels.
4. `.agents/skills/vux-genui/references/anti-patterns-checklist.md` — Pre-ship rejection checklist (no gratuitous card sprawl over dense `Table` rows, no layout-shifting permission hides, no un-gated A2UI commits, no `unsafe`, no raw raster/DOM chrome violations).

### 4.3 Gherkin Acceptance Criteria (P2)

```gherkin
Feature: P2 Tier-1 Motion, Animated Icons, Enterprise Widgets, A2UI-21 & Agent Skill Pack

  Scenario: Tier-1 SpringStepperQ30 motion honors K-P-4 and resolves VUX-BRIDGE-SPRING
    Given a VUX-DSL screen with a valid SpringBinding bridged into vux-runtime UiTree
    Then UiTree::from_dsl_world emits 0 VUX-BRIDGE-SPRING drop diagnostics
    When MotionController steps under MotionProfile::Full via VirtualClock
    Then RenderTransform2D converges deterministically within Lyapunov settle time
    When MotionController steps under MotionProfile::Still
    Then all springs and animated icons snap immediately to terminal target in 1 tick with 0 overshoot

  Scenario: SlideToConfirm requires threshold drag or keyboard confirmation
    Given a SlideToConfirm widget with threshold 0.85
    When pointer drags to 0.50 and releases
    Then SlideConfirmed is NOT emitted and progress snaps back to 0.0
    When pointer drags to 0.90 and releases (or focused keyboard presses Enter)
    Then confirmed becomes true and UiEvent::SlideConfirmed fires once
    And AccessKit exposes Role::Slider with numeric_value == 100.0

  Scenario: PermissionPolicy enforces 0.0 px RBAC layout invariance and Optimistic<T> rolls back deterministically
    Given a dense layout containing PermissionPolicy::Allowed inputs and an editable Table
    When permissions switch to ReadOnly and Denied
    Then every node's ComputedLayout LayoutRect matches Allowed within 0.0 px delta
    And edit attempts emit UiEvent::PermissionDenied without mutating data
    When Optimistic<String>::apply("pending", 1000) is not committed by t = 6000 ms (timeout 5000 ms)
    Then tick(6000) returns OptimisticRollback reverting display_value() to committed_value()

  Scenario: Enterprise Table supports inline edit, multi-select, column resize, filter & grid keys
    Given a 100-row editable Table
    When filter_query is set, user navigates via Arrow keys, resizes column 0, Shift-selects rows, and edits cell (row, col) with Enter
    Then filtered indices map edits to exact original rows, TableCellEdited fires, and reconcile_trees preserves all ephemeral table states

  Scenario: Expanded 21-component A2UI catalog passes Pre-Render Gate & JSON Schema validation
    Given an A2UI surface containing Table, TreeView, Tabs, Select, and Combobox
    When GenUiVerificationGate::verify_and_seal runs
    Then it returns Ok(VerifiedUiSurface) with AccessKit roles Table, Tree, TabList, ComboBox
    And export_a2ui_json_schema() defines exactly 21 component schemas with additionalProperties: false
    And oversized Table (> 4,096 rows) or empty accessible label is deterministically rejected pre-render
```

### 4.4 P2 Verification Commands & Proof Receipts

```powershell
$env:CARGO_BUILD_JOBS = "8"
cargo test -p vux-runtime -p vux-genui -p vux-semantic --release
cargo test --release -p vux-runtime --test vux_spec_10_framework_verification
python scripts/audit_workflows.py
```
- **Receipt:** `proofs/v2/p2_motion_enterprise_genui.json` (plus updated `crates/vux-runtime/tests/` & `crates/vux-genui/tests/` suites).

---

## Section 5 — Phase P3: High-Entity Performance, Affine-vs-Geometry Invalidation, Optional Browser WebGPU Probe & VAF-Style 3-Way-Merge Codegen

### 5.1 Exact File & API Specification

#### 5.1.1 Affine-vs-Geometry Invalidation Split (`crates/vux-runtime/src/{scene,layout,renderer}.rs`)

1. **`UiTree` Dual-Version Tracking (`crates/vux-runtime/src/scene.rs`):**
   - Split monotonic version counters on `UiTree`:
     - `pub geometry_version: u64` — incremented on structural mutations (`add_node`, `remove`, layout style changes, text/size edits, visibility/modal changes).
     - `pub affine_version: u64` — incremented on pure affine/scroll deltas (`set_scroll_offset`, `apply_scroll_2d`, `set_node_transform`, `MotionController::step`).
     - Retain `pub version: u64` (incremented on either) for 100% API compatibility.
   - Add dedicated fast mutators (`UiTree::set_node_transform(id, RenderTransform2D)` and `UiTree::apply_scroll_2d_affine(...)`) that bump ONLY `affine_version` (NOT `geometry_version`).
2. **`TaffyLayoutEngine` Affine Fast-Path (`crates/vux-runtime/src/layout.rs`):**
   - Add `LayoutStats { pub full_taffy_solves: u64, pub affine_fast_paths: u64, pub last_compute_us: u64 }` readable via `TaffyLayoutEngine::stats(&self) -> LayoutStats`.
   - Retain `last_geometry_version: u64`, `last_viewport: (f32, f32)`, `cached_base_rects: BTreeMap<UiNodeId, LayoutRect>`, `cached_scroll_parents: Vec<(UiNodeId, Vec<UiNodeId>)>`, and `cached_computed: Option<ComputedLayout>`.
   - Inside `TaffyLayoutEngine::compute(&mut self, tree, vw, vh)`:
     - **Fast Path:** If `tree.geometry_version == self.last_geometry_version` AND `(vw, vh) == self.last_viewport` AND `tree.open_modal_roots().is_empty()` matches cached modal state:
       - **Zero** `sync_retained_subtree` walk, **zero** `taffy.compute_layout_with_measure` calls!
       - Clone/update `rects` strictly for scrolled subtrees and `node_transforms` (`tx`, `ty`, `sx`, `sy`) in `O(dirty_subtrees + visible_nodes)`, refresh only newly visible Parley `text_layouts` from `shape_cache`, increment `stats.affine_fast_paths += 1`.
     - **Geometry Path:** Otherwise run existing retained Taffy sync (`stats.full_taffy_solves += 1`) and update base cache.
3. **`VelloVectorRenderer` Geometry-Keyed `BezPath` Cache (`crates/vux-runtime/src/renderer.rs`):**
   - Add `path_cache: BTreeMap<GeomPathKey, Arc<BezPath>>` (capped at `MAX_PATH_CACHE = 4096`, deterministic eviction) keyed by `(shape_kind, quantized_w_q4, quantized_h_q4, quantized_radius_q4, icon_key)` so pure affine translations/scrolls reuse cached `BezPath`s via `kurbo::Affine::translate((x + tx, y + ty))` without re-building path geometry.

#### 5.1.2 Deterministic Warm High-Entity Benchmarks (`crates/vux-runtime/examples/`, `crates/vux-cli/src/splat_cmd.rs`)

1. **`crates/vux-runtime/examples/bench_10k_interactive.rs`:**
   - Constructs a realistic dense enterprise UI with `10,000` virtualized editable `Table` rows + `10,000` virtualized scroll items (or `10,000` interactive list entries with live hover/hit-test + scroll + spring affine motion).
   - Runs `5` warmup frames + `60` measured frames mutating scroll offset, affine spring transform, and pointer hit-testing every frame.
   - Records and asserts empirically:
     - `full_taffy_solves_during_warm == 0`, `affine_fast_paths_during_warm == 60`.
     - `z_buffer_bytes == 0`.
     - Real `cpu_p50_ms`, `cpu_p95_ms`, `gpu_p50_ms`, `gpu_p95_ms`, `hit_test_p95_us`, `visible_nodes_drawn`.
     - Hard gate in `--release`: `cpu_p95_ms < 8.33` and `gpu_p95_ms < 8.33` (120+ FPS steady-state!).
   - Exposes CLI (`-o`/`--out <path>` for JSON file output; `--json` for boolean stdout JSON): `bench_10k_interactive --out proofs/perf/high_entity_10k_interactive.json [--json]`.
   - Writes `proofs/perf/high_entity_10k_interactive.json`.
2. **Warm Steady-State `100k` GPU Splat Throughput Benchmark (`crates/vux-runtime/src/splat_gpu.rs` + `crates/vux-cli/src/splat_cmd.rs`):**
   - Adds `SplatGpuCompositor::bench_warm_throughput(splats: &[GaussianSplat3D], width: u32, height: u32, warmup_frames: u32, measure_frames: u32) -> Result<WarmSplatBenchReceipt, String>`:
     - Performs **one-time** offscreen `wgpu 30` device/pipeline creation (`cold_init_ms`) and **one-time** `100,000`-splat storage buffer upload (`upload_ms`).
     - Executes `warmup_frames` (default `5`), then `measure_frames` (default `60`) live camera-orbit frames executing the full `16`-dispatch `O(N)` GPU LSD radix sort + EWA raster pass (`0 B` hardware Z-buffer) WITHOUT per-frame CPU readback stall (only syncing via `device.poll(Wait)` per frame or GPU timestamp/submit fence, plus 1 final parity readback verification).
     - Exposes CLI (adding `"--warm-frames"` to `positional_arg`'s value-taking flag list in `crates/vux-cli/src/splat_cmd.rs:68-86`, keeping `-o`/`--out <path>` for file output and `--json` for boolean stdout JSON consistently): `vux splat bench --splats 100000 --width 640 --height 480 --warm-frames 60 -o proofs/perf/splat_100k_warm_throughput.json [--json]`.
     - Reports honest empirical metrics (`adapter_name`, `backend`, `cold_init_ms`, `upload_ms`, `warm_p50_ms`, `warm_p95_ms`, `warm_p99_ms`, `effective_fps_p50`, `effective_fps_p95`, `radix_dispatches == 16`, `z_buffer_bytes == 0`) — never fabricating a 60 FPS claim if a low-end/software adapter is slower; asserts `z_buffer_bytes == 0`, `radix_dispatches == 16`, and non-blank pixel parity.

#### 5.1.3 Optional Feature-Detected Browser WebGPU (`navigator.gpu`) Probe & WGSL Instanced-Point Fast-Path (`docs/portal/vux/vux-webgpu-probe.js`, `vux-portal.js`)

1. **Single-Canvas `DIR-05` Architecture & Explicit Pre-WebGL2 Boot Branch (Zero Second `<canvas>` Element):**
   - Per HTML Canvas specification, a single `<canvas>` cannot hold both `'webgl2'` and `'webgpu'` contexts simultaneously. Moreover, `docs/portal/vux/vux-portal.js:211-212` currently constructs `new VuxWebGlEngine(canvas, fontBank)` and `new VuxPortalShell(gl, ...)` unconditionally before route dispatch. To keep `bodyChildTags ⊆ {CANVAS, SCRIPT, NOSCRIPT}` and `domUiElementCount === 0` without crashing `vux-portal.js`, `vux-webgpu-probe.js` integrates via two explicit modes:
     - **Opt-In Single-Canvas WGSL Fast-Path (Pre-WebGL2 Branch before `vux-portal.js:211`):** On routes `/splats/` and `/lumina/` when URL query has `?gpu=webgpu` AND NOT `force_fallback=1`, `vux-portal.js` invokes `await VuxWebGpuSplatStage.tryBoot(canvas, cfg)` **BEFORE** calling `new VuxWebGlEngine(canvas, fontBank)`. If `navigator.gpu`, `requestAdapter()`, `requestDevice()`, and `canvas.getContext('webgpu')` all succeed on `#vux-canvas`, `VuxWebGpuSplatStage` mounts a `0 B` Z-buffer WGSL render pipeline (`depthStencil: undefined`, `100,000` instanced analytical Gaussians/points via `@builtin(instance_index)` storage buffer, `0` texture atlases/rasters), starts its RAF loop, exposes a compatible `window.__VUX_PORTAL__` surface (`ready: true`, `route: cfg.route`, `getStatus()` returning `{ ready: true, route, version, releaseTag, domUiElementCount, domInnerTextLen, bodyChildTags, depthBits: 0, stencilBits: 0, imgTags: 0, glError: 0, xrayOn: false, revealPct: 0, stats: { splatCount, drawCalls } }`, plus `getGpuInfo()` returning `{ webgpuSupported: true, activeBackend: "webgpu", depthBits: 0, fallbackReason: null }`), and returns early (skipping `VuxWebGlEngine`).
     - **Default Mode & Deterministic WebGL2 Fallback:** On all other routes, or whenever `?gpu=webgpu` is absent, `force_fallback=1` is set, or WebGPU adapter/device/context acquisition fails, execution proceeds seamlessly into `new VuxWebGlEngine(canvas, fontBank)` + `new VuxPortalShell(gl, ...)` (Lengyel/Slug WebGL2), runs the zero-DOM `probeWebGpuCapability()` check, and exposes `window.__VUX_PORTAL__.getGpuInfo()` (`{ webgpuSupported, adapterInfo, activeBackend: "webgl2", depthBits: 0, fallbackReason }`).
2. **Governance Cleanliness:** `docs/portal/vux/vux-webgpu-probe.js` contains `0` `DIR01_BANNED_TOKENS`, `0` `BANNED_PORTAL_TERMS`, `0` HTML DOM UI elements, and `0 B` depth/stencil attachment.
3. **Receipt:** `proofs/perf/browser_webgpu_probe_e2e.json` verifying both WebGPU-capable path (when adapter available) and deterministic WebGL2 fallback negative control (e.g., when `navigator.gpu` is absent or forced unavailable via `?gpu=webgpu&force_fallback=1`), asserting `domUiElementCount === 0`, `depthBits === 0`, `0` console/page errors.

#### 5.1.4 VAF-Style 3-Way-Merge Regenerable Codegen (`crates/vux-studio-core/src/codegen_merge.rs`, `crates/vux-cli/src/dsl_cmd.rs`)

1. **New Module `crates/vux-studio-core/src/codegen_merge.rs` (`#![forbid(unsafe_code)]`, zero new external crates; compiled unconditionally without requiring `native_runtime`):**
   - **Deterministic 3-Tier Output Layout:**
     1. `src-gen/` (100% tool-owned, unconditionally regenerated):
        - `src-gen/mod.rs`
        - `src-gen/<screen_ident>_generated.rs` (`// @generated by vux dsl codegen — DO NOT EDIT`, SHA-256 source digest, typed `<Screen>Msg` enum derived from all DSL action IDs/events, pure-vector `view_<screen>()` builder scaffolding using `vux-studio-core::sanitize::sanitize_c_identifier` / Rust identifier sanitizer).
     2. `src/` (user-owned, merged via deterministic 3-way merge against `.vux-codegen-base/`):
        - `src/handlers.rs` (user business logic implementing `handle_<action>()`).
        - `src/state.rs` (user state struct preserving custom fields).
     3. `tests/` (auto-scaffolded deterministic unit-test stubs, 3-way merged):
        - `tests/<screen_ident>_generated_tests.rs` (bootstraps `AppTestHarness`, asserts `audit_ux().passed`, exercises every action ID, and checks `PermissionPolicy` layout invariance).
     4. `.vux-codegen-base/` (ancestor snapshots of the previous generated `src/` & `tests/` templates + `manifest.json` storing deterministic SHA-256 hashes).
   - **Pure-Rust Deterministic Line-Based 3-Way Merge Engine (`three_way_merge_lines`):**
     ```rust
     #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
     pub enum MergeOutcome {
         Clean { merged: String, hunks_applied: usize },
         Conflict { merged_with_markers: String, conflict_count: usize },
     }

     /// Deterministic LCS-based 3-way line merge (`base`, `ours_user`, `theirs_generated`).
     /// - Disjoint user edits in `src/` and new generated handlers in `theirs` merge cleanly with 0 clobbering.
     /// - Overlapping edits emit deterministic `<<<<<<< USER` / `=======` / `>>>>>>> GENERATED` markers
     ///   and return `MergeOutcome::Conflict`.
     pub fn three_way_merge_lines(base: &str, ours_user: &str, theirs_generated: &str) -> MergeOutcome;

     pub struct CodegenReport {
         pub schema_version: String, // "vux-codegen-3way/v1"
         pub dsl_sha256: String,
         pub generated_files: Vec<String>,
         pub clean_merges: usize,
         pub conflicts: Vec<String>,
         pub deterministic_payload_sha256: String,
     }

     pub fn run_3way_codegen(dsl_source: &str, out_dir: &Path, check_only: bool) -> Result<CodegenReport, String>;
     ```
   - **Path Safety:** All emitted filenames pass `sanitize::validate_identifier` + relative-path traversal rejection (`..`, absolute paths, symlinks refused) matching `vux-platform` security invariants.
2. **CLI Wiring (`crates/vux-cli/src/dsl_cmd.rs` & `main.rs`):**
   - Add subcommand: `vux dsl codegen <file.vuxdsl|preset:NAME> --out-dir <dir> [--check] [--json]`
   - Exit code `0` on clean generation/merge, exit code `2` on merge conflict (after writing explicit conflict markers + JSON conflict report), exit code `1` on invalid DSL or unsafe path.

### 5.2 Gherkin Acceptance Criteria (P3)

```gherkin
Feature: P3 High-Entity Perf, Affine Invalidation, Browser WebGPU Probe & 3-Way-Merge Codegen

  Scenario: Affine-vs-Geometry invalidation skips Taffy solves during warm scroll and spring ticks
    Given bench_10k_interactive with 10,000 virtualized table rows and 10,000 scroll items
    When 60 warm frames execute scroll deltas, spring RenderTransform2D ticks, and hit-testing
    Then LayoutStats.full_taffy_solves delta equals 0 and affine_fast_paths delta equals 60
    And cpu_p95_ms < 8.33 and gpu_p95_ms < 8.33 and z_buffer_bytes == 0

  Scenario: Warm 100k GPU splat benchmark isolates steady-state throughput from cold init
    Given vux splat bench --splats 100000 --width 640 --height 480 --warm-frames 60 runs
    Then cold_init_ms and upload_ms are reported separately from warm_p50_ms / warm_p95_ms / warm_p99_ms
    And radix_dispatches == 16 and z_buffer_bytes == 0 and final rendered frame is non-blank

  Scenario: Browser WebGPU probe executes WGSL instanced path or falls back cleanly to WebGL2
    Given /splats/?gpu=webgpu loads in Playwright Chromium
    When navigator.gpu is available or forced fallback (?gpu=webgpu&force_fallback=1) is active
    Then domUiElementCount === 0, depthBits === 0, bodyChildTags subset of {CANVAS, SCRIPT, NOSCRIPT}
    And getGpuInfo() reports exact activeBackend ("webgpu" or "webgl2") with 0 console/page errors

  Scenario: VAF-style 3-way-merge codegen preserves hand-edited user handlers and detects real conflicts
    Given vux dsl codegen generates src-gen/, src/handlers.rs, tests/, and .vux-codegen-base/ from screen v1
    When a developer edits a handler body inside src/handlers.rs and adds a new button in screen v2
    And vux dsl codegen re-runs on screen v2
    Then src-gen/ regenerates cleanly, the developer's custom handler body is preserved 100%, and the new handler stub + test stub are merged cleanly (exit 0, conflicts == 0)
    When both the developer and schema v3 modify the exact same line inside src/handlers.rs
    Then vux dsl codegen exits with code 2 and writes deterministic <<<<<<< USER / ======= / >>>>>>> GENERATED markers
```

### 5.3 P3 Verification Commands & Proof Receipts

```powershell
$env:CARGO_BUILD_JOBS = "8"
cargo run --release -p vux-runtime --example bench_10k_interactive -- -o proofs/perf/high_entity_10k_interactive.json
cargo run --release -p vux-cli -- splat bench --splats 100000 --width 640 --height 480 --warm-frames 60 -o proofs/perf/splat_100k_warm_throughput.json
cargo test -p vux-studio-core -p vux-cli --release
python scripts/verify_docs_site.py --site _site --webgpu-receipt proofs/perf/browser_webgpu_probe_e2e.json
```
- **Receipts:** `proofs/perf/high_entity_10k_interactive.json`, `proofs/perf/splat_100k_warm_throughput.json`, `proofs/perf/browser_webgpu_probe_e2e.json`, `proofs/codegen/vux_3way_merge_codegen.json`.

---

## Section 6 — Master Execution Order, Sealing & Post-Implementation Gates

All phases execute strictly sequentially; each phase MUST pass its verification commands and `python scripts/audit_workflows.py` before the next phase begins:

1. **Phase `P0`** — Browser Semantic A11y & IME Projection (`vux-wasm-shim`, `studio/vux_studio.html`, `docs/portal/vux/vux-a11y.js`, `vux-portal.js`, `vux-ide.js`, E2E scripts).
2. **Phase `P1`** — Portal SEO/Crawlability & Brand Disambiguation (`scripts/build_docs_site.py`, `scripts/verify_docs_site.py`, `Cargo.toml`, crate descriptions, `README.md`; `_site/ide/index.html` enriched during site packaging without modifying local `studio/dsl_ide.html`).
3. **Phase `P2`** — Tier-1 Spring Motion, Animated Icons, `SlideToConfirm`, `PermissionAware`, `Optimistic<T>`, Enhanced `Table`, A2UI `21`-Component Catalog, and `.agents/skills/vux-genui/`.
4. **Phase `P3`** — Affine-vs-Geometry Invalidation Split, `10k` Interactive & Warm `100k` GPU Splat Benchmarks, Browser WebGPU Probe/Fallback, and VAF-Style 3-Way-Merge Codegen.
5. **Final Verification, Living Whitepaper Seal (`DIR-06`) & Pre-Push Portal Gate:**
   ```powershell
   $env:CARGO_BUILD_JOBS = "8"
   cargo test --workspace --release
   cargo clippy --workspace --all-targets -- -D warnings
   python scripts/audit_workflows.py
   node crates/vux-wasm-shim/verify_wasm32_parity.mjs
   node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs
   python crates/vux-thumb-harness/audit_thumbv6m_elf.py
   python scripts/build_docs_site.py --doc-dir target/doc --out _site
   python scripts/verify_docs_site.py --site _site
   Remove-Item -Recurse -Force _site
   cargo run --release -p vux-cli -- whitepaper sync
   n1 whitepaper sync
   cargo run --release -p vux-cli -- whitepaper verify
   n1 whitepaper verify --json
   ```
6. **Post-Implementation Competitive Re-Search Gate:** After `P0`–`P3` are empirically verified and sealed, run a fresh live web search across emerging pure-vector UI, zero-DOM canvas/WebGPU, GenUI protocol, motion primitive, and regenerable UI codegen ecosystems to identify any newly surfaced SOTA capabilities or remaining gaps.

---

## Section 7 — Adversarial Red-Team Risk Matrix

| Risk ID | Failure Mode | Grounded Mitigation Enforced by This Spec |
|---|---|---|
| **R-13-01** | Cargo cyclic dependency if `vux-runtime` imports `vux-semantic::cinematics::ChoreographyClock` | `vux-runtime/src/motion.rs` imports kinematics/easing/`MotionProfile` directly from Ring-0 `vux-math`; `vux-semantic` pushes profile one-way into `vux-runtime`. |
| **R-13-02** | `<noscript>` SEO tags break `_BodyTagCollector` (`build_docs_site.py:2624`) or `verify_docs_site.py` `bodyChildTags` | `_BodyTagCollector` tracks `noscript` depth with strict semantic-only allowlist inside `<noscript>`; `verify_docs_site.py` allows `NOSCRIPT` while still enforcing `domUiElementCount === 0`, `domInnerTextLen === 0`, and `0` rendered pixels. |
| **R-13-03** | CompatMode ARIA nodes break `renderedDomUiPixels === 0` (`verify_unified_workbench_e2e.py:194`) or violate `DIR-01` `<text` banlist (e.g., `<textarea`) | All CompatMode ARIA/IME nodes use `0×0 px` `clip-path: inset(50%); opacity: 0` (exact `0` rendered px, live in Chromium AXTree) and strictly avoid `<textarea`; Certified default mounts `0` ARIA/IME nodes. |
| **R-13-04** | Exceeding crates.io `5`-keyword limit in `Cargo.toml` fails `cargo publish` / metadata validation | `Cargo.toml` hard-capped at exactly `5` keywords (`<= 20` chars each), verified programmatically in P1 acceptance checks. |
| **R-13-05** | Adding `vux-runtime` motion or `vux-wasm-shim` TLV opcodes inflates `thumbv6m` Flash (`> 32,768 B`) or adds WASM host imports (`> 0`) | Tier-0 crates remain untouched (`DIR-02`/`DIR-03`); `vux-wasm-shim` uses fixed atomic static buffers with `0` `unsafe {}` and `0` imports, verified by `audit_thumbv6m_elf.py` and `verify_wasm32_parity.mjs`. |
| **R-13-06** | Permission toggles causing layout reflow/jump across roles | `node_layout_fingerprint` & `to_taffy_style` ignore `UiNode.permission`; automated P2 test asserts `0.0 px` `LayoutRect` delta across `Allowed`/`ReadOnly`/`Denied`. |
| **R-13-07** | Browser WebGPU adding a second `<canvas>` element violating `DIR-05` single-canvas invariant | `?gpu=webgpu` selects `canvas.getContext("webgpu")` on the single `#vux-canvas` prior to WebGL2 init (with automatic fallback to `webgl2`); default mode runs a zero-DOM `navigator.gpu` capability probe. |
| **R-13-08** | 3-way-merge codegen overwriting hand-written Rust business logic or writing outside `--out-dir` | Deterministic LCS 3-way merge against `.vux-codegen-base/` preserves disjoint user edits, emits conflict markers + exit `2` on overlap, and enforces path traversal & identifier sanitization. |
