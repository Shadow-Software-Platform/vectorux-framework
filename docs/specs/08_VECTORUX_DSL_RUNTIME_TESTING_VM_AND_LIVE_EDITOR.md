# VectorUXFramework — BMAD Phases 1–4 Specification: Comprehensive VectorUX DSL, Real-Time Entity Runtime, Non-Blocking Correlation Event Bus, Global Viewport Navigation FSM, 5-Tier Scoped Contexts, Headless Equation Testing VM & Pure-Vector VSCode-Grade Live IDE

**Document ID:** `VUX-SPEC-08`  
**Document Status:** BMAD Finalized Normative Specification (Phases 1–4 Complete; Pre-Code Adversarial Review Signed Off)  
**Target ADR:** `ADR-18`  
**Authoring Party:** BMAD Core & Domain Specialists (PM, BA, Systems Architect, UX/UI Lead Designer, Compiler & Language Engineer, Real-Time Runtime Engineer, QA & Verification Architect, Adversarial Red-Team Auditor)  
**Toolchain & Targets:** `rustc 1.98.1` (`edition = "2024"`, `x86_64-pc-windows-msvc`, `wasm32-unknown-unknown`, `thumbv6m-none-eabi`), `Node.js v24.16.0`, `Python 3.12.5` + Playwright Chromium.

---

## Governance Invariant Compliance Matrix (`DIR-01`..`DIR-07` + KAGE Guard)

| Directive | Mandatory Constraint | Enforcement in `VUX-SPEC-08` |
|---|---|---|
| **`DIR-01`** | Vector Law & Zero-Raster/Zero-OS-Font Invariant | Every DSL construct lowers directly to `VuxScreenGraph` analytical `PrimitiveGeom` + `vux-font` + `OklchColor` with `0 B` hardware Z-buffer. Zero OS fonts, zero `<text>`, zero raster bitmaps. |
| **`DIR-02`** | Zero Third-Party Crates & `#![forbid(unsafe_code)]` | New core crate `crates/vux-dsl` enforces `#![no_std]`, `extern crate alloc;`, `#![forbid(unsafe_code)]`, and **0 external runtime crates** (workspace dependencies only). `vux-wasm-shim` retains `#![deny(unsafe_code)]` with 0 `unsafe {}` blocks and 0 WASM host imports. |
| **`DIR-03`** | Class 1A ARMv6-M Zero-Float & Zero-Alloc Isolation | `crates/vux-dsl` sits cleanly above `vux-render` and `vux-html` in an acyclic DAG; `vux-math`, `vux-font`, `vux-bsp`, and `vux-render` `--no-default-features --target thumbv6m-none-eabi` remain untouched (`25,891 B` Flash, `0` `__aeabi_d*`/`__aeabi_f*`/`__rust_alloc*`). |
| **`DIR-04`** | Empirical Burden of Proof & Honest Constraint Disclosure | Every compiler metric, cross-ISA `x86_64 == wasm32` SHA-256 parity digest, headless VM test suite result, LSP verification, live editor Playwright E2E receipt, and latency benchmark seals into `proofs/dsl/` and `proofs/ledger_manifest.json`. |
| **`DIR-05`** | Pure-Vector Zero-HTML/CSS Screen Invariant | The Live DSL IDE (`studio/dsl_ide.html` + integrated Studio mode) renders 100% of code text, line numbers, squiggly underlines, VSCode-grade autocomplete popups, parameter docs, quick-fix buttons, live preview canvas, breadcrumbs, and right-click context menus via pure WebGL2 analytical SDF triangles and `vector_foundry` closed-outline fonts (`0` DOM UI elements, `0` `tailwindcss`). |
| **`DIR-06`** | Continuous Living Whitepaper Synchronization | Receipts in `proofs/dsl/` seal into `proofs/ledger_manifest.json` and sync with `docs/whitepaper/VECTORUX_WHITEPAPER.md` via `vux whitepaper sync|verify`. |
| **`DIR-07`** | Dual-Tier Conformance & Zero-`eval` Policy | Zero dynamic code evaluation (`eval()` banned even as Rust method names — all evaluators named `evaluate_*`). Every compiled screen and test report explicitly emits its conformance tier (`CertifiedFullVector`). |
| **KAGE Guard** | Power/Thermal Build Cap | All Cargo invocations cap `CARGO_BUILD_JOBS=8` (`-j 8`). |

