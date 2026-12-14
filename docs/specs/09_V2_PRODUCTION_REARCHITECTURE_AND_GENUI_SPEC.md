# VUX-SPEC-09 — VectorUX v2.0 Production Re-Architecture, Security Hardening, Native GPU/Taffy/Parley/AccessKit Runtime, Reactive DSL & Verified GenUI

- **Spec ID:** `VUX-SPEC-09`
- **Author:** Raul Astudillo Markoch
- **Status:** `AUTHORITATIVE` (Arbitrated via Number One `01M9696A51WZ24KWCV4P5WEWP8` — `APPROVE_WITH_CONDITIONS`, `0` conflicts; Supersedes legacy blanket zero-dep restriction on Tier 1/2 host runtimes)
- **Date:** `2026-12-06`
- **Trigger:** Whole-Workspace BMAD Adversarial Readiness Audit (`party-01M968MYV1EHGTEAE2PZFAR8N9`, Ruling: `HOLD`, Weighted Usability Score `2.1 / 10`, `lesson-01M968RXYDDEQW2GHEZCNCS99V`)

---

## 1. Phase 1 — Adversarial Baseline & 2026 SOTA Gap Summary

The `2026-12-06` whole-workspace adversarial audit identified why VectorUX (`174,300` LOC, `387` tests, `13/13` green CI) was **not usable for real production applications**:

1. **Zero-Dependency Dogma Above the Kernel:** Banning Cargo crates in host/runtime crates forced buggy reimplementations (5 hand-rolled JSON parsers, uncompressed 922 KB PNGs, 486-glyph stick ROM with 28 Kanji and 0 Arabic joining, single-pass `width: 100% -> 16px` layout, `0.10 FPS` CPU raymarcher, zero Windows/macOS windowing) while smuggling 15+ external C/Python binaries via `Command::new`.
2. **Verification Theater:** Uncompiled `formal/lean/` rubber-stamped via `ADVISORY_SKIP`; hardcoded `zero_unsafe_blocks: true` and `ACCEPTED` strings in `whitepaper.rs`; hardcoded `vux_font_delta_ram = 0` and synthetic FreeType/MSDF controls in `verify_adrs.rs`; hardcoded `status="Done"` in `sync_bmad_project.py`; vacuous `internal_blocking_stalls == 0` in `vm.rs`; circular SVG check in `nre.rs`; Appendix F hiding `21/33` (`63.6%`) WCAG `24×24px` failures; raw `StreetFighter6.exe` SoR leakage in `VECTORUX_WHITEPAPER.md`.
3. **Critical & High Security Vulnerabilities:** `yt-dlp --exec` RCE and `file://` LFI/SSRF in `vux-desktop` running as UID `0` (`root`); disk-bricking `vux-install` (`-e boot`, no `grub-pc`); $O(N^2)$ UTF-8 JSON DoS + unbounded `read_line` in `dsl_lsp.rs`; $O(N^2)$ entity/closing-tag DoS exposed via unauthenticated `POST /api/compile`; unbounded `thread::spawn` + HTTP request smuggling in `serve.rs`; committed `AndroidFileServer` `SecurityToken` in `ue_editor/Config/DefaultEngine.ini`.
4. **Unusable Core UI/DSL/IDE:** Text bleeds through foreground modals in `6/7` render backends; `vux-dsl` has zero reactivity, zero `if`/`for`, zero imports, zero host FFI; WASM shim OOM-crashes (`RuntimeError: unreachable`) at `300` buttons (`22 KB`); `studio/dsl_ide.html` renders all code in ALL-CAPS without text selection, scroll, or copy/paste.
5. **Zero 2026 GenUI Support:** Incompatible with Google **A2UI v1.0**, CopilotKit **AG-UI**, and **MCP Apps (`ext-apps`)** streaming declarative UI protocols.

---

## 2. Phase 2 — Product Requirements Document (PRD v2.0)

