# VUX-SPEC-12 — VectorUX Full UI-Building Platform (Local + SaaS): Architectural Specification & Phased Production Implementation Plan

- **Document ID:** `VUX-SPEC-12`
- **Author:** Raul Astudillo Markoch
- **Date:** `2026-12-21`
- **Status:** `AUTHORITATIVE — ARCHITECTURAL SPECIFICATION & PHASED IMPLEMENTATION PLAN (ZERO RUNTIME CODE CHANGES)`
- **Baseline Commit:** `VectorUXFramework` `v0.3.0` (`cd6e352`)
- **Upstream Normative Specifications:** `VUX-SPEC-01`..`VUX-SPEC-11` (`docs/specs/01_DOMAIN_ANALYSIS_AND_SOTA.md` through `docs/specs/11_JOINT_SOTA_STANDARDS_AND_SEMANTIC_SPEC.md`)
- **Normative Governance Directives:** `DIR-01`..`DIR-07`, `ADR-19`..`ADR-25`, `DIR-AUTHOR`, `KAGE` Thermal/Concurrency Guard (`CARGO_BUILD_JOBS=8` / `-j 8`), `V:` Free-Space Guardrail
- **Deliverable Scope Boundary:** This document specifies the architecture, protocols, security boundaries, and phased verification plan for the unified local + SaaS VectorUX UI-building platform (**`VUX-Studio`**). Zero runtime source files (`crates/`, `studio/`, `extensions/`, `scripts/`, `proofs/`, `formal/`, `distro/`, `flipper/`, `ue_editor/`, `Cargo.toml`, `Cargo.lock`) are modified by this specification. Existing workspace paths are labeled `[EXISTING]`; new proposed crates, modules, and endpoints are explicitly tagged `[PLANNED]`.

---

## Section 1 — Verified Current State & Baseline Audit (`v0.3.0` @ `cd6e352`)

All baseline metrics, crate manifests, symbol exports, proof receipts, and open issues in this section were verified directly against the committed repository at `cd6e352`, `proofs/`, and `n1 brief --json`.

### 1.1 Workspace Manifest, Crate Tiers & Dependency Closure (`Cargo.toml` / `Cargo.lock`)

- **Workspace Manifest (`Cargo.toml` `[EXISTING]`):** Rust `edition = "2024"`, `rust-version = "1.89"`, `version = "0.3.0"`, `15` `[workspace.members]`, and `2` `[workspace.exclude]` standalone target shims (`crates/vux-thumb-harness`, `crates/vux-wasm-shim`).
- **`Cargo.lock` `[EXISTING]` Package Inventory:** `15` local workspace packages + `406` external packages (`421` total lockfile packages). Zero external runtime crates originate in Tier 0, `vux-splat`, `vux-desktop`, `vux-thumb-harness`, or `vux-wasm-shim`; all external runtime crates enter through `vux-runtime` and `vux-genui` (plus `proptest 1.12.0` in `[dev-dependencies]` of `vux-math` and `vux-dsl`).
- **Governance Audit (`python scripts/audit_workflows.py` `[EXISTING]`):** Executed live -> **PASS** (`exit 0`): `6` SHA-pinned `.github/workflows/*.yml`, `ADR-19` `tomllib` zero-external-dep check clean across `6` Tier-0 kernel crates + `vux-splat`, `G-03` single-pass Rust lexer check verifying `#![forbid(unsafe_code)]` and `0` `unsafe` tokens across all `15` workspace crates + `0` `unsafe {` blocks in shims, and `DIR-05` static banlist (`fillText`, `strokeText`, `measureText`, `drawImage`, `putImageData`, `tailwindcss`, `<text`) clean on `studio/index.html` and `studio/dsl_ide.html`.
- **Dependency-Boundary Taxonomy (`DIR-02` / `ADR-19`):**
  1. **Zero Transitive External Runtime Crates (`0` external runtime crates in dependency closure):** `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html`, `vux-dsl` (`proptest` dev-only), `vux-splat`, `vux-desktop`, `vux-thumb-harness`, and `vux-wasm-shim`.
  2. **Zero Direct External Crates (transitively pull `vux-runtime` / `vux-genui`):** `vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`, and `vux-cli` declare `0` third-party crates in their own `Cargo.toml` manifests, inheriting `VUX-SPEC-09` vetted crates transitively from `vux-runtime` / `vux-genui`.
  3. **Tier 1 / Tier 2 Vetted Runtime Crates (`VUX-SPEC-09` / `ADR-19`):** `vux-runtime` (`taffy 0.16.1`, `parley 0.14.0`, `vello_cpu 0.4.0`, `accesskit 0.25.2`, `serde 1.0.230`, `serde_json 1.0.157`; feature `native-window`: `winit 0.30.5`, `wgpu 30.0.0`, `accesskit_winit 0.34.3`, `pollster 0.4.0`, `arboard 3.4.1`) and `vux-genui` (`accesskit 0.25.2`, `serde`, `serde_json`).