---

## Phase 1: Elicitation, Domain Analysis & SOTA Benchmark

### 1.1 Comparative SOTA Research Synthesis

| Reference Ecosystem | Key UX / Authoring Strengths Adopted | Architectural Gaps Resolved by `VUX-DSL` |
|---|---|---|
| **W3C HTML5 / CSS3 / WAI-ARIA 1.2 / SCXML / DTCG** | Semantic landmarks (`nav`, `main`, `form`, `dialog`), ARIA roles/focusability, CSS selector queries, DTCG layered design tokens, W3C SCXML hierarchical statecharts with guards/history. | Eliminates pixel-bound DOM layout, rasterized OS widgets, single-threaded blocking modal dialogs, and browser-dependent headless testing (`jsdom`/Playwright overhead). |
| **Figma (Auto Layout, Variables, Modes, Components & Variants)** | Directional Auto Layout (`row`/`col`/`hug`/`fill`/`gap`/`pad`/`align`), Variable Collections with theme Modes (`light`/`dark`/`high_contrast`), Master Components with typed properties, Slots, and Variants. | Replaces proprietary binary `.fig` storage and lossy code export with plain-text Git-native `.vuxdsl` compiling losslessly to analytical 3D `VuxScreenGraph` equations across 7 hardware display classes. |
| **Canva (Smart Flow, Snapping, Brand Kits, Templates)** | Frictionless alignment anchors (`top_left`..`bottom_right`), grid snapping (`snap: grid(8)`), brand-kit themes, and rapid one-line template/artifact instancing (`template(...)`, `artifact(...)`, `atomic(...)`). | Adds deterministic layout proofs (`INV-CONTAIN`, zero unintended overlap), 3D depth/kinematics, stateful interaction graphs, and CI-verifiable accessibility equations. |
| **PlantUML & PlantUML Salt** | Ultra-concise plain-text authoring, embedded wireframe grid shorthand (`salt { [OK] | [Cancel] }`), intuitive state-transition arrows (`dashboard -> detail on "open"`), and live-refresh feedback loop. | Replaces slow JVM/Graphviz batch re-rendering (100–800 ms) with sub-millisecond (`< 1 ms`) incremental `#![no_std]` Rust/WASM32 compilation and live interactive rendering. |
| **Slint / QML / Declarative Reactive UIs** | Strongly typed component declarations, reactive expressions (`$token`, `self.id`, `$var`), declarative animation tracks, native compilation. | Unifies reactive declarations with a jQuery/Unity-grade live manipulation API, 5-tier hierarchical scopes, global navigation FSM enrichment, and an equation-native headless testing VM. |
| **jQuery / Unity ECS / Unreal Actors** | jQuery CSS-selector batch manipulation (`$("#btn").set_fill(...).add_class(...)`) + Unity/Unreal Entity-Component-Transform hierarchy (`spawn`, `destroy`, `Transform3D`, `tick(dt)`, analytical `raycast`). | Runs 100% deterministically in `#![no_std]` Rust (`f64` IEEE-754 bit-exact) with zero GC pauses and zero browser/engine runtime bloat. |
| **VSCode IntelliSense & LSP 3.17** | Fuzzy subsequence scoring with match highlights, `CompletionItem` kinds/details/docs/snippet tabstops (`$1`, `$2`, `$0`), live `signatureHelp` parameter docs, squiggly diagnostics, and one-click `QuickFix` Code Actions. | Delivered BOTH natively inside VectorUX's 100% Pure-Vector Zero-HTML/CSS WebGL2 Studio IDE AND via a zero-dependency standard JSON-RPC 2.0 LSP server (`vux dsl lsp`) for real VSCode! |

### 1.2 Core Architectural Thesis
Because every VectorUX construct compiles to closed-form analytical equations (3D SDFs, parametric curves, OKLCH luminance transforms, `vux-font` glyph metrics, Tier 2 Render BSP occlusion planes, 3-branch Spring ODEs, and deterministic finite state machines), **compilation, live entity manipulation, non-blocking event orchestration, navigation-enriched contextual interaction, browserless CI/CD UI testing, and VSCode-grade IDE intelligence all operate over one unified mathematical Intermediate Representation**.

---