### 2.1 Non-Negotiable Governance Invariants
- **G-01 (Anti-Theatrics):** Zero hardcoded pass booleans, zero `ADVISORY_SKIP` rubber-stamps, zero unmutated assertion counters, zero synthetic controls presented as real library benchmarks, zero auto-`"Done"` story closers.
- **G-02 (Honest Tiered Dependencies):** Strict `#![no_std]` + zero external runtime dependencies applies strictly to **Tier 0 Kernel Crates** (`vux-math`, `vux-bsp`, `vux-font`, `vux-render` embedded/core, `vux-html`, `vux-dsl` core, `vux-wasm-shim`). **Tier 1/2 Production Host Crates** (`vux-runtime`, `vux-genui`, `vux-cli` tooling, `examples/`) MUST use vetted, memory-safe Rust 2026 SOTA crates (`winit`, `wgpu`, `vello`, `vello_cpu`, `taffy`, `parley`, `accesskit`, `accesskit_winit`, `serde`, `serde_json`, `png`, `proptest`).
- **G-03 (Zero `unsafe {}` Policy in First-Party Code):** All first-party crates enforce `#![forbid(unsafe_code)]` on both `lib.rs` and `main.rs` (only `vux-wasm-shim` retains `#![deny(unsafe_code)]` for ABI `#[unsafe(no_mangle)]` and `GlobalAlloc` trait signatures with `0` `unsafe {}` blocks).
- **G-04 (Hardware Safety on Host KAGE):** All workspace builds cap parallelism to `CARGO_BUILD_JOBS=8` (`-j 8`) per `lesson-01M8W0X41BQP1HSJ3BWWRC9PV8`.
- **G-05 (Out-of-the-Box `cargo test`):** Running `cargo test --workspace --release` MUST succeed on any standard Rust workstation without requiring global Python, Pillow, Playwright, or Chromium (browser Playwright E2E lives in explicit `#[ignore]` or standalone E2E scripts).

### 2.2 Functional Capabilities
1. **Security Hardening (`EPIC-V2-01`):** Remediate 100% of Critical, High, and Medium vulnerabilities across `vux-desktop`, `distro`, `ue_editor`, `dsl_lsp.rs`, `vux-html`, and `serve.rs`, backed by deterministic exploit regression tests.
2. **Anti-Theatrics & Governance Repair (`EPIC-V2-02`):** Replace every theatrical gate (`verify_adrs.rs`, `whitepaper.rs`, `sync_bmad_project.py`, `verify_appendix_f_e2e.py`, `audit_workflows.py`, `nre.rs`, `flipper`, `ue_editor`) with empirical, non-circular verification.
3. **Tier 0 Kernel Hardening & `crates.io` Readiness (`EPIC-V2-03`):** Fix mathematical/BSP/font/HTML bugs (`stiefel.rs` dead residual, `render_bsp.rs` clipped splits & front-to-back flat UI order, `vux-math` 2D cubic SDF/winding + zero-area rect + SVG arc + stroke/blend fields, `vux-font` `OverflowPolicy::Clip`/`Wrap` & kerning consistency, `vux-html` `%` length & CSS specificity, `vux-render` Z-interleaved text/primitive occlusion), add `proptest` property tests, and complete `Cargo.toml` publishing metadata.
4. **Tier 1 Native Production Runtime (`EPIC-V2-04` — `crates/vux-runtime`):**
   - Real cross-platform native windows (`winit 0.30.5`) with real GPU rendering (`wgpu 30` + `vello 0.12`) AND deterministic SIMD CPU rendering (`vello_cpu 0.4`) for headless CI visual regression & pixel-diff verification.
   - Real CSS Flexbox + Grid layout (`taffy 0.16`).
   - Real `.ttf`/`.otf`/system font loading, OpenType GSUB/GPOS shaping, Arabic contextual joining, CJK, Emoji, UAX #9 BiDi, and UAX #14 line wrapping (`parley 0.14` with `system` + `complex-scripts`).
   - Real OS accessibility tree (`accesskit 0.25` + `accesskit_winit 0.34`) mapping interactive nodes to Windows UIA, macOS NSAccessibility, and Linux AT-SPI.
   - Real Z-interleaved painter/layer compositing eliminating modal text bleed-through forever.