| Tier | Existing Path | Manifest Deps | Verified Implemented Capabilities & Key Modules |
|---|---|---|---|
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext runtime deps) | `crates/vux-math` | None (`proptest` dev-only) | `det_f64` (15 transcendentals), `Q16`/`Q30`/`Q32`, `OklchColor`/WCAG, `curve`, `sdf`, `kinematics`, `perceptual` (`K-P-4`), `scene_prim` (14 `PrimitiveGeom`), `splat` |
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-font` | `vux-math` | Closed-outline `Mode2MultiMasterClosed` & `Mode1MinkowskiStroke` (`<= 10 KB` ROM, `486` glyphs), UAX #9 BiDi, UAX #29 graphemes, Nyquist check |
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-bsp` | `vux-math` | `RenderBsp3D` (`MAX_RENDER_BSP_DEPTH = 64`), `VuxbView` + `bfos_prune_dp`, `StiefelFrame` (Padé(13)), `VuxsView` |
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-render` | `vux-math`, `vux-font`, `vux-bsp` | `7` zero-Z backends (`BrailleTty`, `Mono1Bit`, `RgbRaster`, `SvgPath`, `PlotterHpgl`, `Canvas2dJs`, `Webgl2Sdf`), `screen_sor.rs` (`VuxScreenGraph`, `SCREEN_SOR_SCHEMA_VERSION = 1`, `project_screen`, `BuilderMode::{Play, Craft, Engineer}`, `SnapBlockOp`), `studio_app.rs` (`5,936` lines, `STUDIO_SCENE_COUNT = 7`), `tessellator.rs`, `vector_foundry.rs`, `nre.rs` |
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-html` | `vux-math`, `vux-font`, `vux-bsp` | Iterative HTML5/CSS3D/SVG/MathML vectorizer (`116` HTML + `22` `<input>` + `26` SVG + `28` MathML), `PresentronSlideGraph` (`REACH-1`/`REACH-2`), `hci::CANONICAL_87_CATALOG` |
| **Tier 0** (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` ext runtime deps) | `crates/vux-dsl` | `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html` (`proptest` dev-only) | `15` modules: `lexer`, `parser`, `ast`, `diagnostics`, `compiler`, `runtime` (`RuntimeWorld`), `query`, `events` (`EventBus`, `LegacyBlockingBridge`), `navigation` (`GlobalNavigationFsm`), `scope` (5-tier `ScopeStore`), `vm` (`VectorUxTestVm`), `intellisense`, `editor` (`DslEditorSession`), `studio_ide` (`1,692` lines, pure WebGL2 IDE) |
| **Tier 1 Codec** (`std`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-splat` | `vux-math`, `vux-bsp` | Clean-room `.ply`, `.spz` v1–v3, `KHR_gaussian_splatting` `.glb`, RFC 1951/1952 gzip, `.vux-gs2d` 2DGS image fitter |
| **Tier 1 Runtime** (`std`, `#![forbid(unsafe_code)]`, `VUX-SPEC-09`) | `crates/vux-runtime` | `vux-math`, `vux-bsp`, `vux-splat`, `vux-dsl` + vetted Linebender/Taffy/AccessKit/Winit/Serde | `18` modules: `app` (`VuxApp`, `Signal<T>`, `CommandQueue<M>`, `Subscription<M>`, `DslApp`, `DslNativeHandler`), `builder` (`Element`), `reconcile`, `scene` (`UiTree`, `UiNodeKind`, `UiEvent`), `layout` (`TaffyLayoutEngine`, Parley cache), `renderer` (`VelloVectorRenderer`, `RenderMode::{Solid, Wireframe}`), `splat_gpu`, `bridge_tier0` (`lower_ui_tree_to_tier0`), `text_edit` (`TextBuffer`), `keymap`, `theme`, `icons`, `a11y`, `io` (`ClipboardPort`, `FileSystemPort`, `AppStorage`, `TaskExecutor`), `http_sse` (`StdHttpClient`, `SseParser`), `window`, `harness` (`AppTestHarness<A>`) |
| **Tier 2 GenUI** (`std`, `#![forbid(unsafe_code)]`, `VUX-SPEC-09`) | `crates/vux-genui` | `vux-math`, `vux-dsl`, `vux-runtime`, `accesskit`, `serde`, `serde_json` | `a2ui.rs` (A2UI v1.0 + `SplatView`), `agui.rs` (`AguiStreamSession`, RFC 6902 `apply_json_patch`), `mcp_apps.rs` (`ui://` + Draft 2020-12 JSON Schema), `gate.rs` (`GenUiVerificationGate`, `VerifiedSurfaceReceipt`, `GenUiRepairFeedback`) |
| **Tier 2 CLI & DX** (`std`, `#![forbid(unsafe_code)]`, `0` direct ext deps) | `crates/vux-cli` | All `13` workspace library crates (excludes `vux-desktop`) | `main.rs` (`20` command match arms + `1` wildcard error arm = `21` total arms incl. `compile-html`, `render`, `bsp`, `audit-elf`, `verify-adrs`, `verify-all`, `verify`, `whitepaper`, `screen`, `dsl`, `library`, `sim`, `splat`, `run`, `demo`, `serve`), `serve.rs` (`1,221` lines), `dsl_cmd.rs` (`639` lines), `dsl_lsp.rs` (`1,973` lines) |
| **Tier 3 Semantic** (`std`, `#![forbid(unsafe_code)]`, `0` direct ext deps) | `crates/vux-semantic` | `vux-math`, `vux-bsp`, `vux-dsl`, `vux-runtime` | Domain-agnostic contracts: `layout.rs` (8-col grid solver), `forms.rs` (`FormModel`, `WizardFsm`), `dataviz.rs` (`Analytical3DScene`, `StreamingRingBuffer`), `navigation.rs` (`SpatialGraph`, `UndoStack`, `FocusTrapStack`), `cinematics.rs` (`CameraTrajectory`, `PerceptualFocusRig`), `gate.rs`, `error.rs` |
| **Tier 3 Domains** (`std`, `#![forbid(unsafe_code)]`, `0` direct ext deps, `0` sibling deps) | `crates/vux-web`, `crates/vux-viz3d`, `crates/vux-present3d` | `vux-semantic`, `vux-runtime`, `vux-math` (+ `vux-bsp`, + `vux-html` for `present3d`) | **Domain 1** (`vux-web`: `WebReplacementApp`); **Domain 2** (`vux-viz3d`: `Viz3dApp` math/bigdata/telemetry); **Domain 3** (`vux-present3d`: `Present3dApp` 3D constellation + embedded views) |
| **Lab Target** (`alloc`, `#![forbid(unsafe_code)]`, `0` ext deps) | `crates/vux-desktop` | `vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render` | Experimental Linux `/dev/fb0`, `--tty`, `--headless`, `--self-test` pure-vector desktop (`crates/vux-desktop/src/main.rs`) |
| **Excluded Shims** (`#![no_std]`, `#![deny(unsafe_code)]`, `0` `unsafe {}` blocks) | `crates/vux-thumb-harness`, `crates/vux-wasm-shim` | Tier-0 crates only | `thumbv6m-none-eabi` ELF32 audit (`src/main.rs`); `wasm32-unknown-unknown` cdylib (`src/lib.rs`, `3,626` lines, 64 MiB reclaiming free-list `.bss` arena, `0` WASM imports, `51` exports incl. `memory`) |
| **IDE / Studio / Lab Assets** | `extensions/vscode-vux-dsl/`, `studio/`, `flipper/vectorux_showcase/` | Node/VSCode (`vscode ^1.85.0`), WebGL2 HTML loaders | `studio/index.html` (`36,438 B`), `studio/dsl_ide.html` (`15,141 B`), `studio/vux_wasm_shim.wasm` (`4,988,357 B`); `extensions/vscode-vux-dsl/package.json` (`vux dsl lsp`); `flipper/vectorux_showcase/` (`application.fam`, `vux_showcase.c`) |

### 1.2 Verified Studio, CLI, Proofs & SoR Issue Baseline

- **Current `vux serve` & `studio/` Surface (`crates/vux-cli/src/serve.rs` `[EXISTING]`):**
  - Loopback-only (`127.0.0.1` default) multi-threaded `std::net::TcpListener` HTTP/1.1 server (`MAX_CONCURRENT_CONNS = 32`, `MAX_HTTP_REQUEST_BYTES = 512 KiB`, `MAX_LIVE_HTML_BYTES = 256 KiB`, `2 s` socket read/write timeouts, DNS-rebinding `Host` guard, canonical `CWE-22`/`CWE-59` path confinement).
  - Existing routes: `GET /` & `/index.html` (`studio/index.html`), `GET /dsl` & `/dsl_ide.html` (`studio/dsl_ide.html`), `GET /vux_wasm_shim.wasm`, `GET /api/health`, `GET /api/pages`, `GET /api/live` (SHA-256 HTML hot-reload rev), and `POST /api/compile` (HTML compilation only).
- **Verified Empirical Proof Receipts (`proofs/` `[EXISTING]`):**
  - `proofs/ledger_manifest.json`: `schema_version: "vux-ledger-v1"`, `total_files_sealed: 74`.
  - `proofs/junit.xml`: `108` cases, `0` failures across `ADR-01..08` (`10+9+13+15+15+14+15+10`) + `MultiDisplayShowcase7Backends` (`7` cases).
  - `proofs/cross_isa/thumbv6m_elf_audit.json`: `q16_class1a_core` = `25,896 B` Flash (`25,412 B` `.text` + `484 B` `.rodata`), `1,040 B` `.bss`, `0` `__aeabi_d*`, `0` `__aeabi_f*`, `0` `__rust_alloc*` (`15/15` checks passed).
  - `proofs/cross_isa/wasm32_parity.json`: `4,988,357 B` `.wasm`, `import_count: 0`, `51` exports (`memory` + `50` C ABI functions), `arena_peak_bytes: 2,522,960`, bit-exact SHA-256 parity across `x86_64 -O0/-O3` and `wasm32 -O3` (`9/9` checks passed).
  - `proofs/renders/studio_wasm32_webgl2_e2e.json`: `dom_ui_element_count: 0` (`body_child_tags: ["CANVAS", "SCRIPT"]`, `dom_inner_text_len: 0`), `depth_bits: 0`, `stencil_bits: 0`, `import_count: 0`, `arena_delta_120_frames_bytes: 0`, `arena_peak_bytes: 16,960,608`, `wasm_120_frame_median_ms: 3.3`, `wasm_120_frame_p99_ms: 3.7` (`17/17` checks passed).
  - `proofs/dsl/dsl_ide_e2e.json`: `dom_ui_element_count: 0`, `depth_bits: 0`, `stencil_bits: 0`, `wasm_imports: 0`, `arena_delta_60_frames_bytes: 0`, `14/14` checks passed.
  - `proofs/adr/adr12_formal_p6_and_release_gates.json`: `verdict: "FAIL"` (`6/7` passed; `p6_lean_toolchain_status: "UNVERIFIED_TOOLCHAIN_MISSING"` — `61` theorems across `9` `.lean` files syntax-audited, `lean`/`lake` absent on host).
  - `proofs/adr/adr13_gaussian_splat_kernel.json` & `adr14_gaussian_splat_runtime_codecs.json`: `all_passed: true` (`25,896 B` core, `11,440 B` `q16_splat_summary`, `66.19 dB` `wgpu 30` parity, `16` GPU radix sort dispatches, `4/4` `INV-SPLAT`).
  - **Test Suite Baseline (Live Verified Run):** `$env:CARGO_BUILD_JOBS = "8"; cargo test --workspace --release` executed clean (`exit 0`, `10m54s`): **`574 passed, 0 failed, 1 ignored`** across **`95` test binaries** (`81` unit/integration binaries across `15` crates + `14` doc-test binaries; the single ignored test in `crates/vux-render/tests/all_7_backends_verification.rs` requires Playwright Chromium). Companion checks: `cargo check --manifest-path crates/vux-wasm-shim/Cargo.toml --target wasm32-unknown-unknown --release` (`exit 0`), and `node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs` (`8/8 [PASS]`).
- **SoR Open Issues (`n1 brief --json`) & Remediation Clarifications:**
  - **Crew Remediation Gate (`eval()` Pattern Clarification):** SoR flags `eval()` in `crates/vux-math/src/curve.rs` (method definitions `pub fn eval` at lines `43, 72, 125, 196, 260, 576, 636`), `crates/vux-math/src/kinematics.rs` (method definitions at lines `659, 684, 712, 796, 894`), and `crates/vux-render/src/rgb_raster.rs` (method definition at line `92`), plus internal `.eval(...)` call-sites (e.g., `curve.rs:637`, `kinematics.rs:919–958`, `rgb_raster.rs:1196..2279`). Direct inspection confirms these are `100%` safe Rust mathematical curve, vector-field, and paint evaluation methods, **not** dynamic code execution or JS `eval()`. `P0` renames both definitions and call-sites to `evaluate_*` per `DIR-07` policy to clear the static `\beval\s*\(` gate cleanly.
  - **`7` Tracked Open Issues (`VUX-STRESS-01..07`):**
    1. `VUX-STRESS-01`: Close `GenUiVerificationGate` bypasses & `AguiStreamSession` split-brain.
    2. `VUX-STRESS-02`: Complete Tier 1 text editing, IME, clipboard, selection & missing form widgets (residual edge hardening & studio parity).
    3. `VUX-STRESS-03`: Achieve `< 8.33 ms` (`120 FPS`) `vux-runtime` pacing via caching, virtualization & GPU `vello` (note `live_dashboard_1000` README benchmark is currently `28.61 ms` layout + `16.27 ms` SIMD render).
    4. `VUX-STRESS-04`: Unify `UiTree::from_dsl_world` with `VectorUxTestVm` & fix CLI/LSP/Serve edition seams.
    5. `VUX-STRESS-05`: Wire `CONTRA-04` `sdf_feather` blur & fix `Q16` non-rigid/contour collapse + `VUXB` mixed-scale lossy mode.
    6. `VUX-STRESS-06`: Resolve or formally bound `0 B` Z-buffer BSP/OIT occlusion inversion on curved SDFs & extruded slabs.
    7. `VUX-STRESS-07`: Fix Flipper `FuriWaitForever` deadlock, WASM arena OOM trap hardening, Mode 1 script gaps & compile Lean 4.14.0 P6.

### 1.3 Platform Gap Audit (Current State vs Full Local + SaaS UI-Building Platform)

1. **Fragmented Authoring Surfaces:** `studio/index.html` (`studio_app.rs` Scenes `0..6`) and `studio/dsl_ide.html` (`studio_ide.rs`) are isolated pages with separate state, hit-zone tables, and JS loops; neither hosts live `vux-genui` authoring or `vux-semantic` multi-domain (`web`, `viz3d`, `present3d`) live editing.
2. **Unidirectional DSL/Canvas Flow:** `VuxScreenGraph` (`screen_sor.rs`) can be edited via `SnapBlockOp` in `studio_app.rs`, and `.vuxdsl` compiles one-way into `CompiledDslBundle` / `VuxScreenGraph`, but there is **no** span-preserving incremental AST patcher mapping canvas manipulations back to `.vuxdsl` source lines.
3. **Missing Persistence, Auth, Sync & Sandboxed Export:** `vux serve` has zero project CRUD, zero `.vuxbundle` sync, zero WebSocket/SSE delta relay, zero authentication/RBAC/quotas, and zero multi-tenant worker isolation.

---

## Section 2 — Comparative SOTA Research Synthesis (Primary Sources Only)

All external architectural capabilities below were verified against primary official documentation and standards specifications.

### 2.1 Primary-Source Findings

1. **Figma (Design Engine & Multiplayer Sync):**
   - *Sources:* [Building a professional design tool on the web](https://www.figma.com/blog/building-a-professional-design-tool-on-the-web), [How Figma's multiplayer technology works](https://www.figma.com/blog/how-figmas-multiplayer-technology-works), [Guide to auto layout](https://help.figma.com/hc/en-us/articles/360040451373-Guide-to-auto-layout), [Guide to variables in Figma](https://help.figma.com/hc/en-us/articles/15339657135383-Guide-to-variables-in-Figma), [Figma Variables REST API](https://developers.figma.com/docs/rest-api/variables/).
   - *Verified Architecture:* Bypasses browser HTML/DOM rendering using a custom WebGL tile/scene engine compiled from C++ to WASM. Multiplayer rejects heavyweight peer-to-peer CRDTs/OT in favor of a centralized server-authoritative property-level Last-Writer-Wins (LWW) map (`Map<ObjectID, Map<PropName, Value>>`), offline-safe `(clientID, localID)` object IDs, fractional indexing for `O(1)` sibling layer reordering, server-enforced reparenting cycle rejection, and per-user inverse-delta undo history rewriting.
2. **Penpot (Open-Source Vector + Web Design Platform):**
   - *Source:* [Penpot Help & Technical Guide](https://help.penpot.app/).
   - *Verified Architecture:* Clojure/JVM backend + PostgreSQL persistence (`storage_object` asset tracking), ClojureScript/React UI, RPC HTTP transit + WebSocket multiplayer presence, transitioning its canvas engine from DOM/SVG to Rust + WASM + Skia tile rendering.
3. **Rive (Interactive Runtime + State Machines + Data Binding):**
   - *Sources:* [Rive Docs](https://rive.app/docs), [State Machines](https://rive.app/docs/editor/state-machine/overview), [Data Binding](https://rive.app/docs/runtimes/data-binding).
   - *Verified Architecture:* Separates ViewModel schemas (typed Number/String/Boolean/Color/Enum/List properties) from ViewModel instances bound to visual properties and State Machine transition conditions, avoiding coupling scene hierarchy directly to host code.
4. **Plasmic & Builder.io (Code-Sync vs Headless JSON UI Builders):**
   - *Sources:* [Plasmic Docs](https://docs.plasmic.app/), [Builder.io Docs](https://www.builder.io/c/docs).
   - *Verified Architecture:* Plasmic pairs visual authoring with registered typed component slots/props and dual delivery: build-time CLI source sync (`plasmic sync`) vs runtime loader/JSON model APIs (`repr-v3`). Builder.io focuses on Content/Admin API JSON trees rendered by multi-framework runtime SDKs.
5. **2026 GenUI Protocol Triad (A2UI v1.0, AG-UI, MCP Apps):**
   - *Sources:* [A2UI Spec](https://a2ui.org), [a2ui-project/a2ui](https://github.com/a2ui-project/a2ui), [AG-UI Docs](https://docs.ag-ui.com), [MCP Apps](https://modelcontextprotocol.io), [modelcontextprotocol/ext-apps](https://github.com/modelcontextprotocol/ext-apps).
   - *Verified Architecture:* A2UI v1.0 separates flat adjacency-list components (`createSurface`, `updateComponents`, `updateDataModel`, `deleteSurface`), JSON Pointer data bindings, UAX #31 catalog IDs, and bidirectional typed functions (`callRendererFunction`/`callAgentFunction`). AG-UI provides transport-agnostic event streams (`STATE_SNAPSHOT`, RFC 6902 `STATE_DELTA`, `TOOL_CALL_*`, `CUSTOM` A2UI). MCP Apps (`ext-apps`) exposes `ui://` interactive resources over MCP JSON-RPC inside sandboxed host frames with text fallback.
6. **Web Graphics, Transport, Cryptography & Multi-Tenant Isolation Standards:**
   - *Sources:* [Khronos WebGL 2.0](https://registry.khronos.org/webgl/specs/latest/2.0/), [W3C WebGPU](https://www.w3.org/TR/webgpu/), [IETF RFC 8446 (TLS 1.3)](https://datatracker.ietf.org/doc/html/rfc8446), [IETF RFC 9113 (HTTP/2)](https://datatracker.ietf.org/doc/html/rfc9113), [IETF RFC 6455 (WebSocket)](https://datatracker.ietf.org/doc/html/rfc6455), [IETF RFC 8032 (Ed25519)](https://datatracker.ietf.org/doc/html/rfc8032), [Firecracker microVMs](https://firecracker-microvm.github.io/), [Cloudflare Workers V8 Isolates](https://developers.cloudflare.com/workers/reference/how-workers-works/), [gVisor](https://gvisor.dev/docs), [WASI Component Model](https://wasi.dev/).

### 2.2 Comparative Adoption & Rejection Matrix (`DIR-01`..`DIR-07`)

| SOTA Pattern / System | Adopted Mechanism for VectorUX Platform | Rejected Mechanism (Invariant Violated) |
|---|---|---|
| **Figma** | Pure-canvas non-DOM rendering; property-level LWW + `(clientID, seq)` IDs + fractional indexing + cycle check + per-user undo rewrite; Auto Layout + Variables/Modes | Proprietary `.fig` binary lock-in; C++/Emscripten GC/heap assumptions; browser-only execution excluding MCU/TTY/plotters (`DIR-01`, `DIR-03`, `DIR-04`) |
| **Penpot** | Relational metadata + content-addressed blob separation; WebSocket presence + RPC sync | Clojure/JVM + React/DOM studio chrome + Skia WASM rasterizer (`DIR-01`, `DIR-02`, `DIR-05`) |
| **Rive** | ViewModel schema/instance decoupling + State Machine condition bindings (`StateMachineSpec` in `screen_sor.rs`) | Proprietary `.riv` runtime tied to Skia/tessellation rasterizers (`DIR-01`, `DIR-03`) |
| **Plasmic / Builder.io** | Dual delivery: Git-native CLI bidirectional source sync (`VUX-DSL`) + JSON schema/data-bound headless delivery (`A2UI` / `VuxScreenGraph`) | React/DOM component coupling and runtime framework SDK lock-in (`DIR-01`, `DIR-02`) |
| **A2UI + AG-UI + MCP Apps** | Native `vux-genui` protocol pipeline gated mathematically by `GenUiVerificationGate` pre-render | Unverified `<iframe>` arbitrary HTML execution or un-gated LLM JSON commits (`DIR-01`, `DIR-05`, `VUX-SPEC-09` G-01) |
| **WebGL2 / WebGPU** | WebGL2 (`DEPTH_BITS == 0`) for universal zero-import `wasm32` studio + WebGPU (`wgpu 30` 4-pass zero-Z) for native/high-density splat & compute | Hardware depth/stencil attachment (`DEPTH_BITS > 0`) or browser-only rendering (`DIR-01`, `DIR-05`) |
| **Firecracker / WASI / gVisor / Workers** | WASI Preview 2 capability-based default-deny sandboxing for deterministic export checks + Firecracker microVM / jailed OS worker boundary for untrusted CLI/toolchain jobs | V8 JS isolates (not pure-Rust/WASM0-import compliant) or shared-root container execution (`DIR-02`, `G-03`) |

---

## Section 3 — Architectural Governance & Tension Analysis (`VUX-SPEC-05` vs `VUX-SPEC-09` & SaaS)

### 3.1 Strict Crate-Tier Boundary (`VUX-SPEC-05` / `DIR-02` vs `VUX-SPEC-09`)

The legacy `VUX-SPEC-05` blanket rule ("zero external crates everywhere") and `VUX-SPEC-09` (`ADR-19`, authorizing vetted Linebender/Taffy/AccessKit/Winit/Serde crates in Tier 1/2) are reconciled cleanly by enforcing **four strict dependency rings** verified automatically by `scripts/audit_workflows.py`:

1. **Ring 0 — Zero Transitive External Runtime Crates (`TIER0_KERNEL_CRATES` + `ZERO_EXT_DEP_STD_CRATES` + Shims):**
   - `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html`, `vux-dsl` (`proptest` dev-only), `vux-splat`, `vux-desktop`, `vux-thumb-harness`, `vux-wasm-shim`.
   - **Rule:** Never add any third-party runtime crate, never add `tokio`/`reqwest`/`sqlx`/`rustls`, and never break `#![no_std]` (for Tier 0 + shims) or `#![forbid(unsafe_code)]` (for all 15 workspace crates). Any new bidirectional DSL/SoR AST bridge (`vux_dsl::ast_patch` `[PLANNED]`) and studio layout modules (`vux_render::workbench` `[PLANNED]`) **must** live inside Ring 0 with `0` external runtime dependencies.
2. **Ring 1 — Vetted Host UI & GenUI Crates (`VUX-SPEC-09` `ADR-19`):**
   - `vux-runtime` and `vux-genui` retain strictly their vetted Linebender/Taffy/AccessKit/Winit/Serde closure.
3. **Ring 2 — Zero Direct External Crates (Workspace-Only Manifests):**
   - `vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`, `vux-cli` declare `0` third-party crates in `Cargo.toml`.
4. **Ring 3 — SaaS Control Plane & Transport Boundary (`[PLANNED] crates/vux-platform`):**
   - Any new server/sync crate `crates/vux-platform` `[PLANNED]` enforces `#![forbid(unsafe_code)]` and **zero external runtime crates in its core protocol/sync/CRDT-LWW/WAL logic** (sharing `vux-dsl`, `vux-render`, `vux-genui`, `vux-semantic`), while isolating OS-level sandboxing and external TLS termination at explicit infrastructure boundaries (see §3.4).

### 3.2 Pure-Vector Zero-HTML/CSS Builder (`DIR-01`/`DIR-05`) vs Browser/OS Host Shell (`DIR-07`)

Per `DIR-07` (**Dual-Tier Conformance**):
- **`CertifiedFullVector` Mode (Default):** Browser shell (`studio/index.html` / converged `studio/vux_studio.html` `[PLANNED]`) contains strictly `<canvas id="vux">` + `<script type="module">` (`body_child_tags == ["CANVAS", "SCRIPT"]`, `dom_inner_text_len == 0`, `DEPTH_BITS == 0`, `STENCIL_BITS == 0`, `wasm_imports == 0`). All UI chrome, code editor, inspector, GenUI debugger, and preview panes render via `vux_wasm_shim.wasm` -> WebGL2 SDF/barycentric triangles + `vux-font` closed-outline glyphs.
- **`CompatMode` Data Ports & Invisible Accessibility/IME Bridges (Opt-In Non-Visual Host Bridge):** Browser/OS capabilities impossible inside zero-import `wasm32` (`navigator.clipboard`, browser IME `compositionstart`/`compositionupdate`/`compositionend`, `<input type="file">` / File System Access / OPFS, WebSocket/Fetch transport, native `winit` IME, and screen-reader semantics) operate strictly as **non-visual host bridges** feeding linear-memory ring buffers (`§4.2`). Specifically:
  1. **IME Bridge (`CompatMode`):** Because browsers do not fire `composition*` IME events on bare `<canvas>`, browser `VUX-Studio` uses W3C `EditContext` (where supported) or a zero-pixel (`opacity: 0; pointer-events: none; width: 1px; height: 1px`) hidden focusable `<textarea>` positioned at exact `IdeLayout`/`ComputedLayout` caret coordinates to forward `ImePreedit`/`ImeCommit` packets into WASM, while `vux-font` renders 100% of visible glyphs and wavy Bezier preedit underlines on `<canvas>`.
  2. **A11y Mirror (`CompatMode`):** `ScreenAriaTree` (`vux-aria/1.0`) is mirrored into an invisible (`aria-live` / visually-hidden `sr-only` `0`-pixel) DOM accessibility tree (`WCAG 4.1.2`) so screen readers work without rendering a single HTML pixel.
  3. **Certification Boundary:** Any build enabling DOM `CompatMode` IME/ARIA mirrors or host transport ports emits `conformance_tier: "CompatMode"` (`non_certified`) and is explicitly scoped in `scripts/audit_workflows.py` so `CertifiedFullVector` (`studio/index.html`, `studio/dsl_ide.html`, `0` DOM children beyond `[CANVAS, SCRIPT]`) remains strictly enforced by default.

### 3.3 `#![forbid(unsafe_code)]`, `0 B` Z-Buffer & Remediation Gate Clarifications

- **Memory Safety:** Every workspace crate (including planned `vux-platform` `[PLANNED]`) enforces `#![forbid(unsafe_code)]` verified by `audit_workflows.py`'s Rust lexer. Browser sandboxing relies on the host WebAssembly linear memory boundary; server execution isolation relies on OS/hypervisor boundaries outside Rust user-space.
- **`0 B` Z-Buffer Ceiling (`VUX-STRESS-06`):** Analytical `RenderBsp3D` painter ordering guarantees `0` occlusion inversions for planar convex polygons and `2D Flatten UI`, but intersecting curved SDFs or extruded slabs cannot always be split by a single flat plane without volumetric CSG subdivision. Section 4 & `P0` formalize `BspOcclusionBound` (bounding maximum non-planar overlap depth, falling back to `Scene3DTessellator` planar proxy clipping + `WebGPU`/CPU 4-pass OIT/painter sorting with `depth_stencil_attachment: None`).
- **Crew Remediation Gate (`eval()` False Positive):** `crates/vux-math/src/curve.rs`, `crates/vux-math/src/kinematics.rs`, and `crates/vux-render/src/rgb_raster.rs` define pure-Rust mathematical `fn eval(&self, ...)` methods. `P0` renames these to `evaluate(...)` / `evaluate_field(...)` / `evaluate_paint(...)` (preserving deprecated inline aliases only if needed inside internal crates, or updating all workspace callers atomically) so `DIR-07` static `\beval\s*\(` scans pass with `0` hits.

### 3.4 Engineering Feasibility & Boundary Analysis for Zero-Dep SaaS Primitives

| SaaS Primitive | Clean-Room Zero-Dep Rust Feasibility | Security / Side-Channel Risk of Rolling Custom | Recommended Architecture & Boundary |
|---|---|---|---|
| **TLS 1.3 (RFC 8446) & X.509 PKI** | Protocol state machine is feasible (~4–6k LOC), **but** requires X25519, AES-GCM/ChaCha20-Poly1305, Ed25519/ECDSA P-256, and full X.509 ASN.1/DER path validation. | **HIGH RISK:** Compiler optimizations in pure safe Rust can break constant-time guarantees (timing/cache side-channels in big-int modular arithmetic or AES table lookups), and X.509 ASN.1 parsing historically harbors subtle validation bypasses. | **Terminate TLS 1.3 at a hardened reverse-proxy edge boundary** (Caddy/Nginx/Envoy/cloud LB) speaking HTTP/1.1 + HTTP/2 (cleartext h2c) / WebSocket over loopback/private VPC to `vux-platform` `[PLANNED]`. In `vux-runtime` client (`StdHttpClient`), keep TLS behind an explicit pluggable `HttpTransport` trait (`ADR-19` feature-gated `rustls` adapter, never in Tier 0). |
| **HTTP/1.1, SSE & WebSocket (RFC 6455) / HTTP/2 (RFC 9113)** | **FEASIBLE FOR SHORT-LIVED HTTP/1.1**, **INFEASIBLE FOR HIGH-CONCURRENCY `std::net` MULTIPLEXING:** `std::net` lacks `epoll`/`kqueue`/`IOCP`/`WSAPoll` and `#![forbid(unsafe_code)]` forbids raw OS syscall FFI; `serve.rs`'s thread-per-connection (`MAX_CONCURRENT_CONNS = 32`) deadlocks at `32` idle WebSocket/SSE clients, while `10,000` threads would exhaust `20–80 GiB` of stack RAM. Also, `serve.rs:889-894` currently rejects `Transfer-Encoding: chunked` (breaking H2->H1.1 edge uploads), and `http_sse.rs:218-231` (`StdHttpClient::stream_sse`) buffers chunked SSE bodies until EOF. | **HIGH RISK (Connection Starvation & Smuggling):** Thread-per-conn DoS at `32` idle sockets; HTTP/1.1 `CL`/`TE` desync; chunked SSE infinite hang. | **Edge Gateway WS/SSE Multiplexing:** Terminate TLS 1.3 + HTTP/2 + long-lived RFC 6455 WebSocket & SSE fanout at the **Edge Multiplexer** (Envoy/Caddy/Edge Worker), which forwards short-lived, bounded stateless HTTP/1.1 RPCs (supporting bounded streaming `Transfer-Encoding: chunked`) to `#![forbid(unsafe_code)]` zero-dep `vux-platform` worker pools. (If a standalone single-binary high-concurrency WS mode is ever required without an edge multiplexer, isolate `polling`/`mio` behind an explicit `ADR-19` feature-gated transport boundary.) Fix `StdHttpClient::stream_sse` (`P0`/`P4`) to parse chunked frames incrementally per `\n\n`. |
| **Auth & Capability Tokens (RFC 8032 Ed25519 / HMAC-SHA256)** | **HMAC-SHA256** (`vux_math::Sha256Hasher`) is clean-room and constant-time for local loopback tokens, **but** symmetric keys in SaaS create cluster-wide forge blast radius if any worker is compromised and lack `kid`/`jti` revocation. | **HIGH RISK for symmetric SaaS tokens & custom Curve25519:** Compromised worker with shared HMAC secret can forge `Owner` tokens across all tenants; rolling custom Curve25519 risks timing side-channels. | **Asymmetric Ed25519 (RFC 8032) for SaaS + HMAC-SHA256 for Local:** In SaaS Mode, the dedicated Auth service signs short-lived (`<= 15 min`) Ed25519 JWT/capability tokens (`kid`, `jti`, `token_epoch`, `±30 s` clock-skew tolerance); `vux-platform` and edge gateways hold **only the public verifying keys** (isolated via `ADR-19` vetted `ed25519-dalek` or edge OIDC/JWT validation—never custom Curve25519). Local loopback mode (`127.0.0.1`) uses clean-room HMAC-SHA256 (`vux_math::Sha256Hasher`). |
| **Persistent Storage (Projects, SoR, Blobs)** | **HIGHLY FEASIBLE:** Append-only SHA-256 hash-chained WAL segments (`.numberone/` + `.vuxproj/` event log) + atomic `write-temp-fsync-rename` JSON/`.vuxb`/`.vuxs` snapshots + content-addressed blob files. | **LOW–MEDIUM RISK:** Crash tearing if `fsync` / rename ordering is omitted; read-amplification on large logs without periodic snapshot compaction. | **Clean-room zero-dep append-only WAL + periodic compacted snapshot** for local & single-node/sharded SaaS file actors; optional pluggable object-storage/SQL persistence trait behind an `ADR-19` backend adapter for multi-region cloud durability. |
| **Multi-Tenant Execution Isolation** | Pure-Rust WASM interpreter is too slow for heavy renders; OS isolation cannot be written in safe `#![forbid(unsafe_code)]` Rust alone (requires kernel syscalls). | **CRITICAL RISK:** Running untrusted user `.vuxdsl` / `.spz` / `vux` CLI exports in a shared OS process risks OOM, CPU starvation, symlink/zip-slip, or cross-tenant memory leaks. | **2-Plane Isolation:** (1) Untrusted live preview/edit runs client-side in the browser's Wasm sandbox (`0`-import `vux_wasm_shim.wasm`); (2) Server-side headless exports (`.elf`, `.png`, `.svg`, `.vuxb`, `2DGS` fit) execute inside **per-job WASI capability sandboxes (`wasi.dev`) or Firecracker microVMs** (`firecracker-microvm.github.io`, non-root, seccomp, strict RAM/CPU/wall-clock cgroups, zero network egress). |

---

## Section 4 — Unified Platform Architecture (`VUX-Studio` Unified Workbench)

### 4.1 Converged Pure-Vector Workbench (`DIR-05`), Dual-WASM Browser Architecture & Seam Preservation

Because `vux-genui`, `vux-semantic`, `vux-web`, `vux-viz3d`, and `vux-present3d` require `std` + `serde` + `taffy` + `parley` + `accesskit`, they **cannot** be linked into `0`-import `#![no_std]` `crates/vux-wasm-shim` (`DIR-02`/`ADR-19`). `VUX-Studio` resolves this cleanly via an explicit **Dual-WASM Browser Architecture**:

- **Module A — `vux_wasm_shim.wasm` (Ring-0 `#![no_std]`, `0` WASM host imports, `CertifiedFullVector`):** Hosts `vux-math`, `vux-font`, `vux-bsp`, `vux-render` (`studio_app.rs` Scenes `0..6`, `VuxScreenGraph`, `tessellator.rs`, `vector_foundry.rs`), `vux-html`, and `vux-dsl` (`studio_ide.rs`, `VUX-DSL` v2 compiler, `ast_patch`, `VectorUxTestVm`). Renders `100%` of the WebGL2 multi-pane workbench (`0` DOM UI, `0 B` Z-buffer, `RenderMode::{Solid, OccludedWire, XRayWire}`).
- **Module B — `vux_studio_compat.wasm` (`[PLANNED]` `std` `wasm32` `CompatMode` WebWorker, OR `vux platform` RPC fallback):** Hosts `crates/vux-studio-core` (`[PLANNED]` Tier 2/3 crate wrapping `vux-genui`, `GenUiVerificationGate`, `vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`, `taffy`/`parley`) in an isolated browser WebWorker (`<= 128 MiB` separate linear memory, `conformance_tier: "CompatMode"`). Module B computes GenUI gate receipts, Taffy/Parley domain layouts, and `50k` LOD point-cloud projections, streaming `Tier0VectorScene` / `VuxScreenGraph` deltas into Module A over the TLV ring-buffer ABI (`§4.2`), with automatic RPC fallback to local `vux platform` / SaaS workers if browser WebWorkers are constrained.

- **Unified Workspace Panes & `BuilderMode` Progressive Disclosure:**
  1. **Canvas Stage (`studio_app.rs` + Module B Domain Projections):** Interactive 2D/3D pure-vector viewport supporting drag/resize/reparent, Canva-style alignment snap guides, 3D orbit/CAD camera snaps, `0..100%` X-Ray wireframe reveal, and 3DGS/2DGS splat plates.
  2. **Live `VUX-DSL` Editor (`studio_ide.rs` in Module A):** Syntax-highlighted multi-buffer code pane, fuzzy autocomplete, inline `signatureHelp`, squiggly diagnostics, `[APPLY FIX]` QuickFixes, and clickable `GlobalNavigationFsm` breadcrumbs.
  3. **Live `vux-genui` Studio (`[PLANNED]` pane driven by Module B `vux-genui`):** A2UI v1.0 component tree inspector, AG-UI SSE/JSON-Patch stream timeline, MCP Apps `ui://` Draft 2020-12 schema previewer, and live `GenUiVerificationGate` status badge + one-click repair loop.
  4. **Property Inspector, Timeline (`StateMachineSpec`/`KeyframeTrack`), Target Matrix (`6` `RuntimeTarget`s + `5` Domain Targets), and Problems/Proofs Dock:** Filtered deterministically by `BuilderMode::{Play, Craft, Engineer}` (`<= 3` clicks from launch to live widget in `Play`; responsive layout constraints & WCAG/Nyquist badges in `Craft`; analytical SDF equations, `D_Q` bounds, `RenderBsp3D` depth, and SHA-256 digests in `Engineer`).
- **Backward-Compatible Seam Preservation (Zero Regression on `audit_workflows.py` & `studio/verify_*.py`):**
  - Existing routes in `crates/vux-cli/src/serve.rs` (`GET /`, `GET /index.html`, `GET /dsl`, `GET /dsl_ide.html`, `GET /vux_wasm_shim.wasm`, `GET /api/live`, `GET /api/pages`, `POST /api/compile`, `GET /api/health`) and existing static HTML shells (`studio/index.html`, `studio/dsl_ide.html`) **remain functional and banlist-clean** throughout `P0`–`P3`.
  - All `50` existing WASM function exports in `crates/vux-wasm-shim/src/lib.rs` (`wasm_studio_*`, `wasm_dsl_ide_*`, `wasm_run_*`, `wasm_digest_byte`, `wasm_metric`) remain preserved with unchanged signatures until atomic migration in `P3`, where unified `studio/vux_studio.html` `[PLANNED]` (or `?workspace=unified` mode on `/` + `/dsl` preserving legacy entry flags) layers new `wasm_workbench_*` `[PLANNED]` exports alongside legacy exports so `studio/verify_studio_e2e.py` and `studio/verify_dsl_ide_e2e.py` continue passing unconditionally.

### 4.2 `vux-wasm-shim` Linear-Memory Ring-Buffer ABI, Arena Fix & Layout/Text Parity Contract

To keep `vux_wasm_shim.wasm` (Module A) at **`0` WASM host imports** (`DIR-02`) while eliminating current `.bss` ceilings and stateless re-parse bottlenecks (`ADV-CRIT-03`):

- **Allocator, Retained Session & `.bss` Ceiling Fixes (`crates/vux-wasm-shim/src/lib.rs` & `workbench_abi.rs` `[PLANNED]`):**
  1. **Coalescing Segregated Free-List Allocator:** Fix `WasmReclaimingArena::push_free_block` (`lib.rs:213-222`), which currently silently discards freed blocks once `FREE_SLOTS = 4096` saturates. Replace the fixed `4096`-slot linear array with an in-arena intrusive coalescing segregated free-list (`O(1)` alloc/free, `0` silent leaks) bounded within a `<= 256 MiB` Module A linear-memory ceiling (baseline static `.bss` is currently `~91.5 MiB`).
  2. **Retained `VuxStudioSession` (Zero Stateless Per-Frame Re-Parse):** Replace per-call `arena_reset(0)` full JSON/DSL re-parses (`wasm_studio_pointer_move`, `wasm_studio_render_frame`, `wasm_dsl_ide_render_frame`) with a persistent retained `VuxStudioSession` stored in Module A linear memory and mutated via incremental TLV deltas (`< 5.0 ms` per edit, `< 8.33 ms` frame pacing).
  3. **Dynamic Arena Buffers Replacing Fixed `.bss` Caps:** Move `STUDIO_SOR_BUF` (`256 KiB` -> dynamic arena up to `16 MiB` supporting `16,384` nodes), `DSL_IDE_SRC_BUF` (`64 KiB` -> dynamic arena up to `1 MiB`), and `MAX_STUDIO_HITZONES` (`80` -> `4,096`). For `50k`-splat `viz3d` clouds (`MAX_STUDIO_SPLATS = 2,048` in Tier-0 WebGL2), stream chunked/instanced splat batches via Module B LOD culling or `CompatMode` WebGPU worker.
- **0-Import Command/Event Ring-Buffer ABI (`crates/vux-wasm-shim/src/workbench_abi.rs` `[PLANNED]`):**
  - Rust allocates two fixed-size static `.bss` ring buffers inside Module A linear memory: `INBOUND_EVENT_RING` (`256 KiB`, written by JS host glue via `wasm_workbench_rx_ptr()` / `wasm_workbench_rx_commit(len)`) and `OUTBOUND_CMD_RING` (`256 KiB`, polled by JS host glue after `wasm_workbench_step()` via `wasm_workbench_tx_ptr()` / `wasm_workbench_tx_len()` / `wasm_workbench_tx_ack()`).
  - **Packet Format (Deterministic Little-Endian TLV):** `[u16 kind][u16 flags][u32 seq][u32 payload_len][payload_bytes...]` covering `ImePreedit`, `ImeCommit`, `AriaMirrorSync`, `ClipboardPaste`, `ClipboardCopyRequest`, `OpfsReadResult`, `OpfsWriteRequest`, `ModuleBSceneDelta`, `WsTxDelta`, `WsRxDelta`, `CursorHintChange`.
  - Because JS writes into exported linear memory and polls outbound commands synchronously on `requestAnimationFrame` or `MessageChannel`, **Module A requires `0` imported JS functions**, preserving `WebAssembly.Module.imports(mod).length === 0`.
- **Browser `vux-wasm-shim` vs Native/Server `vux-runtime` Layout & Text Parity Contract:**
  - *Exact Parity Domain:* Pure `VuxScreenGraph` / `VUX-DSL` primitives (`PrimitiveGeom`, free function `vux_dsl::compiler::compute_node_rect_2d`, `OklchColor`, `RenderBsp3D`) and `vux-font` Mode 1 / Mode 2 (`486` core glyphs + Slug bands) produce **100% bit-exact SHA-256 parity** across `wasm32`, native `x86_64` `vux-runtime::bridge_tier0`, and headless CLI exports.
  - *Explicit Host-Font Boundary (`CompatMode` Module B / Tier 1 `Parley`):* When `vux-runtime` uses OS system fonts (`parley 0.14` Arabic/CJK/Emoji shaping) and `taffy 0.16` flexbox/grid on desktop/server/Module B, Module A receives **shaped `GlyphRunSpan` / `Tier0VectorScene` outline packets or `Vello` vector paths** over `ModuleBSceneDelta`—never substituting browser `fillText` (`DIR-01`). For pure-ASCII/Latin/Hebrew/MathML `vux-font` screens, Module A computes layout and glyphs locally with `0` worker or server round-trips.

### 4.3 Bidirectional Canvas <-> `VUX-DSL` v2 <-> `VuxScreenGraph` AST Bridge

Resolves `VUX-STRESS-04` (`UiTree::from_dsl_world` vs `VectorUxTestVm` divergence) and enables lossless round-trip visual/code editing:

1. **Canonical Single-Source IR (`crates/vux-dsl/src/ast_patch.rs` `[PLANNED]`):**
   - Every `NodeDecl` and `PropAssign` in `vux_dsl::ast::DslDocument` already tracks `vux_dsl::diagnostics::Span { byte_start, byte_end, line, col, end_line, end_col }`. Compiler emission (`compile_dsl`) attaches deterministic `SourceNodeId(u64)` + `SourceOrigin::{DirectSpan, ComponentCallSite, SaltCellGrid, ComputedExpr}` `[PLANNED]` onto every emitted `ScreenNode` in `VuxScreenGraph` (`SCHEMA_VERSION = 2` `[PLANNED]`) and every `Entity` in `RuntimeWorld`.
   - Also adds multi-file `.vuxdsl` `import "path.vuxdsl"` `[PLANNED]` resolution in `crates/vux-dsl/src/{lexer.rs, parser.rs, ast.rs, compiler.rs}` with cycle/depth guards (`MAX_DSL_IMPORT_DEPTH = 16`, `MAX_DSL_IMPORT_FILES = 64`).
2. **Forward Path (`DSL -> VuxScreenGraph -> RuntimeWorld -> UiTree`):**
   - Unify `RuntimeWorld::from_bundle` and `UiTree::from_dsl_world` (`crates/vux-runtime/src/scene.rs`) so all `RuntimeWorld` nodes, reactive `state` bindings, `GlobalNavigationFsm` routes, 5-tier `ScopeStore` context menus, and `Modal` stacks lower identically into `UiTree` AND expose identical analytical bounding/contrast/occlusion equations to both `VectorUxTestVm` and `GenUiVerificationGate`.
3. **Reverse Path (`Canvas Drag / Inspector Edit -> Provenance-Guarded Span-Preserving AST Patch`):**
   - Canvas manipulations (`Move`, `Resize`, `SetFillOklch`, `SetRadius`, `SetGap`, `AddChild`, `ReorderFractional`, `SnapBlockOp`) emit typed `AstEditOp` commands keyed by `SourceNodeId`.
   - `apply_ast_edit(&str, &DslDocument, &AstEditOp) -> Result<Vec<TextEdit>, DslDiagCode>` (`DslDiagCode` `[PLANNED]`) inspects `SourceOrigin`:
     - `DirectSpan`: patches **only** the minimal `(byte_start..byte_end)` span of the affected property or inserts a formatted property line preserving user comments, indentation, and formatting.
     - `ComponentCallSite`: redirects visual edits to the component invocation arguments or requires explicit `detach_component: true` before expanding inline.
     - `SaltCellGrid`: maps grid-cell reorder/label edits to `SaltCell` row/col spans while rejecting pixel `Move`/`Resize` unless promoted to explicit `screen` layout (`DslDiagCode::SaltGridLayoutLocked`).
     - `ComputedExpr` / `$token` binding (e.g., `$col_x + 12`): refuses silent overwrites (`DslDiagCode::TokenBindingProtected` / `ComputedExprLocked`) unless the user explicitly confirms `detach_token: true`.
   - Incremental re-lex + re-parse + retained `VuxScreenGraph` re-projection executes in **`< 5.0 ms`** on Module A `wasm32` (`NFR-DSL-01`).

### 4.4 Live `vux-genui` Authoring Studio & Verification Gate Closure (`VUX-STRESS-01`)

- **Closing `GenUiVerificationGate` Bypasses & `AguiStreamSession` Split-Brain (`crates/vux-genui/src/`):**
  1. Enforce a private-constructor sealed wrapper `VerifiedUiSurface` (`[PLANNED]` in `crates/vux-genui/src/gate.rs`) so `vux-runtime` / `VUX-Studio` GenUI previewers **cannot** render an `A2uiSurface` without obtaining a `VerificationGateResult::Approved { receipt, .. }` proof (`VerifiedSurfaceReceipt`).
  2. Eliminate `AguiStreamSession` split-brain by routing `STATE_SNAPSHOT` and RFC 6902 `STATE_DELTA` JSON-Patches atomically into `A2uiSurfaceRegistry` inside a single `AguiSessionTransaction`—rolling back both data model and surface revision if `apply_json_patch` or `GenUiVerificationGate` fails (`100%` transactional consistency).
  3. Add interactive `VUX-Studio` GenUI Inspector (`[PLANNED]`): live A2UI v1.0 adjacency graph view, `dataModel` JSON-Pointer watcher, AG-UI chunk scrubber, MCP Apps `ui://` Draft 2020-12 schema exporter, and automatic `GenUiRepairFeedback.repair_prompt` dispatch + one-click re-verify loop.

### 4.5 DX & Target Parity Seams (`vscode-vux-dsl`, `vux-desktop`, `vux-thumb-harness` / `flipper/`)

- **VS Code Extension (`extensions/vscode-vux-dsl/` `[EXISTING]` -> Local + SaaS Attach):**
  - Keep existing stdio transport (`vux dsl lsp` via `crates/vux-cli/src/dsl_lsp.rs`) for local zero-config editing; add `--ws-attach <wss://...>` / HTTP-SSE bridge option in `extensions/vscode-vux-dsl/src/extension.js` (`[PLANNED]`) and `vux dsl lsp --studio-sync` so VS Code edits, diagnostics, and live `VUX-Studio` canvas selections synchronize in real time (local loopback or authenticated SaaS workspace).
- **Experimental Desktop Parity (`crates/vux-desktop/` `[EXISTING]`):**
  - Add `--screen <file.vux|file.vuxdsl>` loader mode (`[PLANNED]`) to `crates/vux-desktop/src/main.rs` so `VuxScreenGraph` / `.vuxdsl` screens authored in `VUX-Studio` render directly on Linux `/dev/fb0` and `--tty` Braille with `0` external crates and `0 B` Z-buffer.
- **ARMv6-M & Flipper Zero Parity (`crates/vux-thumb-harness/`, `flipper/vectorux_showcase/` `[EXISTING]`):**
  - Preserve `q16_class1a_core <= 32,768 B` Flash (`25,896 B` baseline), `0` `__aeabi_d*`/`__aeabi_f*`/`__rust_alloc*`, and `<= 16,384 B` `.bss` (`1,040 B` baseline).
  - Remediate `VUX-STRESS-07` in `flipper/vectorux_showcase/vux_showcase.c` and `vux-render::export_flipper_c_source` (`[PLANNED]`): replace any blocking `FuriWaitForever` message-queue calls with bounded timeout polling (`<= 100 ms`), wire real `vux-font` Mode 1 fixed-point stroke glyphs, and add live `PhysicalOled` (`128x64`) preview + `.c`/`.fam` export in `VUX-Studio`.

### 4.6 Multi-Domain & All-5-Target Authoring/Export Matrix

| Target Domain / Backend | Authoring & Live Preview in `VUX-Studio` | Deterministic Export Artifact(s) | Automated Parity & Gate Checks |
|---|---|---|---|
| **1. `web`** (`vux-web`) | 8-col responsive grid (`xs..xl`), `FormModel`/`WizardFsm`, `AppUi` pure-vector WebGL2/SVG preview | Pure-vector `svg_path` (`0 <text>`, `0 <image>`), `canvas2d_js`, `webgl2_sdf` + `wasm32` bundle (`0` DOM UI) | `vux demo web --svg`, `verify_semantic_grid`, WCAG AA `>= 4.5:1`, `>= 24x24 px` SC 2.5.8 |
| **2. `viz3d`** (`vux-viz3d`) | Interactive 3D math plot, `VUXB`+Stiefel `50k` LOD point cloud, live `StreamingRingBuffer` telemetry | `.vuxb`, `.vuxs`, `.vux` SoR, headless PNG (`vello_cpu`/`wgpu`), wireframe X-ray | `vux demo viz3d --mode bigdata --dataset-size 50000`, `Stiefel` ortho `<= 1e-11`, `< 8.33 ms` |
| **3. `present3d`** (`vux-present3d`) | 3D slide constellation graph, `6-DOF` `CameraTrajectory` timeline, `K-P-4` motion toggle, embedded live widgets | Canonical `.vux` + `PresentronDeck` JSON, deterministic frame PNGs & X-Ray captures | `vux demo present3d`, `REACH-1`/`REACH-2`, `K-P-4` `Still` `parallax == 0.0` |
| **4. Desktop** (`vux-runtime` + `vux-desktop`) | Live `DslApp` / `VuxApp` preview + `AccessKit` role inspector + `RenderMode::Wireframe` | Native binary / `.vuxdsl` + `.vux` bundle, `vux run` snapshot, `vux-desktop` `/dev/fb0` frame | `vux run --snapshot`, `AppTestHarness`, `AccessKit` role/name audit, `< 8.33 ms` |
| **5. Embedded / Physical** | Live `128x64` 1-bit OLED, `80x24` Braille TTY, `640x480` HPGL-2 simulator panes with `ScreenDiagnosticsQ16` | `.pbm` P4 (`1,034 B`), Braille PTY (`<= 8,192 B`), HPGL-2 `.hpgl`, Flipper Zero `vux_showcase.c` + `application.fam` | `vux sim run`, `vux sim export-flipper`, `vux audit-elf` (`<= 32,768 B` Flash, `0` float/alloc) |

---

## Section 5 — Local & SaaS Execution Parity, Deployment Topology & Tenancy Model

### 5.1 Justified Hybrid Topology & Tenancy Recommendation

- **Recommended Architecture: Client-Authoritative Deterministic Compute + Edge-Terminated Stateless Control Plane + Capability-Sandboxed Export Workers.**
  1. **Why Client-Authoritative Compute Fits VectorUX:** Unlike Penpot (which runs heavy Clojure/JVM + PostgreSQL logic remotely) or Figma (which originally ran C++/Emscripten for WebGL), VectorUX's entire compiler (`vux-dsl`), equation verifier (`VectorUxTestVm`), SoR validator (`VuxScreenGraph`), and vector renderer (`vux-render`) already compile to a **`0`-import `4.98 MB` `wasm32` kernel** with **100% bit-exact SHA-256 parity** against native `x86_64` (`proofs/cross_isa/wasm32_parity.json`). Therefore, interactive editing, syntax checking, layout solving, equation testing, and 60–120 FPS rendering execute **locally on the user's CPU/GPU** in both Local Mode and SaaS Mode—zero server round-trip latency during editing and zero GPU rendering cost on SaaS servers.
  2. **Local Mode (`vux platform` `[PLANNED]` / evolved `vux serve` + `vux run`):**
     - Single zero-unsafe binary listening strictly on `127.0.0.1` (`serve.rs` DNS-rebinding & path-confinement hardening retained).
     - Stores projects locally under `.vuxproj/` (`[PLANNED]`) + `.numberone/` SHA-256 hash-chained event logs + plain-text `.vuxdsl` / `.vux` / `.vuxb` files.
     - Bridges local `extensions/vscode-vux-dsl` (`vux dsl lsp`) and native `winit` desktop preview windows (`vux run`) with zero network/cloud requirement.
  3. **SaaS Mode (3-Layer Boundary Architecture):**
     - **Edge Multiplexer & TLS 1.3 Boundary:** Hardened reverse-proxy/edge gateway terminates TLS 1.3 (`RFC 8446`) + HTTP/2 (`RFC 9113`) + long-lived RFC 6455 WebSocket & SSE fanout, enforcing IP rate limits and `Origin` validation, and forwarding short-lived, bounded HTTP/1.1 RPCs (supporting bounded streaming `Transfer-Encoding: chunked`) to stateless Rust control-plane pods. (If standalone single-binary high-concurrency WS is enabled without an edge gateway, `polling`/`mio` is isolated behind an explicit `ADR-19` feature gate.)
     - **Control Plane & Sync Relay (`crates/vux-platform` `[PLANNED]`, `#![forbid(unsafe_code)]`, `0` ext crates in protocol/LWW core):** Verifies Ed25519 capability tokens (public key only), enforces RBAC, coordinates one-logical-actor-per-active-project LWW delta ordering, and persists `.vuxproj/` WAL + object-store snapshots.
     - **Sandboxed Export & Toolchain Runners (WASI Preview 2 + Firecracker MicroVMs):** Heavy or untrusted server-side batch jobs execute outside the control plane: deterministic pure-compute tasks run in **WASI Preview 2** default-deny capability sandboxes (`wasi.dev`), while native CLI/toolchain/GPU-software jobs (`thumbv6m` ELF, `vux-runtime` PNG) execute in ephemeral **Firecracker microVMs** (`firecracker-microvm.github.io`) booted from an immutable `~1.2 GiB` SquashFS rootfs (`rustc 1.89` + `thumbv6m-none-eabi` + `rust-lld` + Lavapipe/SwiftShader) via a snapshot-restore warm pool (`<= 125 ms` restore, strict cgroups, `0` outbound NIC).

### 5.2 Project / SoR Persistence, Multiplayer Sync & Schema Evolution

- **On-Disk & SaaS Project Format (`.vuxproj/` + `.numberone/` `[PLANNED]`):**
  - `project.toml`: Project ID, tenant ID, target matrix, `conformance_tier`, schema versions (`screen_sor_version`, `dsl_version`, `bundle_version`).
  - `src/*.vuxdsl` & `screens/*.vux`: Git-friendly declarative DSL and canonical `VuxScreenGraph` JSON.
  - `wal/events.ndjson.zst` (or append-only hash-chained `wal/seq_<N>.log` in pure Rust): Every mutation appends `{ seq, prev_sha256, client_id, local_seq, actor_id, kind: "sor.op" | "dsl.patch" | "genui.receipt", payload, hmac_or_sig }` linked directly into `.numberone/stream/` when attached.
- **Multiplayer Sync Protocol (Adopted from Figma Primary Architecture):**
  - **Property-Level LWW Registers:** Document state maps `(ObjectId, PropKey) -> (ServerSeq, Value)`. Concurrent edits to distinct properties (`fill` vs `x`) merge cleanly; edits to the same property resolve deterministically by authoritative `ServerSeq`.
  - **Offline-Safe IDs & Cycle-Free Tree:** New nodes receive `(ClientId, LocalCounter)` deterministic IDs; layer order uses arbitrary-precision **fractional indexing** strings (rebalancing only when key length `> 64 B`); server rejects reparenting operations that create ancestor cycles before committing `ServerSeq`.
  - **Per-User Multiplayer Undo/Redo (Incl. Structural `DeleteNode` & `Reparent`):** Each client stores `{ forward_op, inverse_op, touched_props, tombstone_subtree }`; on Undo, the client rewrites property inverses against intervening remote edits to `(ObjectId, PropKey)` without reverting teammates' work. For structural edits (`DeleteNode`, `Reparent`), deletions record a deterministic `Tombstone(ObjectId, SubtreeSnapshot, ParentId)` so Undo resurrects nodes only if `ParentId` is still live (else attaches to nearest surviving ancestor or rejects cleanly), and `Reparent` inverse operations run an authoritative `is_ancestor(new_parent, node)` DAG-cycle check before commit.
- **Schema Versioning, Forward Migration & Mixed-Client Rollback Rules (`VuxScreenGraph v1 -> v2` & `.vuxbundle`):**
  - `SCREEN_SOR_SCHEMA_VERSION` advances from `1` (`crates/vux-render/src/screen_sor.rs:1` `[EXISTING]`) to `2` `[PLANNED]` adding `source_node_id`, `fractional_order`, `conformance_tier`, and `bsp_occlusion_bound`.
  - **Negotiation & Migration:** On project load or WebSocket handshake (`HELLO { client_schema, supported_range }`), `v1` files deterministically forward-migrate in memory via pure function `migrate_sor_v1_to_v2(&VuxScreenGraphV1) -> Result<VuxScreenGraphV2, VuxError>` (preserving canonical `v1` backup `pre_migration_v1.vux.bak` on disk).
  - **Mixed-Version Rejection / `.vuxbundle` `v2 -> v1` Downgrade Rule:** SaaS WebSocket sync **rejects** (`409 Conflict` / `ERR_SCHEMA_MISMATCH`) any client whose `client_schema < project.min_supported_schema` or `> server_max_schema` before applying any delta—preventing silent field stripping. Importing or opening a `v2` `.vuxbundle` in a `v1`-only runtime fails deterministically with `ERR_BUNDLE_DOWNGRADE_UNSUPPORTED` unless explicitly exported via `vux bundle export --compat-export-v1` (which strips `v2`-only metadata and tags the bundle `downgraded_from_v2: true`). If a local migration fails `validate()`, the atomic transaction aborts and preserves the untouched `v1` file.
- **Crash & Partial-Failure Recovery:**
  - **Local Atomic Persistence:** Write to `<file>.tmp.<pid>.<seq>`, `flush()` + `sync_all()`, then atomic `rename()` over target (`AppStorage` pattern in `vux-runtime/src/io.rs`); stale `*.tmp.*` files are swept on startup after verifying WAL hash-chain integrity (`verify_wal_chain()`).
  - **Idempotent Delta Replay:** Clients include `(client_id, local_seq)` on every `WsTxDelta`; the sync relay deduplicates already-committed `(client_id, local_seq)` pairs across reconnects.
  - **Export Job Dead-Letter & Reap Semantics:** SaaS worker jobs carry a lease (`lease_expires_utc`, `heartbeat_seq`, `attempt_count <= 3`, `max_wall_ms`). A background reaper transitions expired leases back to `Queued` up to `3` attempts, then moves poisoned/OOM inputs to `DeadLetter` with structured diagnostic error codes—never leaking zombie microVMs or partial temp files.

### 5.3 Auth, RBAC, Quotas, Operator Diagnostics & `.vuxbundle` Export/Sync

- **Authentication & RBAC:**
  - Local Mode: Single-operator loopback session token (clean-room HMAC-SHA256 via `vux_math::Sha256Hasher` + `Set-Cookie` + CSRF/CSWSH `Origin` check; zero external accounts required).
  - SaaS Mode: Dedicated Auth service signs short-lived (`<= 15 min`, `±30 s` clock-skew tolerance) asymmetric **Ed25519 (`RFC 8032`)** capability tokens carrying `{ kid, jti, token_epoch, sub, tenant_id, workspace_id, role, iat, exp }`. Control-plane and edge nodes hold **only** public verifying keys (rotated by `kid`) and check `jti` deny-list / `token_epoch` revocation so compromised worker pods can never forge `Owner` tokens and role demotions/logouts take effect immediately.
  - **4 RBAC Roles:** `Owner` (billing/delete/RBAC/keys), `Editor` (read/write DSL/SoR/export), `Viewer` (read-only + wireframe/inspect), `Agent` (scoped strictly to GenUI A2UI/AG-UI proposals routed through `GenUiVerificationGate` — zero direct arbitrary file overwrite).
- **Per-Tenant Quotas & Operator Diagnostics:**
  - Enforced quotas per tenant tier: `max_projects`, `max_storage_bytes`, `max_ws_conns_per_project`, `max_dsl_bytes` (`256 KiB` default, `1 MiB` Pro), `max_splats_per_scene`, `max_export_jobs_concurrent`, `max_export_cpu_ms`.
  - **Extended `/api/health`, `/api/ready`, `/api/metrics` (`serve.rs` evolution `[PLANNED]`):** JSON telemetry exposing `status`, `schema_versions`, `active_ws_conns`, `queued_export_jobs`, `dead_letter_jobs`, `wal_last_seq`, `wal_head_sha256`, `tenant_quota_utilization`, and `conformance_mode`.
- **Workspace Export & Sync Workflows (`.vuxbundle`):**
  - Deterministic, content-addressed `.vuxbundle` archive (`[PLANNED]`, canonical sorted-entry uncompressed or bounded-gzip tar/zip with explicit `MAX_UNCOMPRESSED_BYTES` & path-traversal rejection): contains `manifest.json` (SHA-256 of every entry), `src/*.vuxdsl`, `screens/*.vux`, `genui/*.a2ui.json`, and target exports (`svg/`, `hpgl/`, `flipper/`, `wasm32/`, `junit.xml`). Supports `vux bundle export|import|diff|push|pull` for seamless Local <-> Git <-> SaaS <-> CI/CD round-trips.

---

## Section 6 — Phased Production Implementation Roadmap (`P0`..`P7`)

Every phase below defines an acyclic dependency DAG, explicit `[EXISTING]` / `[PLANNED]` crate & file targets, machine-checkable acceptance criteria with numeric/boolean thresholds, `DIR-06` living whitepaper/portal sync gates, and at least one **negative-control** verification assertion.

```
[P0: Stress & Hygiene Closure]
   ├──> [P1: Unified SoR <-> DSL v2 AST Bridge + GenUI Gate Seal]
   │       ├──> [P2: Multi-Domain Studio Panes + All-5-Target Live Exporters]
   │       │       └──> [P3: Converged Pure-Vector VUX-Studio Workbench + 0-Import Ring-Buffer ABI]
   │       │               ├──> [P4: Local Platform Daemon (.vuxproj WAL + .vuxbundle + VSCode/Desktop/Flipper)]
   │       │               │       └──> [P5: SaaS Sync Relay (LWW + Auth/RBAC + Health + Schema v1->v2)]
   │       │               │               └──> [P6: Sandboxed SaaS Runners (WASI/MicroVM + Quotas + Adversarial Hardening)]
   │       │               │                       └──> [P7: Full E2E Parity + DIR-06 Whitepaper & Portal Seal]
```

### Phase `P0` — Foundation Gate: Close `VUX-STRESS-01..07` & Crew Remediation Gate (`[COMPLETE]`)
- **Completion Receipt:** `584 passed, 0 failed, 1 ignored` across `95` release test binaries; `0` `\beval\s*\(` hits; `cargo clippy --workspace --all-targets -- -D warnings` exit `0`; `live_dashboard_1000 --bench-frames 60`: `gpu_p95 = 7.62 ms` (`< 8.33 ms`), `cpu_p95 = 6.88 ms` (`< 16.67 ms`), `z_buffer_bytes = 0`; `ADR-13`/`ADR-14` `12/12 PASS`; `verify_wasm32_parity.mjs` `9/9` + `verify_wasm32_stress_1000.mjs` `9/9` (`WASM_ERR_OOM = -12`, `0` imports); `audit_thumbv6m_elf.py` `15/15` (`q16_class1a_core = 25,895 B`, `with_font` excl. ROM = `32,632 B <= 32,768 B`); `VUX-STRESS-01..06` resolved (`VUX-STRESS-07` code fixes closed; external host Lean 4.14.0 `lake` & `distro/` tracked openly).
- **Prerequisites:** Baseline `cd6e352` (`574 passed, 0 failed, 1 ignored` across `95` binaries; `vux-wasm-shim` `cargo check` exit `0`; `verify_wasm32_stress_1000.mjs` `8/8 [PASS]`); `target/.cargo-lock` free of sibling builds.
- **Exact Targets:**
  - `[EXISTING]` `crates/vux-math/src/{curve.rs, kinematics.rs}`, `crates/vux-render/src/rgb_raster.rs`, and workspace `.eval(...)` call-sites (rename `fn eval` definitions and `.eval(...)` call-sites -> `evaluate_*` to clear `\beval\s*\(` gate).
  - `[EXISTING]` `crates/vux-genui/src/{gate.rs, agui.rs}` (close `GenUiVerificationGate` bypasses & `AguiStreamSession` transactional split-brain — `VUX-STRESS-01`).
  - `[EXISTING]` `crates/vux-runtime/src/{layout.rs, renderer.rs, scene.rs, text_edit.rs, http_sse.rs}` + `crates/vux-runtime/examples/live_dashboard_1000.rs` (harden `TextBuffer`/IME/clipboard edge cases — `VUX-STRESS-02`; fix `StdHttpClient::stream_sse` incremental `\n\n` event yielding on chunked HTTP streams; optimize `TaffyLayoutEngine` dirty-subtree caching + `ScrollView` virtualization + warm incremental GPU `wgpu` compositing for `< 8.33 ms` `120 FPS` and warm CPU `vello_cpu` `< 16.67 ms`, down from `44.88 ms`, with `[PLANNED]` `--bench-frames <N>` benchmark flag — `VUX-STRESS-03`; unify `UiTree::from_dsl_world` with `VectorUxTestVm` & CLI/LSP/Serve edition seams — `VUX-STRESS-04`).
  - `[EXISTING]` `crates/vux-render/src/{rgb_raster.rs, screen_sor.rs}`, `crates/vux-bsp/src/{vuxb.rs, render_bsp.rs}` (wire `CONTRA-04` `sdf_feather`, fix `Q16` contour & `VUXB` mixed-scale lossy mode — `VUX-STRESS-05`; document/enforce `BspOcclusionBound` + planar clipping for curved SDFs — `VUX-STRESS-06`).
  - `[EXISTING]` `flipper/vectorux_showcase/vux_showcase.c`, `crates/vux-render/src/hardware_sim.rs` (`export_flipper_c_source`), `crates/vux-font/src/{lib.rs, metrics.rs}` (replace `FuriWaitForever`, wire Mode 1 glyph scripts — `VUX-STRESS-07`), `formal/` (Lean 4.14.0 CI verification where `lean` is installed or explicit CI container gate).
- **Deliverables:**
  - `P0.1`: Zero `\beval\s*\(` regex hits across `crates/` + clean `cargo test --workspace --release -j 8` + incremental `StdHttpClient::stream_sse` chunked parsing.
  - `P0.2`: `VerifiedUiSurface` sealing `GenUiVerificationGate` + atomic `AguiSessionTransaction`.
  - `P0.3`: `live_dashboard_1000` warm incremental GPU `wgpu` frame pacing `< 8.33 ms` (`> 120 FPS`) and warm CPU `vello_cpu` pacing `< 16.67 ms` (`> 60 FPS`, down from `44.88 ms`).
  - `P0.4`: Unified `UiTree::from_dsl_world` + `VectorUxTestVm` parity + Flipper bounded-wait export via `hardware_sim::export_flipper_c_source` & `vux-font`.
- **Automated Verification & Thresholds:**
  - `python scripts/audit_workflows.py` -> exit `0` + `0` occurrences of `\beval\s*\(` in `crates/`.
  - `$env:CARGO_BUILD_JOBS="8"; cargo test --workspace --release -j 8` -> exit `0`, `0` failures (`>= 574` tests).
  - `cargo run --release -p vux-runtime --example live_dashboard_1000 -- --bench-frames 60` (`[PLANNED]` flag) -> `gpu_p95_frame_ms < 8.33` (`wgpu`), `cpu_p95_frame_ms < 16.67` (`vello_cpu`), `z_buffer_bytes == 0`.
  - `cargo run --release -p vux-cli -- verify-adrs --out-dir proofs/adr --adr 13,14` -> exit `0`, `all_passed == true`.
- **Negative Controls (Mandatory):**
  - Inject an unverified `A2uiSurface` with `12x12 px` button (`< 24x24 px`) and `1.5:1` contrast directly into `AguiStreamSession` -> **must return `Err` / `VerificationGateResult::Rejected` and render `0` frames**.
  - Pass `VUXB` mixed-scale (`1e-6` + `1e6`) dataset -> **must stay within RMSE tolerance (`<= 1e-4` normalized) and reject `NaN`/`Inf`**.

### Phase `P1` — Bidirectional `VUX-DSL` v2 <-> `VuxScreenGraph` AST Bridge & `v2` SoR Schema (`[COMPLETE]`)
- **Completion Receipt:** `590 passed, 0 failed, 1 ignored` across `96` release test binaries (`vux-render` v2 schema + `fractional_index_for_ordinal`/`fractional_index_between` + `migrate_sor_v1_to_v2`; `vux-dsl` `ast_patch.rs` all 8 `AstEditOp`s + provenance locks + cycle/depth/file-cap `.vuxdsl` imports); `200+`-line incremental edit+recompile `< 2.0 ms` (`x86_64`) and `1.634 ms` (`< 5.0 ms`, `wasm32` O(1) coalescing segregated free-list, `imports=0`); `vux screen migrate` + `validate` verified across all `4` presets (`schema_version: 999` rejected `exit=1`); `verify_wasm32_parity.mjs` `9/9` + `verify_wasm32_stress_1000.mjs` `9/9` + `verify_dsl_cross_isa.mjs` `100%` + `audit_thumbv6m_elf.py` `15/15` (`25,895 B` core, `32,632 B` excl. ROM).
- **Prerequisites:** `P0` complete.
- **Exact Targets:**
  - `[EXISTING]` `crates/vux-render/src/screen_sor.rs` (`SCREEN_SOR_SCHEMA_VERSION = 2`, `source_node_id`, `fractional_order`, `conformance_tier`, `bsp_occlusion_bound`, deterministic `migrate_sor_v1_to_v2`).
  - `[PLANNED]` `crates/vux-dsl/src/ast_patch.rs` (`SourceOrigin::{DirectSpan, ComponentCallSite, SaltCellGrid, ComputedExpr}`, span-preserving `AstEditOp` -> `Vec<TextEdit>`, `$token` protection, `0` external deps, `#![no_std]` + `alloc`).
  - `[EXISTING]` `crates/vux-dsl/src/{lexer.rs, parser.rs, ast.rs, diagnostics.rs, compiler.rs, runtime.rs, vm.rs}` (track `SourceNodeId`, `internal_blocking_stalls` real instrumentation; add `[PLANNED]` `DslDiagCode` and `[PLANNED]` `.vuxdsl` `import` parsing + canonical cycle/depth cap `MAX_DSL_IMPORT_DEPTH = 16`, `MAX_DSL_IMPORT_FILES = 64`).
- **Deliverables:**
  - `P1.1`: Deterministic `v1 -> v2` `VuxScreenGraph` forward migration preserving `validate()` and canonical SHA-256.
  - `P1.2`: Span-preserving `AstEditOp` patcher supporting `Move`, `Resize`, `SetFillOklch`, `SetGap`, `SetText`, `ReorderFractional`, `AddNode`, `DeleteNode`, `SourceOrigin` provenance rules, plus `[PLANNED]` cycle-safe `.vuxdsl` `import` compilation.
- **Automated Verification & Thresholds:**
  - `cargo test --release -p vux-dsl -p vux-render -j 8` -> exit `0`; round-trip `compile_dsl -> apply_ast_edit -> recompile` preserves `100%` of unchanged comments/tokens and completes 200-line incremental recompile in `< 2.0 ms` (`x86_64`) / `< 5.0 ms` (`wasm32`).
  - `vux screen validate` on all `4` presets migrated `v1 -> v2` -> `0` errors.
- **Negative Controls (Mandatory):**
  - Attempt `AstEditOp::SetFillOklch` on a node bound to `$tokens.primary` without `detach_token: true` -> **must return `Err(DslDiagCode::TokenBindingProtected)` (`[PLANNED]`) and leave source bytes unchanged**.
  - Attempt `AstEditOp::Move` on a `SourceOrigin::SaltCellGrid` node or feed cyclic `.vuxdsl` `import "a.vuxdsl"` <-> `import "b.vuxdsl"` (`depth > MAX_DSL_IMPORT_DEPTH = 16`) -> **must reject deterministically (`Err(DslDiagCode::SaltGridLayoutLocked)` / `Err(DslDiagCode::ImportCycleDetected)`) with `0` source corruption**.
  - Feed `schema_version: 999` or cyclic reparenting `A -> B -> A` to `VuxScreenGraph::validate()` -> **must reject with `Err(VuxError::InvalidFormat)`**.

### Phase `P2` — Multi-Domain Studio Panes (`vux-genui`, `web`, `viz3d`, `present3d`, Embedded) `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** `crates/vux-studio-core` added as 16th workspace crate (`#![forbid(unsafe_code)]`, `6/6` tests in `p2_multidomain_verification.rs` + all domain/CLI tests passing, `0` clippy warnings): live `GenUiInspectorSession` (A2UI tree summary, AG-UI RFC 6902 timeline, MCP Apps `ui://` + Draft 2020-12 schema, one-click `GenUiVerificationGate` repair loop fixing `TouchTargetBelow24px`/`TextOverflow`/`ContrastBelowWcagAa`/`NonTextContrastBelow3To1`/`MissingAccessibleName`/`INV-SPLAT-04` while strictly refusing `INV-SPLAT-02` & `NaN` camera with `0` triangles), `vux demo <web|viz3d|present3d> --svg --wireframe` (`0 <text`, `0 <image`, `0 B` Z-buf), `vux demo export-all` (`14` artifacts across all 5 targets), `vux sim run --all --json` (`13/13` hardware profiles `z_buffer_bytes == 0`), `audit_thumbv6m_elf.py` (`15/15`, `q16_class1a_core = 25,895 B`), `R-09` cross-target escaping, and isolated `Present3D` `REACH-1` negative control verified.
- **Prerequisites:** `P1` complete.
- **Exact Targets:**
  - `[PLANNED]` `crates/vux-studio-core` (Tier 2/3 `std` crate bridging `vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`, `vux-genui`, and `vux-render` without polluting Ring-0 `TIER0_KERNEL_CRATES` or `#![no_std]` `vux-wasm-shim`).
  - `[EXISTING]` `crates/vux-cli/src/{screen_cmd.rs, demo_cmd.rs, library_cmd.rs}` (unified export subcommands for all `5` target backends + `[PLANNED]` `vux sim run --all --json` aggregate runner in `library_cmd.rs`).
- **Deliverables:**
  - `P2.1`: Live `vux-genui` authoring inspector (A2UI v1.0 tree, AG-UI JSON-Patch timeline, MCP Apps `ui://` schema export, `GenUiVerificationGate` one-click repair loop).
  - `P2.2`: Unified preview/export pipelines for `web`, `viz3d`, `present3d`, desktop, and embedded (`PhysicalOled`, `PhysicalBraille`, `PhysicalPlotter`, Flipper `.c`).
- **Automated Verification & Thresholds:**
  - `cargo test --release -p vux-genui -p vux-semantic -p vux-web -p vux-viz3d -p vux-present3d -p vux-studio-core -j 8` -> exit `0`.
  - `vux demo <web|viz3d|present3d> --svg <out.svg> --wireframe` -> `0 <text`, `0 <image`, `z_buffer_bytes == 0`.
  - `vux sim run --all --json` (`[PLANNED]` flags) + `crates/vux-thumb-harness/audit_thumbv6m_elf.py` -> `q16_class1a_core <= 32,768 B` Flash, `0` `__aeabi_d*`/`__aeabi_f*`/`__rust_alloc*`.
- **Negative Controls (Mandatory):**
  - Submit an A2UI surface with `SplatView` exceeding `MAX_CLASS3_SPLATS` or `NaN` camera coordinates -> **`GenUiVerificationGate` must reject with `INV-SPLAT` diagnostic and `0` rendered triangles**.
  - Submit a `vux-present3d` slide graph with an unreachable isolated node -> **`SpatialGraph` / `PresentronSlideGraph` `REACH-1` must fail deterministically**.

### Phase `P3` — Converged Pure-Vector `VUX-Studio` Workbench, Dual-WASM & `0`-Import Ring-Buffer ABI `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** Converged 7-pane `WorkbenchLayout` + `render_workbench_frame` (`vux-render`/`vux-dsl`), Module A `crates/vux-wasm-shim/src/workbench_abi.rs` (`4,941,262 B`, `imports == 0`, `64` exports, `256 KiB` linear-memory TLV ring buffers, retained session with `0` `arena_reset(0)` full re-parses), Module B `crates/vux-studio-compat-wasm` (`581,925 B`, `imports == 0`, `1.56 MiB <= 128 MiB` WebWorker), `studio/vux_studio.html` + `studio/vux_studio_worker.js`, and `studio/verify_unified_workbench_e2e.py` (`proofs/renders/studio_unified_workbench_e2e.json`): `rendered_dom_ui_pixels == 0` (Certified + CompatMode), `depth_bits == 0`, `stencil_bits == 0`, `wasm_120_frame_p99_ms == 3.3 ms <= 16.0 ms`, `incremental_input_p99_ms == 0.1 ms < 5.0 ms`, `frame_120_leak_bytes == 0`, `alloc_10k_stress_leak_bytes == 0`, `frames_500_reparse_delta == 0`, oversized TLV (`> 256 KiB`) & invalid UTF-8 rejected (`-22`, `arena_delta == 0 B`), plus `verify_wasm32_parity.mjs` (`9/9`), `verify_wasm32_stress_1000.mjs` (`9/9`), `verify_dsl_cross_isa.mjs` (`100%`), `verify_studio_e2e.py` (`17/17`), `verify_dsl_ide_e2e.py` (`14/14`), and `audit_workflows.py` passing.
- **Prerequisites:** `P1`, `P2` complete.
- **Exact Targets:**
  - `[EXISTING]` `crates/vux-render/src/studio_app.rs`, `crates/vux-dsl/src/studio_ide.rs` (unified `WorkbenchLayout` + `BuilderMode::{Play, Craft, Engineer}` multi-pane coordinator).
  - `[EXISTING]` `crates/vux-wasm-shim/src/lib.rs` + `[PLANNED]` `crates/vux-wasm-shim/src/workbench_abi.rs` (**Module A** Ring-0 `#![no_std]` `0`-import WASM: replace `FREE_SLOTS = 4096` leak with coalescing segregated free-list, replace stateless `arena_reset(0)` full re-parses with retained `VuxStudioSession` incremental TLV updates, move `.bss` static caps into dynamic arena buffers within `<= 256 MiB`, expose `INBOUND_EVENT_RING` / `OUTBOUND_CMD_RING` preserving all `50` existing exports + `memory`).
  - `[PLANNED]` `crates/vux-studio-compat-wasm` (**Module B** `std` `wasm32` `CompatMode` WebWorker `<= 128 MiB` hosting `crates/vux-studio-core` — or `vux platform` RPC fallback — projecting validated `VuxScreenGraph` deltas into Module A).
  - `[PLANNED]` `studio/vux_studio.html` (pure `<canvas id="vux">` + `<script type="module">` with `CompatMode` OPFS, hidden `<textarea>` / W3C `EditContext` caret-positioned IME, opt-in visually-hidden `ScreenAriaTree` mirror, Clipboard, and WS/WebWorker adapters) + `[EXISTING]` `scripts/audit_workflows.py` (line `305` allowlist/migration for `vux_studio.html` & `CompatMode` IME/ARIA hooks while keeping `studio/index.html` and `studio/dsl_ide.html` regression-clean).
- **Deliverables:**
  - `P3.1`: Converged `VUX-Studio` multi-pane UI (Canvas + DSL + GenUI + Inspector + Timeline + Target Matrix + Problems/Proofs) with `0` rendered DOM UI pixels and `0 B` Z-buffer.
  - `P3.2`: Dual-WASM browser execution (`0`-import Module A `vux_wasm_shim.wasm` linear-memory ring-buffer + Module B `CompatMode` WebWorker) with cross-ISA bit-exact parity.
- **Automated Verification & Thresholds:**
  - `python scripts/audit_workflows.py` -> exit `0` (`0` banned JS/CSS tokens across all `studio/*.html`).
  - `node crates/vux-wasm-shim/verify_wasm32_parity.mjs` & `verify_wasm32_stress_1000.mjs` -> `import_count == 0`, `100%` SHA-256 parity (`x86_64 == wasm32`), `0 B` arena leak across `1,000` widgets.
  - Playwright Chromium E2E (`[PLANNED]` `studio/verify_unified_workbench_e2e.py` + existing `studio/verify_studio_e2e.py` & `studio/verify_dsl_ide_e2e.py`) -> `rendered_dom_ui_pixels == 0`, `depth_bits == 0`, `stencil_bits == 0`, `0` console/page/GL errors, `wasm_120_frame_p99_ms <= 16.0`, `incremental_input_ms < 5.0`, `0 B` 120-frame leak.
- **Negative Controls (Mandatory):**
  - Inject malformed oversized TLV packet (`payload_len > 256 KiB`) or invalid UTF-8 into `INBOUND_EVENT_RING` -> **WASM must drop/error deterministically without panicking/trapping (`arena_delta == 0 B`)**.
  - Stress `WasmReclaimingArena` with `10,000` alloc/free cycles (`> FREE_SLOTS = 4096`) and `500` incremental pointer/keystroke frames -> **must coalesce cleanly with `0 B` linear-memory leak and `0` `arena_reset(0)` full re-parses**.
  - Assert `WebAssembly.Module.imports(mod).length == 0` fails build immediately if any Rust change introduces a host import into Module A (`vux_wasm_shim.wasm`).

### Phase `P4` — Local Platform Daemon, `.vuxproj/` WAL, `.vuxbundle`, VS Code & Hardware Parity `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** `crates/vux-platform` added as 17th workspace crate (`#![forbid(unsafe_code)]`, `0` external crates in protocol/WAL/bundle core; `4/4` tests in `p4_local_platform_verification.rs` + all `vux-cli` & `vux-desktop` `--release` tests passing, `0` clippy warnings): `.vuxproj/` atomic write-temp-fsync-rename store + SHA-256 hash-chained `wal/journal.ndjson` crash recovery `< 50 ms` (`0` corruption after leftover `.vuxtmp` + truncated tail), deterministic `.vuxbundle` codec (`100%` SHA-256 round-trip across `vux bundle export|import|diff|pull`), negative controls blocking `../../etc/passwd` zip-slip & `100 MiB` gzip bomb (`0 B` written to disk) plus live daemon HTTP `Host: evil.example` (`403`), duplicate `Content-Length` (`400`), and CSWSH `Origin: https://evil.example` (`403`, `0` WS upgrades), `vux platform [init|verify-wal]` & `vux bundle <export|import|diff|push|pull>`, VS Code `vuxdsl.syncToStudio` (`node --check` clean + live loopback `PUT /api/files/...` verified), and `vux-desktop --self-test` + `--headless --screen <file.vuxdsl>` (`prims=2`, `z_buf=0B`, malformed DSL exits non-zero).
- **Prerequisites:** `P3` complete.
- **Exact Targets:**
  - `[PLANNED]` `crates/vux-platform` (`#![forbid(unsafe_code)]`, `0` external crates in protocol/WAL/bundle core: `.vuxproj/` store, hash-chained `wal/`, atomic write-temp-rename, bounded streaming `Transfer-Encoding: chunked` codec, strict `Origin` CSWSH guard, `.vuxbundle` codec, `CompatMode` local REST + WebSocket relay).
  - `[EXISTING]` `crates/vux-cli/src/{serve.rs, dsl_lsp.rs, main.rs}` (`[PLANNED]` `vux platform`, `vux bundle`, extended `/api/health`, project CRUD + WS loopback sync).
  - `[EXISTING]` `extensions/vscode-vux-dsl/src/extension.js`, `crates/vux-desktop/src/main.rs`.
- **Deliverables:**
  - `P4.1`: `vux platform` local daemon (`127.0.0.1`) serving converged `VUX-Studio`, `.vuxproj/` hash-chained WAL, and `.vuxbundle` export/import.
  - `P4.2`: VS Code `vscode-vux-dsl` live sync with `VUX-Studio` + `vux-desktop --screen <file.vuxdsl>` parity.
- **Automated Verification & Thresholds:**
  - `cargo test --release -p vux-platform -p vux-cli -p vux-desktop -j 8` -> exit `0`.
  - Crash-recovery simulation (SIGKILL / mid-write `.tmp` file + truncated tail record) -> `verify_wal_chain()` recovers last valid SHA-256 sequence in `< 50 ms` with `0` data corruption.
  - `vux bundle export` -> `vux bundle import` round-trip SHA-256 matches `100%` of project files.
  - `vux-desktop --self-test` & `--headless --screen ...` -> exit `0`, `z_buffer_bytes == 0`.
- **Negative Controls (Mandatory):**
  - Import a crafted `.vuxbundle` containing `../../etc/passwd` zip-slip path or `100 MiB` uncompressed bomb (`> MAX_UNCOMPRESSED_BYTES`) -> **must reject with `400`/`422` and write `0` bytes to disk**.
  - Send HTTP request with non-loopback `Host: evil.example`, duplicate `Content-Length` headers, or `Upgrade: websocket` with mismatched `Origin: https://evil.example` (CSWSH) -> **must return `403` / `400` with `0` WS upgrades**.

### Phase `P5` — SaaS Control Plane, Multiplayer LWW Sync, Ed25519 Auth/RBAC & Schema `v1 -> v2` `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** Added Ring-3 SaaS control plane modules (`auth.rs`, `rbac.rs`, `lww_state.rs`, `ws_sync.rs`, `health.rs`) using vetted `ed25519-dalek` (`RFC 8032`, `0` custom Curve25519, `#![forbid(unsafe_code)]`) + `deploy/edge/` TLS 1.3 (`RFC 8446`) / HTTP/2 (`RFC 9113`) Envoy gateway config. All `3/3` tests in `p5_saas_multiplayer_auth_verification.rs` + `4/4` `P4` tests + `vux-cli` tests passed in `--release` (`0` clippy warnings, `audit_workflows.py` clean): `500`-op two-client concurrent chaos + offline disconnect/reconnect replay converged to bit-identical `VuxScreenGraph` v2 SHA-256 in `< 100 ms`; per-user inverse-delta undo preserved collaborator nodes; ancestor cycle rejected with `ERR_ANCESTOR_CYCLE`; Ed25519 `kid` rotation, `±30 s` clock-skew bounds, `jti` & `token_epoch` revocation verified; `GET /api/{health,ready,metrics}` HTTP `200` valid JSON (`wal_head_sha256`, `active_ws_conns`, `z_buffer_bytes == 0`); negative controls verified `Viewer`/`Agent` `403` on `DELETE /api/projects/:id` & raw writes (`0` WAL mutations), `Agent` valid GenUI accepted (`200`) while `INV-SPLAT-02` rejected (`422`), CSWSH/revoked `jti`/stale `token_epoch` WS upgrades blocked (`403`/`401`, `0` WS sessions), `v1` `HELLO` rejected (`ERR_SCHEMA_MISMATCH`), and `.vuxbundle` `v2 -> v1` downgrade rejected (`ERR_BUNDLE_DOWNGRADE_UNSUPPORTED`, `0` bytes written).
- **Prerequisites:** `P4` complete.
- **Exact Targets:**
  - `[PLANNED]` `crates/vux-platform/src/{ws_sync.rs, lww_state.rs, auth.rs, rbac.rs, health.rs}` (RFC 6455 WebSocket framing, property-LWW + fractional indexing + `DeleteNode`/`Reparent` structural tombstones & `is_ancestor` cycle rejection + per-user undo, asymmetric Ed25519 `RFC 8032` tokens with `kid` key rotation, `jti` + `token_epoch` revocation, `±30 s` clock-skew bounds, `Owner`/`Editor`/`Viewer`/`Agent` RBAC, `/api/health`, `/api/ready`, `/api/metrics`).
  - `[PLANNED]` `deploy/edge/` (Edge Gateway terminating TLS 1.3 RFC 8446, HTTP/2 RFC 9113, and high-concurrency WS/SSE fanout, dispatching short-lived stateless RPCs to `vux-platform` workers; optional `ADR-19` `polling`/`mio` reactor gate only if standalone single-binary high-concurrency WS is enabled).
- **Deliverables:**
  - `P5.1`: Edge WS/SSE multiplexer + stateless control plane + single-writer-per-project sync relay handling concurrent multi-client property/structural edits and offline reconnect replay.
  - `P5.2`: Ed25519 (`RFC 8032`) `kid`/`jti`/`token_epoch` capability auth, 4-role RBAC enforcement, `v1 -> v2` schema negotiation, and operator health endpoints.
- **Automated Verification & Thresholds:**
  - Deterministic two-client chaos harness: `500` concurrent interleaved property/structural edits + disconnect/reconnect replay -> both clients converge to **identical `VuxScreenGraph` SHA-256** in `< 100 ms`; per-user undo reverts only actor's deltas and rejects ancestor cycles.
  - `GET /api/health` & `/api/ready` return HTTP `200` valid JSON schema with `wal_head_sha256` and `active_ws_conns`.
- **Negative Controls (Mandatory):**
  - `Viewer` or `Agent` token attempts direct `DELETE /api/projects/:id` or un-gated surface write -> **must return `403 Forbidden` with `0` WAL mutations**.
  - Send `Upgrade: websocket` with mismatched `Origin` (CSWSH) or revoked `jti`/stale `token_epoch` Ed25519 token -> **must return `403 Forbidden` / `401 Unauthorized` with `0` WS sessions**.
  - Outdated `v1` client connects via WebSocket `HELLO { client_schema: 1 }` to a `min_supported_schema: 2` project, or `.vuxbundle` `v2 -> v1` downgrade import runs without `--compat-export-v1` -> **must reject deterministically (`ERR_SCHEMA_MISMATCH` / `ERR_BUNDLE_DOWNGRADE_UNSUPPORTED`) with `0` partial mutations**.

### Phase `P6` — Sandboxed SaaS Export Runners (WASI / Firecracker), Quotas & Adversarial Hardening `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** Added `worker_pool.rs`, `quota.rs`, `sandbox_wasi.rs`, `microvm_runner.rs`, `asset_fetch.rs` in `crates/vux-platform` (`#![forbid(unsafe_code)]`), hardened `crates/vux-genui/src/a2ui.rs` (`validate_splat_source_uri` scheme/CIDR allowlist), optimized `crates/vux-splat/src/gzip.rs` LZ77 RLE/block copy (`out.resize` / `extend_from_within`), and added `deploy/microvm/firecracker_rootfs.json` (`~1.2 GiB` immutable SquashFS, `0` outbound NICs, `<= 125 ms` snapshot SLA). All `3/3` tests in `adversarial_saas.rs` + `vux-platform` (`10/10`) + `vux-genui` (`15/15`) + `vux-splat` (`9/9`) passed in `--release` (`0` clippy warnings, `audit_workflows.py` clean): worker lease-expiry simulation re-queued `3` attempts and dead-lettered within `<= 2 * lease_ttl_ms` with `0` orphaned sandboxes; per-tenant quota & `R-05` (`2DGS iters <= 256`, `<= 1024`, `viz3d <= 50,000`) enforced; WASI zero-capability (`0` host FS/net, `0 B` Z-buf) & Firecracker zero-NIC invariants verified; all `4/4` mandatory negative controls (72 MiB `.spz` gzip bomb + spoofed-ISIZE variant -> `413`, cyclic `.vuxdsl` import `a <-> b` -> `422`, `50,001`-splat A2UI payload -> `413`, `file://` & `169.254.169.254` / private IPv4/IPv6 / obfuscated SSRF URLs -> `422`) blocked deterministically in `< 100 ms` with `0` host file/network leakage.
- **Prerequisites:** `P5` complete.
- **Exact Targets:**
  - `[PLANNED]` `crates/vux-platform/src/{worker_pool.rs, quota.rs, sandbox_wasi.rs, microvm_runner.rs, asset_fetch.rs}` (bounded job queue, dead-letter & lease reaper, per-tenant quota accounting, WASI Preview 2 capability runner + Firecracker microVM runner using `~1.2 GiB` immutable SquashFS rootfs with `rustc 1.89`, `thumbv6m-none-eabi`, `rust-lld`, Lavapipe/SwiftShader and `<= 125 ms` snapshot-restore warm pool, plus SSRF-hardened `asset_fetch.rs`).
  - `[EXISTING]` `crates/vux-genui/src/a2ui.rs` (`SplatSourceRef::Url` scheme/CIDR/allowlist enforcement).
  - `[PLANNED]` `crates/vux-platform/tests/adversarial_saas.rs` (automated red-team security suite).
- **Deliverables:**
  - `P6.1`: Multi-tenant sandboxed export/render workers (`svg`, `png`, `vuxb`, `thumbv6m` ELF, `VectorUxTestVm` JUnit) with strict RAM/CPU/wall-clock caps and dead-letter reaping.
  - `P6.2`: Per-tenant quota metering and adversarial DoS/SSRF/bomb protection suite.
- **Automated Verification & Thresholds:**
  - `cargo test --release -p vux-platform --test adversarial_saas -j 8` -> exit `0`, `100%` exploit probes blocked.
  - Lease expiry simulation (kill worker mid-job) -> reaper re-queues up to `3` attempts and moves poisoned job to `DeadLetter` within `<= 2 * lease_ttl_ms` with `0` orphaned sandboxes.
- **Negative Controls (Mandatory):**
  - Submit (a) `.spz` gzip decompression bomb (`> 64 MiB` expansion), (b) cyclic `.vuxdsl` `import "a.vuxdsl"` -> `import "b.vuxdsl"`, (c) `50,001`-splat A2UI payload, and (d) `file://` / `169.254.169.254` SSRF URL -> **all 4 must fail deterministically (`400`/`422`/`413`) within `< 100 ms` and `0` host file/network leakage**.

### Phase `P7` — Full Platform E2E Parity & `DIR-06` Living Whitepaper / Portal Seal `[COMPLETE]`
- **Empirical Verification Receipt (`2026-12-21`):** Added reproducible `vux platform verify-e2e --out-dir proofs/platform` generating strictly-LF deterministic proof receipts (`proofs/platform/platform_e2e_parity.json` `9/9` PASS, `e2e_sha256 = e9b91af9b1faf8c7...` & `proofs/platform/adversarial_security_receipt.json` `12/12` PASS, `sec_sha256 = 8fb63410316410d3...`; verified `100%` bit-identical across consecutive live runs), added `proofs/platform` to both `crates/vux-cli/src/whitepaper.rs` and `.numberone/whitepaper.json` sealed ledger directories (`77` sealed files), and verified ALL `P7` gates: `scripts/audit_workflows.py` clean, `cargo clippy --workspace --all-targets -- -D warnings` (`0` warnings across all `17` crates + Rust `1.100.0` `needless_bool` clean), `cargo test --workspace --release` (`607/607` tests, `0` failures), `audit_thumbv6m_elf.py` (`15/15`, `q16_class1a_core = 25,895 B`), `build_docs_site.py` + `verify_docs_site.py` (`29` desktop + `10` mobile routes, `0` HTML DOM UI, `0 B` Z-buffer, `0` errors, `_site/` deleted), `vux whitepaper sync|verify` + `n1 whitepaper sync|verify --json` (`0` drift across `77` sealed files), AND mandatory 1-byte tamper negative control returning non-zero exit (`DRIFT_DETECTED` / `valid: false`) in both `vux` and `n1` before clean byte-exact restoration.
- **Prerequisites:** `P0`–`P6` complete.
- **Exact Targets:**
  - `[EXISTING]` `scripts/build_docs_site.py`, `scripts/verify_docs_site.py`, `docs/whitepaper/VECTORUX_WHITEPAPER.md`, `proofs/ledger_manifest.json`, `README.md`.
- **Deliverables:**
  - `P7.1`: End-to-end local <-> SaaS <-> VS Code <-> 5-target parity proof receipts in `proofs/platform/` `[PLANNED]`.
  - `P7.2`: Full `DIR-06` whitepaper, proof ledger, and GitHub Pages portal synchronization (`0` drift).
- **Automated Verification & Thresholds:**
  - `python scripts/audit_workflows.py` -> exit `0`.
  - `cargo test --workspace --release -j 8` -> exit `0`, `0` failures.
  - `cargo run --release -p vux-cli -- whitepaper sync` && `cargo run --release -p vux-cli -- whitepaper verify` -> exit `0`.
  - `n1 whitepaper sync` && `n1 whitepaper verify --json` -> `drift_count == 0`.
  - `python scripts/build_docs_site.py --doc-dir target/doc --out _site` && `python scripts/verify_docs_site.py --site _site` -> exit `0` (`0` HTML DOM UI, `0 B` Z-buffer, `0` console/HTTP errors; delete `_site/` afterward).
- **Negative Controls (Mandatory):**
  - Tamper `1` byte in any sealed proof JSON under `proofs/` -> `vux whitepaper verify` and `n1 whitepaper verify --json` **must return non-zero exit (`DRIFT_DETECTED`)**.

---

## Section 7 — Adversarial Review & Risk Matrix

An independent adversarial review of this specification identified `12` high-severity failure modes across cryptography, transport, multi-tenancy, vector rendering, and distributed state. All mitigations below are mandatory acceptance invariants in Phases `P0`–`P7`.

| # | Threat / Failure Mode | Concrete Attack / Failure Vector | Mandatory Mitigation & Regression Gate |
|---|---|---|---|
| **R-01** | **Custom TLS 1.3 / Curve25519 Side-Channel Leaks** | Variable-time Rust scalar math or unvalidated X.509 ASN.1 chains expose SaaS server keys or accept forged client certs. | **Never** roll custom TLS 1.3 or Curve25519 in zero-dep core. Terminate TLS 1.3 (RFC 8446) at hardened edge proxy; use asymmetric Ed25519 (`RFC 8032`, auth service signs, stateless pods verify via public key only) with `kid` rotation, `jti`/`token_epoch` revocation, and `±30 s` clock-skew bounds (`P5`); feature-gate Tier-2 `rustls` (`ADR-19`). |
| **R-02** | **HTTP/1.1 Smuggling, CSWSH & WS/SSE Exhaustion** | Dual `Content-Length` + `Transfer-Encoding`, `MAX_CONCURRENT_CONNS = 32` saturation, mismatched-`Origin` CSWSH, or `StdHttpClient::stream_sse` EOF buffering stalls live GenUI/SaaS streams. | Edge terminates H2/WS/SSE fanout into stateless RPCs (`deploy/edge/`) + optional `ADR-19` `polling`/`mio` gate; `vux-platform` enforces single `CL`, bounded streaming `Transfer-Encoding: chunked`, `8 KiB` header cap, `1 MiB` WS frame cap, strict `Origin` CSWSH check (`403`), and `2 s` timeouts; `StdHttpClient::stream_sse` yields per `\n\n` (`P0`/`P4`/`P5`). |
| **R-03** | **WASM32 Arena Leak, Re-Parse Thrashing & Infinite Loop** | `FREE_SLOTS = 4096` overflow leaks memory, `arena_reset(0)` full re-parses thrash frame time, or adversarial `.vuxdsl` hits OOM/hang. | Replace `WasmReclaimingArena` static free-slot array with coalescing segregated free-list + retained `VuxStudioSession` incremental deltas (`< 5 ms`, `0` full re-parses); use dynamic arena buffers (`<= 256 MiB` Module A / `<= 128 MiB` Module B); enforce `MAX_NODES_PER_SCREEN = 16_384`, `MAX_PARSE_DEPTH = 64`, `MAX_EXPR_DEPTH = 64`, `MAX_COMPONENT_DEPTH = 16` (`P3`). |
| **R-04** | **`.spz` / RFC 1951 `gzip` Decompression Bomb** | Small `10 KB` `.spz` or `.vuxbundle` expands to `> 1 GB` during `vux-splat::gzip` decode, OOM-killing SaaS workers. | Enforce streaming output cap (`MAX_SPZ_UNCOMPRESSED_BYTES = 64 MiB`, `MAX_SPLAT_COUNT = 250_000`) inside `vux-splat` and `.vuxbundle` reader prior to allocation (`P6` negative control). |
| **R-05** | **`2DGS` Fitter & `50k+` Point-Cloud Compute DoS** | Tenant submits `iters = 1_000_000` to `splat fit2d` or `dataset_size = 5_000_000` to `viz3d`, monopolizing SaaS CPU. | Hard-clamp `iters <= 256`, `width/height <= 1024`, `dataset_size <= 50_000`, and run inside Firecracker/WASI workers with cgroup CPU/wall-clock timeouts (`P6`). |
| **R-06** | **DSL Multi-File `import` Cycle & Fanout Bomb** | `a.vuxdsl` imports `b.vuxdsl` -> `a.vuxdsl` or diamond fanout `2^20` includes causes stack overflow / exponential compile time. | Maintain canonical `visited_set` + `in_stack` cycle detector + `MAX_DSL_IMPORT_DEPTH = 16` + `MAX_DSL_IMPORT_FILES = 64` in `vux-dsl::{lexer, parser, compiler}` (`P1`/`P6`). |
| **R-07** | **Server-Side Export SSRF, Symlink Escape & Zip-Slip** | `.vuxbundle` or A2UI `SplatSourceRef::Url` targets `file:///etc/shadow`, `169.254.169.254`, or `../../` path traversal. | Reuse `serve.rs` `CWE-22`/`CWE-59` canonical confinement; enforce `a2ui.rs` + `asset_fetch.rs` allowlisted `https://`/`asset://` URLs blocking private/link-local CIDRs; run `~1.2 GiB` SquashFS Firecracker workers with `0` outbound NIC (`P4`/`P6`). |
| **R-08** | **GenUI Prompt Injection & A2UI Payload Bombs** | Malicious agent streams deeply nested RFC 6902 patches or oversized `ui://` payloads bypassing `GenUiVerificationGate`. | Seal `VerifiedUiSurface` private constructor; keep `MAX_PATCH_OPS = 1_024`, `MAX_JSON_VALUE_DEPTH`, `MAX_PENDING_BUF_BYTES = 4 MiB` in `agui.rs`; `Agent` RBAC role can never bypass gate (`P0`/`P5`). |
| **R-09** | **Cross-Target Code/Markup Injection (`svg_path`, `canvas2d_js`, VS Code, Flipper `.c`)** | Unescaped node IDs, strings, or labels inject `<script>` in SVG, JS code in `canvas2d_js`, or C syntax in Flipper export. | Strict UAX #31 / `[A-Za-z0-9_-]` ID validation + mandatory context-aware escaping (`push_xml_escaped`, JS string escaping, C string/identifier sanitizer) across all `7` backends & VS Code webview (`P2`/`P4`). |
| **R-10** | **`0 B` Z-Buffer Curved-SDF Occlusion, 10k-Node Pacing & A11y/IME** | Intersecting curved SDFs invert painter order; `10k`-node screen misses `< 8.33 ms`/`< 16.67 ms`; canvas blocks screen readers or drifts IME popups. | Enforce `BspOcclusionBound` planar proxy subdivision (`P0`); enable `TaffyLayoutEngine` dirty-subtree caching + `ScrollView` virtualization + warm `wgpu` (`< 8.33 ms`) / CPU (`< 16.67 ms`, `P0`); bridge `ScreenAriaTree` + caret-tracked IME via opt-in `CompatMode` (`0` rendered pixels, `P3`). |
| **R-11** | **Split-Brain SoR / DSL / GenUI, Structural Undo & Downgrade** | Canvas edits overwrite `$token`/`salt` nodes; offline client replays `v2 -> v1` or ancestor cycle `A -> B -> A`; undo deletes collaborator nodes. | Enforce `ast_patch.rs` `SourceOrigin` provenance rules (`P1`); reject `v2 -> v1` downgrade (`ERR_BUNDLE_DOWNGRADE_UNSUPPORTED`), stale schemas (`ERR_SCHEMA_MISMATCH`), and `is_ancestor` cycles; use `DeleteNode`/`Reparent` tombstones + per-user inverse-delta undo (`P5`). |
| **R-12** | **`V:` Drive Saturation / Concurrent Cargo Write Storm (`KAGE`)** | Multi-worker headless builds or uncleaned `.vuxbundle` / `_site/` / `target/` fills `V:` below `50 GB` or triggers `CARGO_BUILD_JOBS` thermal power-off. | Enforce `CARGO_BUILD_JOBS=8` (`-j 8`), pre-build `(Get-PSDrive V).Free / 1GB >= 100 GB` gate (`>= 50 GB` hard stop), and mandatory cleanup of `_site/` and temp `.vuxbundle` scratch outputs (`P0`–`P7`). |

---

## References (Verified Primary Sources)

1. Figma Engineering — *Building a professional design tool on the web*: `https://www.figma.com/blog/building-a-professional-design-tool-on-the-web`
2. Figma Engineering — *How Figma's multiplayer technology works*: `https://www.figma.com/blog/how-figmas-multiplayer-technology-works`
3. Figma Help Center — *Guide to auto layout*: `https://help.figma.com/hc/en-us/articles/360040451373-Guide-to-auto-layout`
4. Figma Help Center — *Guide to variables in Figma*: `https://help.figma.com/hc/en-us/articles/15339657135383-Guide-to-variables-in-Figma`, Figma REST API — *Variables*: `https://developers.figma.com/docs/rest-api/variables/`
5. Penpot Technical Guide: `https://help.penpot.app/`
6. Rive Official Docs (State Machines & Data Binding): `https://rive.app/docs`, `https://rive.app/docs/editor/state-machine/overview`, `https://rive.app/docs/runtimes/data-binding`
7. Plasmic Documentation: `https://docs.plasmic.app/`
8. Builder.io Documentation: `https://www.builder.io/c/docs`
9. A2UI Protocol Specification: `https://a2ui.org`, `https://github.com/a2ui-project/a2ui`
10. AG-UI Protocol Documentation: `https://docs.ag-ui.com`
11. Model Context Protocol — MCP Apps (`ext-apps`): `https://modelcontextprotocol.io`, `https://github.com/modelcontextprotocol/ext-apps`
12. Khronos Group — *WebGL 2.0 Specification*: `https://registry.khronos.org/webgl/specs/latest/2.0/`
13. W3C — *WebGPU Specification*: `https://www.w3.org/TR/webgpu/`
14. IETF — *RFC 8446 (TLS 1.3)*: `https://datatracker.ietf.org/doc/html/rfc8446`
15. IETF — *RFC 9113 (HTTP/2)*: `https://datatracker.ietf.org/doc/html/rfc9113`
16. IETF — *RFC 6455 (The WebSocket Protocol)*: `https://datatracker.ietf.org/doc/html/rfc6455`
17. IETF — *RFC 8032 (Edwards-Curve Digital Signature Algorithm — Ed25519)*: `https://datatracker.ietf.org/doc/html/rfc8032`
18. Firecracker MicroVMs: `https://firecracker-microvm.github.io/`
19. Cloudflare Workers — *How Workers works*: `https://developers.cloudflare.com/workers/reference/how-workers-works/`
20. gVisor Documentation: `https://gvisor.dev/docs`
21. WebAssembly System Interface (WASI): `https://wasi.dev/`