## Phase 2: Product Requirements Document (PRD)

### 2.1 Functional Requirements (`FR-DSL-01`..`FR-DSL-12`)

1. **`FR-DSL-01` — Comprehensive Declarative DSL (`VUX-DSL` v1.0):** Parse and compile top-level `tokens`, `theme`, `component` (with typed params, `variant`, `slot`), `screen` (targeting all 6 `RuntimeTarget`s and 14 specs), `navigation` (global viewport FSM), `context` (5-tier scoped rules/menus), and `journey`/`test` blocks into validated `VuxScreenGraph` + live `RuntimeWorld`.
2. **`FR-DSL-02` — Full Construct & Layout Expressiveness:** Support all 14 analytical `PrimitiveGeom` primitives (`rect`, `box3d`, `sphere`, `capsule`, `torus`, `superellipse`, `superquadric`, `quad`, `line`, `bezier`, `arc`, `path`, `color_slice`, `text`), Figma Auto Layout (`row`, `col`, `grid`, `hpanels`, `hug`, `fill`, `gap`, `pad`, `align`, `justify`), Canva anchors/snapping, HTML5 semantic/form widgets (`button`, `input`, `checkbox`, `radio`, `switch`, `slider`, `select`, `progress`, `meter`, `dialog`, `table`, `tabs`, `breadcrumb`, `card`, `gauge`), PlantUML Salt concise wireframe shorthand (`salt { ... }`), 14-spec catalog instancing (`atomic`, `artifact`, `template`), OKLCH/hex/gradient paints, springs, vector fields, keyframes, and per-node states.
3. **`FR-DSL-03` — Error-Recovering Compiler & Actionable Diagnostics:** Emit structured `DslDiagnostic` records for every syntax, semantic, type, layout, WCAG contrast, Nyquist legibility, or equation-domain error—each containing exact `line:col` span, clear concise `message`, actionable `tip`, and machine-applicable `SuggestedFix` (`TextEdit`s).
4. **`FR-DSL-04` — Real-Time Vector & Construct Manipulation API:** Provide both jQuery-style fluent selector queries (`world.select("#id .class > button:visible")`) with batch mutations (transform, paint, typography, geometry morph, class/attr/state/spring/field) AND Unity/Unreal-style Entity-Component-Transform operations (`spawn`, `destroy`, `get_entity`, `set_parent`, `evaluate_sdf`, `raycast`, `hit_test_2d`, `tick(dt)`).
5. **`FR-DSL-05` — Non-Blocking Event Bus:** Provide a deterministic, backpressure-bounded, re-entrancy-safe non-blocking `EventBus` covering construct, interaction, system, and navigation events with full 3-phase `Capture -> AtTarget -> Bubble` propagation across all 5 runtime scopes (`stop_propagation`, `prevent_default`), causal tracking (`event_id`, `causation_id`, `correlation_id`), and delayed scheduling (`schedule_after_ticks`).
6. **`FR-DSL-06` — Legacy Blocking Envelope via Correlation IDs:** Wrap synchronous/blocking consumer requests in a strictly non-blocking internal envelope (`LegacyBlockingBridge`) assigning unique deterministic `CorrelationId`s, tracking in-flight `PendingEnvelope`s with deterministic deadlines, resolving out-of-order concurrent responses strictly by `correlation_id`, supporting cancellation & timeout without ever blocking internal VectorUX event dispatch.
7. **`FR-DSL-07` — Global Configurable Viewport Navigation State Machine:** Maintain an authoritative global `ViewportPointer` tracking active `ViewportConfig` (screen, route, route params, camera, viewport dimensions, target, theme, motion profile), supporting directed transitions, guarded transitions, wildcard global transitions, hierarchical parent viewports, modal stack push/pop, browser-grade `back()`/`forward()`/`replace()` history, deep-link route parameter extraction, and static graph reachability/determinism auditing.
8. **`FR-DSL-08` — Navigation Event Producer & Automatic Contextual Enrichment:** Automatically inject `NavigationEnrichment` (current viewport, route, computed `breadcrumbs`, `available_navigations`, history flags, active scope chain) into EVERY event flowing through `EventBus`, enabling dynamic breadcrumbs and state-aware right-click contextual menus without boilerplate.
9. **`FR-DSL-09` — 5-Tier Hierarchical Scope System:** Enforce exact 5-tier scoping (`Runtime > Application > Viewport > Group* > Element`) with nearest-to-furthest contextual data inheritance/shadowing, scope provenance inspection, scoped event capture/bubble, and hierarchical merged contextual menus filtered by state/context guards.
10. **`FR-DSL-10` — Headless Equation-Based Testing VM (Zero-Browser CI/CD):** Execute complete UI tests and multi-step customer journeys headlessly against analytical equations with ZERO browser/GPU/framebuffer: analytical SDF/BSP-occlusion-verified clicks, right-click context menu flows, keyboard/text/drag/navigation interactions, closed-form Spring ODE settling, spatial/overlap/containment/alignment/spacing/SDF/occlusion/WCAG/Nyquist/DQ-bounds/equation/breadcrumb/context-menu/event/correlation assertions, and deterministic SHA-256 + JUnit XML + JSON proof reports.
11. **`FR-DSL-11` — Real-Time Pure-Vector VSCode-Grade Live DSL Editor:** Render a complete 100% pure-vector WebGL2 IDE (`0` DOM UI chrome, `0` WASM host imports, `0 B` Z-buffer) with sub-millisecond live preview refresh on every edit, syntax highlighting, cursor/selection/undo/redo, VSCode-grade fuzzy autocomplete dropdown with `Tab`/`Enter` acceptance & snippet tabstops, kind badges, inline ghost-text, side documentation pane, floating parameter documentation (`signatureHelp`), squiggly underlines, Problems dock with Tips and clickable `[APPLY FIX]`, live clickable breadcrumbs, and live right-click scope-aware context menus.
12. **`FR-DSL-12` — CLI & Real VSCode LSP Server (`vux dsl`):** Expose `vux dsl compile|check|fix|complete|test|journey|render|lsp` in `vux-cli`, including a zero-dependency standard JSON-RPC 2.0 Language Server (`vux dsl lsp`) supporting `completion`, `signatureHelp`, `hover`, `publishDiagnostics`, and `codeAction` QuickFixes directly in VSCode.