5. **Reactive VUX-DSL v2, Real Widgets, Real VM & Zero-OOM WASM (`EPIC-V2-05`):**
   - Reactive `state { key: value }` declarations with live expression re-evaluation, string interpolation (`"Count: {count}"`), `if`/`else` conditionals, `for item in list` dynamic rendering, multi-file `import`, and real CSS unit resolution (`%`, `em`, `fr`, `deg`, `px`).
   - Interactive form state for `input` (typing, backspace, caret, selection), `checkbox`/`switch` (toggle), `slider` (drag/clamp), `select` (option selection), `scroll` (scroll offset + clipping), and `table` (real row/column geometry).
   - Host action FFI registry (`register_action`), fixed 3-phase Capture -> AtTarget -> Bubble dispatch, spring physics writing back to entity transforms, modal overlay rendering, and real `vux-bsp` / SDF / Taffy equation verification in `vm.rs` with real blocking-guard instrumentation (replacing unmutated counter).
   - Fixed `vux-wasm-shim` free-list allocator (`dealloc` actually reclaims memory, survives `1,000+` widgets without OOM, preserves undo stack depth `>= 64`, avoids redundant 3x recompiles, fixes lowercase rendering in `vector_foundry.rs`).
6. **Verified 2026 GenUI Protocol (`EPIC-V2-06` — `crates/vux-genui`):**
   - **A2UI v1.0** surface/catalog compiler (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`, bidirectional `callRendererFunction`/`callAgentFunction`).
   - **AG-UI** streaming event processor (`RUN_STARTED`, `STATE_SNAPSHOT`, `STATE_DELTA` RFC 6902 JSON-Patch, `TOOL_CALL_*`, `CUSTOM`, `RUN_FINISHED`) with partial-stream tolerant parsing and state preservation.
   - **MCP Apps (`ext-apps`)** `ui://` resource manifest & constrained-decoding JSON Schema exporter.
   - **Pre-Render Equation Verification Gate:** Every streamed GenUI surface is laid out via `taffy` + verified for zero element overlap, WCAG AA contrast (`>= 4.5:1`), WCAG 2.2 AA touch target size (`>= 24×24px`), and navigation reachability, returning structured `RepairPrompt` diagnostics on violation.
7. **Production DX, Hardened LSP, VS Code Extension & Runnable Examples (`EPIC-V2-07`):**
   - Hardened `vux dsl lsp` with Go-to-Definition, Document Symbols, References, Formatting, Semantic Tokens, and multi-file indexing.
   - Installable VS Code Extension (`extensions/vscode-vux-dsl/`) with TextMate grammar, language config, LSP client, and live preview webview.
   - 3 runnable, tested starter applications in `examples/`: `counter_todo`, `genui_agent_surface`, and `live_dashboard` (1,000-widget GPU/SIMD benchmark).

---

## 3. Phase 3 — System Architecture & Architectural Decision Records (ADRs)

### Architectural Topology

```
Tier 2: Applications, Tooling & Agentic Protocols (std + vetted SOTA crates)
├── extensions/vscode-vux-dsl/   (VS Code LSP client + TextMate grammar + preview)
├── examples/                    (counter_todo, genui_agent_surface, live_dashboard)
├── crates/vux-genui/            (A2UI v1.0 + AG-UI JSON-Patch + MCP Apps + Equation Gate)
└── crates/vux-cli/              (vux CLI, hardened LSP, hardened dev server, honest audit)

Tier 1: Production Native UI Runtime (std + Linebender/AccessKit/Taffy/Winit)
└── crates/vux-runtime/          (winit + wgpu/vello + vello_cpu + taffy + parley + accesskit)

Tier 0: Deterministic #![no_std] Zero-Dependency Kernel (crates.io-ready)
├── crates/vux-math/             (det_f64, Q16/Q30, OKLCH, SDF, curves, 2D cubic SDF/winding)
├── crates/vux-bsp/              (VUXB Tier 1 codec, Stiefel Padé(13), clipped RenderBsp3D)
├── crates/vux-font/             (Embedded MCU fallback ROM, fixed Clip/Wrap & kerning)
├── crates/vux-html/             (Hardened parser, fixed %/specificity, BFOS vectorizer)
├── crates/vux-render/           (Z-interleaved backends, embedded mono_1bit/braille/hpgl)
├── crates/vux-dsl/              (Reactive VUX-DSL v2 compiler, runtime, FFI, VM)
└── crates/vux-wasm-shim/        (Reclaiming free-list WASM allocator, cross-ISA parity)

Quarantined / Security-Hardened Legacy Surfaces (Preserved, Non-Core)
├── crates/vux-desktop/          (RCE/LFI/symlink/HTML-injection patched; clearly marked experimental)
├── distro/                      (UID 1000 non-root service, installer fail-safe guard)
├── flipper/                     (Wired to real vux-font, removed 3x5 bitmap font & fake cycles)
└── ue_editor/                   (Removed leaked token, fixed color swatches & static WCAG lie)
```

### ADR-19: Tiered Dependency Boundary
- **Decision:** Enforce strict zero-external-dependencies (`Cargo.lock` audit) ONLY on Tier 0 crates (`vux-math`, `vux-bsp`, `vux-font`, `vux-html`, `vux-render`, `vux-dsl`, `vux-wasm-shim`). Authorize vetted Apache-2.0/MIT crates (`winit`, `wgpu`, `vello`, `vello_cpu`, `taffy`, `parley`, `accesskit`, `accesskit_winit`, `serde`, `serde_json`, `png`, `proptest`, `pollster`) in Tier 1 (`vux-runtime`), Tier 2 (`vux-genui`, `vux-cli`), and `dev-dependencies`.
- **Rationale:** Preserves the genuine `<= 32 KB` ARMv6-M and cross-ISA `x86_64 == wasm32` deterministic kernel moat while unlocking real 120 FPS GPU rendering, real OpenType/Arabic/CJK/Emoji typography, real CSS Flexbox/Grid layout, and real OS screen-reader accessibility.

### ADR-20: Unified `vello` (GPU) + `vello_cpu` (SIMD) + `taffy` + `parley` + `accesskit` Pipeline
- **Decision:** Construct `crates/vux-runtime` on the cohesive Linebender + AccessKit + Taffy stack (`vello 0.12`, `vello_cpu 0.4`, `parley 0.14`, `taffy 0.16`, `accesskit 0.25`, `accesskit_winit 0.34`, `winit 0.30.5`, `wgpu 30`).
- **Rationale:** Every UI node renders in strict Z/paint order (background fill -> border -> shadow/clip -> shaped Parley glyphs -> children -> modal overlay scrim -> modal dialog), eliminating the universal text-bleed-through defect and delivering sub-millisecond SIMD CPU readback in headless CI alongside native `wgpu` GPU rendering on Windows/macOS/Linux.

### ADR-21: Reactive VUX-DSL v2 & Honest Equation VM
- **Decision:** Extend `vux-dsl` with reactive `state` bindings, runtime expression evaluation, `if`/`else`/`for`, interactive widget states, host FFI callbacks, real 3-phase Capture/AtTarget/Bubble delivery, spring transform integration, and a real free-list allocator in `vux-wasm-shim`. Replace `vm.rs`'s unmutated `internal_blocking_stalls` with real reentrancy/stall instrumentation and wire `vux-bsp` / SDF occlusion checks.

### ADR-22: Verified GenUI Protocol (`crates/vux-genui`)
- **Decision:** Implement native A2UI v1.0, AG-UI (with RFC 6902 JSON-Patch), and MCP Apps (`ext-apps`) adapters wired directly to `vux-runtime`'s Taffy layout engine and `vux-dsl`'s equation verifier so every LLM-generated UI is mathematically verified for zero overlap, WCAG AA contrast, and WCAG 2.2 AA `>= 24×24px` target sizing before presentation.

---

## 4. Phase 4 — Epics, Stories & Gherkin Verification Harnesses

### EPIC-V2-01: Critical & High Security Remediation
- **Story 1.1 (`SEC-RCE-01`):**
  - *Given* an untrusted HTML page containing `<video src="--exec=calc#youtube.com">` or `<a href="file:///etc/passwd">`,
  - *When* `vux-desktop::browser` / `media` validates and constructs fetch/playback arguments,
  - *Then* non-`http://`/`https://` schemes and leading-`-` arguments are rejected before process spawn, `curl`/`yt-dlp` receive `--proto =http,https --proto-redir =http,https --max-filesize` and `--` argument separators, `/tmp` files use `create_new(true)` (`O_EXCL`), and error HTML escapes `<>&"'`.
- **Story 1.2 (`SEC-DOS-01`):**
  - *Given* a 2 MiB multi-byte UTF-8 JSON-RPC payload to `vux dsl lsp` or `"&".repeat(262_144)` + 10,000 unmatched closing tags to `vux-html::parse_html` / `POST /api/compile`,
  - *When* parsed and handled,
  - *Then* execution completes in `< 50 ms` ($O(N)$ linear time), header lines cap at `8 KiB`, `serve.rs` caps concurrent threads (`<= 32`), rejects duplicate `Content-Length` / `Transfer-Encoding` smuggling with `400 Bad Request`, and enforces loopback/Origin checks.
- **Story 1.3 (`SEC-DISTRO-01`):**
  - *Given* `distro/config/vux-desktop.service`, `distro/config/vux-install`, and `ue_editor/Config/DefaultEngine.ini`,
  - *When* audited,
  - *Then* `vux-desktop.service` runs as unprivileged `User=vux`, `vux-install` verifies `/boot` and `grub-install`/`rsync` exist before partitioning and supports NVMe `p1` naming, and `DefaultEngine.ini` contains zero committed security tokens.

### EPIC-V2-02: Anti-Theatrics & Truthful Governance
- **Story 2.1 (`GOV-HONEST-01`):**
  - *Given* `verify_adrs.rs`, `whitepaper.rs`, `sync_bmad_project.py`, `verify_appendix_f_e2e.py`, and `scripts/audit_workflows.py`,
  - *When* executed without `lake` or with failing WCAG controls,
  - *Then* `ADR-12` truthfully reports `UNVERIFIED_TOOL_MISSING` (never `PASS` via `ADVISORY_SKIP`), `whitepaper.rs` derives every boolean/metric dynamically from actual files & receipts (zero hardcoded `true`/`ACCEPTED`, zero `StreetFighter6.exe` leakage), `sync_bmad_project.py` never hardcodes `status="Done"`, `verify_appendix_f_e2e.py` fails on any `< 24×24px` target, `cargo test --workspace --release` requires zero Python/Playwright binaries, and `audit_workflows.py` enforces Tier 0 zero-dep + full `unsafe` AST patterns across `lib.rs` and `main.rs`.

### EPIC-V2-03: Tier 0 Kernel Fixes, Property Tests & `crates.io` Readiness
- **Story 3.1 (`KERN-FIX-01`):**
  - *Given* `vux-math`, `vux-bsp`, `vux-font`, `vux-html`, `vux-render`, `flipper`, and `ue_editor`,
  - *When* tested with edge cases & `proptest` suites,
  - *Then* `stiefel.rs` uses orthogonal `resid` for `n >= 9`; `render_bsp.rs` retains clipped split bounds and reverses coplanar order in `FrontToBack`; `vux-math` implements 2D cubic SDF/winding, elliptical arc segments, zero-area rounded-rect graceful handling, and stroke/blend metadata; `vux-font` obeys `OverflowPolicy::Clip` vs `Wrap` and unifies kerning; `vux-html` resolves CSS `%` against containing block and enforces CSS specificity (`id > class > tag`); `vux-render` interleaves text & primitives by depth/layer; `flipper` uses real `vux-font` without 3×5 bitmap cheats; `ue_editor` persists OKLCH color swatches and computes real WCAG contrast; and all Tier 0 `Cargo.toml` manifests have valid `crates.io` metadata.

### EPIC-V2-04: Tier 1 Production Native Runtime (`crates/vux-runtime`)
- **Story 4.1 (`RT-GPU-01`):**
  - *Given* a multi-script UI tree (lowercase/uppercase Latin, Arabic `"مرحبا بالعالم"`, Japanese `"日本語のテスト"`, Emoji `"🚀✨"`, Flexbox/Grid wrapping, rounded cards, gradients, and a foreground modal scrim),
  - *When* laid out by `taffy`, shaped by `parley`, bridged to `accesskit`, and rendered by `vello_cpu` (headless CI) and `wgpu`/`vello` (native GPU window via `winit`),
  - *Then* output PNGs verify visually with crisp lowercase/Arabic/CJK/Emoji glyphs, proper line wrapping, **zero text bleed-through behind modal scrims**, populated AccessKit node trees with roles/labels/bounds/actions, and `< 8.33 ms` (`> 120 FPS`) frame time on a 1,000-node dashboard scene.

### EPIC-V2-05: Reactive VUX-DSL v2, Real Widgets, Honest VM & Zero-OOM WASM
- **Story 5.1 (`DSL-REACT-01`):**
  - *Given* a `.vuxdsl` app with `state { count: 0, query: "", show_done: true }`, string interpolation `"Items: {count}"`, `if`/`else`, `for` list rendering, `input`/`checkbox`/`slider`/`select`/`scroll`, host FFI callback, and Capture-phase listener,
  - *When* user events fire (`click`, `type_text`, `toggle`, `drag_slider`),
  - *Then* bound text/visibility/list items reactively update, layout reflows automatically, Capture-phase listeners execute before AtTarget/Bubble, host FFI callbacks run, springs update entity transforms on `tick(dt)`, and `vm.rs` verifies real layout/SDF/BSP occlusion and real stall telemetry.
- **Story 5.2 (`WASM-ALLOC-01`):**
  - *Given* a `1,000`-button `.vuxdsl` screen (`~73 KB`) compiled and rendered through `studio/vux_wasm_shim.wasm` in Node.js v24,
  - *When* rendered across 60 frames with keystrokes and undo/redo (`>= 10` deep),
  - *Then* `0` OOM traps occur, memory stays bounded via real `dealloc` reclamation, lowercase glyphs render properly in `vector_foundry.rs`, and `100%` `x86_64 == wasm32` SHA-256 parity holds.

### EPIC-V2-06: Verified 2026 GenUI Protocol (`crates/vux-genui`)
- **Story 6.1 (`GENUI-A2UI-01`):**
  - *Given* an A2UI v1.0 component catalog payload + AG-UI streaming `STATE_SNAPSHOT`/`STATE_DELTA` (RFC 6902 JSON-Patch) events + partial/truncated stream chunks,
  - *When* ingested by `GenUiSession`,
  - *Then* partial streams gracefully preserve valid prior state without crashing, valid deltas patch the reactive data model incrementally, MCP Apps `ui://` manifests and constrained-decoding JSON Schemas export deterministically, and the Pre-Render Equation Gate blocks overlapping / low-contrast / `< 24×24px` generated UIs with actionable JSON repair diagnostics.

### EPIC-V2-07: Production DX, Hardened LSP, VS Code Extension & Live Examples
- **Story 7.1 (`DX-IDE-01`):**
  - *Given* `vux dsl lsp`, `extensions/vscode-vux-dsl/`, and `examples/{counter_todo,genui_agent_surface,live_dashboard}`,
  - *When* exercised by automated LSP tests, extension syntax/manifest validation, and `cargo test --examples` / live GPU render capture,
  - *Then* LSP serves Go-to-Definition, Document Symbols, References, Formatting, Semantic Tokens, and multi-file diagnostics without DoS; the VS Code extension packages cleanly; and all 3 examples compile, pass headless equation + pixel checks, and render cleanly on host KAGE.