### 2.2 Non-Functional Requirements (`NFR-DSL-01`..`NFR-DSL-06`)
- **`NFR-DSL-01` (Live Latency):** Full lex + parse + lower + validate of a 200-line multi-viewport `.vuxdsl` document completes in `< 2.0 ms` p99 on `x86_64` release and `< 5.0 ms` on `wasm32`.
- **`NFR-DSL-02` (Zero Unsafe & Zero External Crates):** `0` external runtime dependencies, `#![forbid(unsafe_code)]` in `vux-dsl` and `vux-cli`, `0` `unsafe {}` blocks and `0` host imports in `vux-wasm-shim`.
- **`NFR-DSL-03` (Cross-ISA Bit-Exact Determinism):** Canonical SHA-256 digest of DSL compile + entity mutations + event/correlation resolution + navigation FSM + headless equation VM test execution is **100.0% bit-identical** across `x86_64` (`-O0` / `-O3`) and `wasm32-unknown-unknown` under Node.js `v24.16.0`.
- **`NFR-DSL-04` (ARMv6-M Isolation):** `vux-thumb-harness` `q16_class1a_core` remains `25,891 B` Flash ($\le 32,768\text{ B}$), `0` `__aeabi_d*`/`__aeabi_f*`/`__rust_alloc*`.
- **`NFR-DSL-05` (Memory & Loop Safety):** Hard recursion depth caps (`MAX_PARSE_DEPTH = 64`, `MAX_EXPR_DEPTH = 64`, `MAX_SELECTOR_DEPTH = 32`, `MAX_COMPONENT_DEPTH = 16`), bounded event queue (`MAX_EVENT_QUEUE = 16_384`), bounded history (`MAX_NAV_HISTORY = 256`), and zero panics on fuzz/malformed DSL inputs.
- **`NFR-DSL-06` (Finite Arithmetic Invariant):** Every numeric coordinate, OKLCH channel, spring parameter, and expression result rejects `NaN`/`±Inf` deterministically and normalizes `-0.0` to `+0.0`.

---

## Phase 3: System Architecture Document (SAD)

### 3.1 Acyclic Workspace Crate Topology
```
vux-math (no_std, 0 unsafe, 0 deps)
 ├── vux-font (no_std, 0 unsafe, 0 deps)
 ├── vux-bsp  (no_std, 0 unsafe, 0 deps)
 ├── vux-html (no_std+alloc, 0 unsafe, 0 deps)
 ├── vux-render (no_std, 0 unsafe, 0 deps)
 └── vux-dsl  (no_std+alloc+f64, #![forbid(unsafe_code)], 0 external deps)
      ├── vux-cli (std, #![forbid(unsafe_code)], 0 external deps)  --> `vux dsl ...` + `vux dsl lsp`
      └── vux-wasm-shim (no_std+alloc, 0 unsafe, 0 WASM imports)  --> `studio/dsl_ide.html` + `studio/index.html`
```

### 3.2 `crates/vux-dsl` Module Layout

| Module | Responsibility |
|---|---|
| `src/lib.rs` | `#![no_std]`, `#![forbid(unsafe_code)]`, public API re-exports, canonical SHA-256 bundle hash & cross-ISA benchmark workload. |
| `src/diagnostics.rs` | `Span`, `DslSeverity`, `DslDiagCode`, `TextEdit`, `SuggestedFix`, `DslDiagnostic` (message + tip + suggested fix), Levenshtein closest-match helper, atomic `apply_fixes`. |
| `src/lexer.rs` | Lossless span-tracked lexer supporting identifiers, `#id`, `.class`, `$token`, `@directive`, `#hex` colors, numbers with optional units (`px`, `em`, `deg`, `s`, `ms`, `%`), strings with escapes, arrows (`->`), comments (`//`, `/* */`), and syntax highlight token classes. |
| `src/ast.rs` | Complete typed AST for `DslDocument`, `TokensBlock`, `ThemeBlock`, `ComponentDef`, `ScreenDef`, `NodeDef`, `SaltGrid`, `NavigationDef`, `ViewportDef`, `ContextBlock`, `ContextMenuItemDef`, `EventHandlerDef`, `ActionStmt`, `Expr`, `JourneyDef`, `TestStep`. |
| `src/parser.rs` | Error-recovering recursive-descent parser with depth guard (`MAX_PARSE_DEPTH = 64`), synchronization points, PlantUML Salt wireframe parser, and rich contextual syntax diagnostics with auto-generated Tips & Suggested Fixes (missing `}`, misspelled keywords, stray separators). |
| `src/compiler.rs` | Multi-pass deterministic compiler: token/mode resolution, component & variant/slot expansion (cycle-guarded `MAX_COMPONENT_DEPTH = 16`), Salt desugaring, Auto Layout / Stack / Grid / Anchor / Canva-snap spatial solver, OKLCH/WCAG/Nyquist/D_Q validator with auto-fix suggestions, `VuxScreenGraph` emission, and `CompiledApp` assembly. |
| `src/scope.rs` | 5-Tier Hierarchical Scope System (`Runtime`, `Application`, `Viewport`, `Group`, `Element`), `ScopeId`, `ScopePath`, `ScopeStore`, nearest-to-furthest contextual data resolution, provenance inspection, and guard-filtered hierarchical contextual menu merger. |
| `src/events.rs` | Non-blocking `EventBus` (bounded FIFO + delayed tick scheduler, `Capture`/`AtTarget`/`Bubble` 5-scope propagation, `EventEnvelope` with `NavigationEnrichment`, causal/correlation IDs) + `LegacyBlockingBridge` (deterministic `CorrelationId` minting, concurrent out-of-order resolution, deadline timeout, cancellation). |
| `src/navigation.rs` | Global configurable `GlobalNavigationFsm`, `ViewportPointer`, `ViewportConfig`, directed/guarded/wildcard transitions, hierarchical parent breadcrumbs, modal overlay stack, `back()`/`forward()`/`replace()` history, deep-link route matcher, static graph reachability/determinism verifier, and `NavigationEventProducer`. |
| `src/runtime.rs` | Live Entity-Component-Transform `RuntimeWorld` (`EntityId`, `Entity`, `Transform3D`, exact analytical `evaluate_sdf_world`, `raycast`, `hit_test_2d`, `spawn`, `destroy`, `tick(dt)` spring/keyframe stepping, reactive `VuxScreenGraph` sync, integrated `EventBus` + `LegacyBlockingBridge` + `GlobalNavigationFsm` + `ScopeStore`). |
| `src/query.rs` | Zero-dep CSS/UX selector parser (`#id`, `.class`, `kind`, `[attr=val]`, combinators ` `, `>`, `+`, `~`, `,`, pseudo-selectors `:visible`, `:hidden`, `:focused`, `:hovered`, `:active`, `:disabled`, `:first-child`, `:last-child`, `:in-viewport(...)`) and jQuery-style fluent `QuerySet` batch manipulator. |
| `src/vm.rs` | Headless Equation-Based Testing Virtual Machine (`VectorUxTestVm`): executes declarative `.vuxdsl` `journey`/`test` suites and programmatic Rust journeys with analytical SDF/BSP hit testing, 24 exact equation assertions, deterministic SHA-256 trace digest, JUnit XML emitter, and JSON proof receipt generator. |
| `src/intellisense.rs` | VSCode-grade IntelliSense engine: cursor context classifier, fuzzy subsequence scorer (`score_fuzzy` with matched indices), `CompletionItem` catalog with snippet tabstops (`$1`/`$2`/`$0`), `SignatureHelp` parameter documentation with active-parameter tracking, hover docs, and diagnostic QuickFix provider. |
| `src/editor.rs` | Pure-Rust `#![no_std]` interactive `DslEditorSession`: text buffer, cursor/selection, undo/redo, tabstop jumping, autocomplete dropdown navigation & Tab-accept, real-time `<1 ms` recompile preserving last-good preview on syntax error, Problems/QuickFix click application, live interactive preview pointer/right-click/breadcrumb routing, and built-in showcase DSL presets. |
| `src/studio_ide.rs` | 100% Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE renderer emitting `TriBuffer` (scene + UI) and `UiHitZone` tables using `vux_render::tessellator` and `vux_render::vector_foundry` (`0 B` Z-buffer, `0` DOM chrome). |

### 3.3 `VUX-DSL` v1.0 Concise EBNF Grammar Summary
```ebnf
Document      := { TopItem } ;
TopItem       := TokensDecl | ThemeDecl | ComponentDecl | ScreenDecl
               | NavigationDecl | ContextDecl | JourneyDecl | TestDecl ;
TokensDecl    := "tokens" Ident "{" { TokenEntry | ModeDecl } "}" ;
ThemeDecl     := "theme" Ident [ "extends" String ] "{" { PropAssign } "}" ;
ComponentDecl := "component" Ident "(" [ ParamList ] ")" "{" { NodeOrProp | VariantDecl } "}" ;
ScreenDecl    := "screen" Ident { HeaderProp } "{" { NodeOrProp } "}" ;
NodeDecl      := NodeKind [ "#" Ident ] { "." Ident } [ String ] [ "(" ArgList ")" ]
                 [ "{" { NodeOrProp | NodeDecl | EventDecl | ContextMenuDecl | StateDecl | ProvideDecl } "}" ] ;
SaltDecl      := "salt" [ "#" Ident ] "{" SaltRow { ";" SaltRow } "}" ;
NavigationDecl:= "navigation" Ident [ "initial:" Ident ] "{" { ViewportDecl | GlobalTrans } "}" ;
ViewportDecl  := "viewport" Ident { HeaderProp } "{" { ViewportItem } "}" ;
Transition    := "on" String "->" Target [ "guard:" Expr ] [ "{" { ActionStmt } "}" ] ;
ContextDecl   := "context" ScopeKind [ "target:" String ] "{" { ProvideDecl | EventDecl | ContextMenuDecl } "}" ;
JourneyDecl   := ( "journey" | "test" ) String "{" { VmStep } "}" ;
```

### 3.4 Decision Record: `ADR-18`
- **`ADR-18` (Proposed -> Implemented & Sealed in Phase 5):** Introduce `crates/vux-dsl` (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, `0` external crates) as the unified VectorUX DSL compiler, jQuery/Unity entity runtime, non-blocking correlation-ID event bus, global viewport navigation FSM + 5-tier scope engine, headless equation-based testing VM, VSCode-grade IntelliSense/LSP backend, and pure-vector WebGL2 Live DSL IDE.

---

## Phase 4: Epics, Gherkin Stories & Verification Harnesses

### Epic E18: `VUX-DSL` v1.0 Lexer, Error-Recovering Parser, Diagnostics & Compiler
- **Story E18.1 (Comprehensive Multi-Paradigm Compilation):**
  - *Given* a `.vuxdsl` document combining DTCG `tokens` (with `mode dark`), `theme`, parameterized `component` with `variant` & `slot`, Figma `row`/`col` Auto Layout, Canva `anchor`, PlantUML `salt` wireframe, analytical 3D `sphere`/`torus`/`rect`/`path`/`bezier`, and 14-spec `atomic`/`artifact` nodes,
  - *When* `compile_dsl` runs,
  - *Then* it emits a validated `VuxScreenGraph` (`validate().is_ok()`), deterministic SHA-256 digest, zero `NaN`/`-0.0`, and projects cleanly across all 6 `RuntimeTarget`s.
- **Story E18.2 (Actionable Diagnostics with Tips & Auto-Applied Suggested Fixes):**
  - *Given* malformed or accessibility-failing `.vuxdsl` (misspelled keyword `buton`, missing `}`, invalid `corner_radius > half_extent`, low WCAG contrast `< 4.5:1`, invalid `z_near <= 0`),
  - *When* `compile_dsl` evaluates diagnostics and `apply_fixes` applies suggested fixes,
  - *Then* every diagnostic includes non-empty `message`, `tip`, and `SuggestedFix`, and re-compiling the fixed source yields `0` errors.

### Epic E19: Real-Time jQuery + Unity/Unreal Vector Entity Runtime
- **Story E19.1 (jQuery Fluent Selectors & Batch Mutations):**
  - *Given* a compiled `RuntimeWorld`,
  - *When* `world.select("panel .card > button:visible").translate(10.0, 0.0, 2.0).set_fill(...).add_class("selected")` executes,
  - *Then* all matching entities update their analytical equations, world transforms, AABBs, and `VuxScreenGraph` synchronously and deterministically.
- **Story E19.2 (Unity/Unreal Entity Lifecycle, Analytical SDF & Physics Tick):**
  - *Given* dynamically spawned entities with `SpringBinding` and `KeyframeTrack`,
  - *When* `world.tick(dt)` advances and `world.evaluate_sdf(id, p)` / `world.raycast(o, d)` run,
  - *Then* SDF distances match exact closed-form equations within `1e-12`, springs converge to exact Lyapunov settling bounds, and destroyed entities leave zero dangling parent/scope references.

### Epic E20: Non-Blocking Event Bus & Correlation-ID Legacy Blocking Envelope
- **Story E20.1 (Non-Blocking 5-Scope Capture/Bubble Event Propagation):**
  - *Given* listeners attached at `Runtime`, `Application`, `Viewport`, `Group`, and `Element` scopes,
  - *When* an interaction event targets an `Element`,
  - *Then* non-blocking `pump()` delivers events in exact `Capture(Runtime..Element) -> AtTarget -> Bubble(Element..Runtime)` order, respects `stop_propagation()`, and records causal `causation_id` chains without blocking callers.
- **Story E20.2 (Concurrent Out-of-Order Legacy Blocking Envelope via Correlation IDs):**
  - *Given* two concurrent blocking requests `R1` (resolves at tick 5) and `R2` (resolves at tick 2) submitted through `LegacyBlockingBridge`,
  - *When* the non-blocking internal bus processes both requests without internal blocking,
  - *Then* `R2` resolves first with its exact `correlation_id_2` payload, `R1` resolves second with `correlation_id_1`, and a third request `R3` with no responder cleanly hits deterministic `TimedOut { correlation_id_3 }` with zero deadlock or cross-talk.

### Epic E21: Global Viewport Navigation FSM & 5-Tier Scoped Context Enrichment
- **Story E21.1 (Global Viewport Pointer, Breadcrumbs, History & Guarded Transitions):**
  - *Given* a hierarchical `navigation` graph (`dashboard -> detail -> inspector`, plus `settings`, plus modal `confirm`),
  - *When* the user traverses transitions, deep-links `/dashboard/42`, pushes a modal, clicks breadcrumb `0`, and calls `back()`/`forward()`,
  - *Then* `ViewportPointer` updates deterministically, `NavigationEventProducer` enriches every event with exact `breadcrumbs` and `available_navigations`, and static `verify_navigation_graph()` detects unreachable or non-deterministic states.
- **Story E21.2 (5-Tier Scope-Aware Right-Click Contextual Menus):**
  - *Given* contextual menu declarations across `Runtime`, `Application`, `Viewport`, `Group`, and `Element` with `when:` guards referencing navigation state and scoped `provide` variables,
  - *When* a right-click targets an `Element` in viewport `dashboard` vs `detail`,
  - *Then* `resolve_context_menu` merges applicable actions in exact `Element -> Group -> Viewport -> Application -> Runtime` order, suppresses guarded-out items, and inherits shadowed scope values accurately.

### Epic E22: Headless Equation-Based Testing Virtual Machine (Browserless CI/CD)
- **Story E22.1 (Equation-Exact Headless Customer Journey Execution):**
  - *Given* a multi-screen `.vuxdsl` application containing declarative `journey` and `test` suites,
  - *When* `VectorUxTestVm` runs headlessly (`vux dsl test --junit --json`) with zero browser,
  - *Then* SDF/BSP-occlusion-checked clicks, right-click context actions, navigation transitions, spring settling, non-overlap, containment, alignment, WCAG `>= 4.5:1`, Nyquist legibility, and arbitrary equation assertions all evaluate deterministically and fail loudly when an element is deliberately overlapped, occluded, off-screen, or low-contrast!

### Epic E23: VSCode-Grade IntelliSense, Pure-Vector Live DSL IDE & Zero-Dep LSP
- **Story E23.1 (VSCode-Grade Autocomplete, Parameter Docs & QuickFix):**
  - *Given* partial `.vuxdsl` text with cursor at construct, property, value, token, event, or function argument positions,
  - *When* `complete()`, `signature_help()`, `hover()`, and `quick_fixes()` execute,
  - *Then* fuzzy scoring ranks exact/boundary matches highest with match indices, Tab accepts snippet tabstops (`$1`, `$2`, `$0`), `signature_help` tracks `active_parameter` across commas with concise tips, and `vux dsl lsp` serves valid LSP JSON-RPC 2.0 responses.
- **Story E23.2 (Real-Time Pure-Vector Zero-HTML/CSS WebGL2 Live DSL IDE):**
  - *Given* `studio/dsl_ide.html` powered by zero-import `vux_wasm_shim.wasm` over WebGL2,
  - *When* verified live in Chromium via Playwright E2E,
  - *Then* `domUiElementCount == 0`, `depthBits == 0`, `wasmImports == 0`, `glError == 0`, typing DSL updates the rendered vector preview in `< 5 ms` on the same frame, autocomplete popup opens and Tab-inserts, squiggly diagnostics show Tip + working `[APPLY FIX]`, breadcrumbs navigate live, and right-clicking elements renders scope-aware contextual menus!

---

## Pre-Code Adversarial Red-Team Sign-Off (Failure Modes Guarded Upfront)

1. **Adversarial Parser / Fuzz Bombs:** Deeply nested braces (`{{{{...` > 64), unterminated strings/comments, huge repeat counts, cyclic component recursion (`A -> B -> A`), and invalid UTF-8 boundaries MUST fail gracefully with structured diagnostics — ZERO panics, ZERO stack overflow.
2. **Vacuous Headless Assertions:** Every positive VM assertion (`assert_no_overlap`, `assert_not_occluded`, `assert_wcag_contrast`, `assert_contained_in`, `assert_sdf_contains`) MUST have a paired adversarial negative test proving that violating the mathematical invariant causes the VM to FAIL with exact numeric discrepancy.
3. **Blocking Leak in Event Core:** Internal event handlers MUST never acquire blocking locks or park threads; blocking behavior exists EXCLUSIVELY at the outer `LegacyBlockingBridge` envelope keyed by `CorrelationId`.
4. **Cross-ISA & Float Determinism:** Reject `NaN`/`±Inf`, normalize `-0.0` -> `+0.0`, use `BTreeMap`/`BTreeSet` (never `HashMap` with randomized hashers!), and verify 100% SHA-256 bit-parity between `x86_64` and `wasm32-unknown-unknown`.
5. **Security Scanner Hygiene:** Zero `unsafe`, zero `eval(` method names (use `evaluate_*`), zero external crates, zero DOM UI chrome (`DIR-01`, `DIR-02`, `DIR-05`).
