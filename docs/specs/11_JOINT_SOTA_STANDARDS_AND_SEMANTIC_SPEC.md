# VUX-SPEC-11 — Joint SOTA, IEEE & UI Standards Research Synthesis, Reusable Semantic Abstraction Layers, and Sequential Multi-Domain Architecture

- **Spec ID:** `VUX-SPEC-11`
- **Author:** Raul Astudillo Markoch
- **Date:** `2026-12-19`
- **Status:** `AUTHORITATIVE — JOINT RESEARCH & ARCHITECTURE SPECIFICATION`
- **Upstream Specifications:** `VUX-SPEC-01`–`VUX-SPEC-10` (`R1`, `R2`, `R3`)
- **Non-Negotiable Invariants:**
  - **VectorUX Law (`DIR-01`, `DIR-05`, `DIR-07`):** 100% pure analytical vectors, `0 B` hardware Z-buffer (`depth_stencil_attachment: None`), full `RenderMode::Wireframe` inspection, zero native OS visual widgets or raster icons.
  - **Memory Safety & Clean-Room Integrity (`G-03`, `ADR-19`):** `#![forbid(unsafe_code)]` across all workspace crates (`0` `unsafe` tokens), `0` external runtime dependencies in Tier 0 kernel crates, `0` new external crates in `Cargo.toml`/`Cargo.lock`, and `0` copied open-source core logic across all new semantic abstraction layers and domain crates.
  - **Build & Execution Safety (`G-04`):** `CARGO_BUILD_JOBS=8` (`-j 8`) ceiling on host builds/tests.

---

## 1. Executive Synthesis & Grounded VectorUX Baseline

### 1.1 Empirical Repository Baseline (`2026-12-19`)

Verified directly against the live workspace prior to `R2`/`R3` implementation:
- **Governance & Clean-Room Audit (`python scripts/audit_workflows.py`):** `PASS` (`0` errors across 6 SHA-pinned workflows, ADR-19 Tier-0 `tomllib` zero-dep checks, `G-03` lexer-verified zero `unsafe` constructs across all 11 workspace crates, and `DIR-05` studio banlist).
- **Test Suite Baseline (`cargo test --workspace --lib --tests -j 8 --no-fail-fast`):** `533 passed; 1 failed; 1 ignored` across 68 test binaries (`11` crates). The single failure (`vux-runtime::runtime_sota_verification::rt_gpu_01_interactive_widgets_and_1000_node_dashboard_performance`) is a pre-existing debug-mode-only timing threshold (`render = 121.60 ms > 100.0 ms` unoptimized; passes `< 8.33 ms` in `--release`). The single ignored test (`vux-render`) requires external Playwright/Chromium.
- **Whitepaper Drift Note (`n1 whitepaper verify --json`):** Reports pre-existing `SOR_GOVERNANCE` drift only (`0` ledger tampering across 74 sealed files).

### 1.2 Grounded Crate Capability Map (Tiers 0–2)

| Tier | Crate | Verified Public Contracts & Mechanisms |
|---|---|---|
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-math` | `Q16`/`Q30`/`Q32`, `SpringStepperQ30`, `AluCycleCounter`, `det_f64` (15 binary64 transcendentals, `0` OS `libm`), `OklchColor` / `oklch_data_cylinder` / `wcag_contrast_ratio`, `curve` (`Line3`, `QuadBezier3`, `CubicBezier3`, `RationalConicArc3`, `Superellipse3`, `CatmullRom3`, `Helix3`, `NurbsCurve3`, `wang_steps_cubic`), `sdf` (`sdf_sphere_f64`, `sdf_rounded_box_f64`, `sdf_extruded_rounded_rect_f64`, `sdf_capsule_f64`, `sdf_torus_f64`, `sdf_superquadric_f64`, `smin_*`, `ot_centroid_morph_sdf`), `kinematics` (`SpringParams`, `SpringState`, `spring_eval_f64`, `spring_settle_time`, `PeriodicOscillator`, `VectorField3D`, `PlummerGravityField`, `LambOseenVortexField`, `WendlandCursorField`, `fd_divergence_f64`, `fd_curl_f64`, `rk4_step_guarded`, `trace_streamline_rk4`), `perceptual` (`ConformanceTier`, `MotionProfile`, `resolve_motion_profile` `K-P-4`, `EffectiveDisplay`, `DiffuminationParams`, `ParallaxParams`, `EasingCurve`, `SpringEasing`, `sample_uniform_cardinal_spline_vec3`), `scene_prim` (`RenderPrimitive`, `PrimitiveGeom` [14 variants], `Camera3D`, `Q16RebaseTransform`), `splat` (`GaussianSplat3D`, `GaussianSplat2D`, `SplatRenderMode`) |
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-font` | `FontMode` (`Mode1MinkowskiStroke` `<= 10 KB` ROM / `Mode2MultiMasterClosed`), `VuxFontMetrics`, `OverflowPolicy`, `check_nyquist_legibility_px`, UAX #9 BiDi, UAX #29 graphemes |
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-bsp` | `RenderBsp3D` (`MAX_RENDER_BSP_DEPTH = 64`, `BspTraverseOrder`, `DynamicSlab`, `PortalAperture`), `RenderBspSliceQ30`, `VuxbView` + `bfos_prune_dp` + `WelfordColumnStats` ($O(h)$ streaming `query_point`/`query_range`/`query_knn`/`query_aggregate`), `StiefelFrame` (thin SVD + Padé(13) geodesic + `trustworthiness_tk`), `VuxsView` |
| **Tier 0** (`0` ext deps) | `vux-splat` | `SplatCloud`, `CoordSystem`, clean-room `gzip`, `ply`, `spz`, `gltf_splat`, `image2d_fitter` |
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-render` | `DisplayBackend`, `NoStdBackend`, `RenderInput<'a>`, `RenderInputQ16<'a>`, `CameraRig`, 7 `BackendId`s (`BrailleTty`, `Mono1Bit`, `RgbRaster`, `SvgPath`, `PlotterHpgl`, `Canvas2dJs`, `Webgl2Sdf`), `VuxScreenGraph` (`ScreenNode`, `LayoutRule`, `SpringBinding`, `KeyframeTrack`, `VectorFieldSpec`, `StateMachineSpec`, `project_screen`), `NreEngine` (`PortableParitySnapshot`), `Scene3DTessellator` (18-float `72 B` barycentric vertices, 5 GLSL 300 es procedural CAD shaders, `SolidVector`/`OccludedWire`/`XRayWire`), `StudioState` |
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-html` | Iterative HTML5/CSS3D/SVG/MathML compiler (`116` HTML + `22` `<input>` + `26` SVG + `28` MathML), `PresentronDeck` & `PresentronSlideGraph` (`[i32; 3]` coord, `REACH-1`/`REACH-2`, `PRES-1001..1106`), `hci::CANONICAL_87_CATALOG`, `FenwickTree` virtualizer |
| **Tier 0** (`#![no_std]`, `0` ext deps) | `vux-dsl` | `compile_dsl`, `RuntimeWorld`, `Entity`, `GlobalNavigationFsm` (`ViewportConfig`, `ViewportPointer`, breadcrumbs, `MAX_NAV_HISTORY = 256`, `verify_navigation_graph`), `ScopeStore` (5-tier context menus), `EventBus` (Capture/AtTarget/Bubble + `LegacyBlockingBridge`), `VectorUxTestVm` (26 equation assertions) |
| **Tier 1** (`std`, vetted Linebender/Taffy/AccessKit) | `vux-runtime` | `VuxApp` Elm/MVU (`Signal<T>`, `CommandQueue<M>`, `Subscription<M>`, `DslApp`), `Element` builder (`42` constructors), `UiTree` / `UiNodeKind` (`35` variants incl. `Table`, `TreeView`, `SplitPane`, `ColorPicker`, `VectorChart`, `VectorCanvas`, `FileBrowser`, `Modal`, `ToastStack`, `SplatViewport`), `reconcile_trees` ($O(N)$ keyed state preservation), `TaffyLayoutEngine` (`taffy 0.16` + `parley 0.14` LRU cache + `node_layout_fingerprint` + `ComputedLayout::audit_ux_equations`), `VelloVectorRenderer` (`vello_cpu 0.4`, 5-pass 0 B Z-buf, `RenderMode::{Solid, Wireframe}`), `SplatGpuCompositor` (`wgpu 30` 4-pass 0 B Z-buf radix sort), `lower_ui_tree_to_tier0` -> `Tier0VectorScene`, `TextBuffer` (128-step undo, IME wavy Bezier preedit), `KeyMap`, `Theme::{obsidian, porcelain, high_contrast}`, `build_accesskit_tree_update`, `ClipboardPort`/`FileSystemPort`/`AppStorage`/`TaskExecutor`/`VirtualClock`/`StdHttpClient`/`SseParser`, `AppTestHarness<A>` |
| **Tier 2** (`std`) | `vux-genui` | `A2uiSurfaceRegistry` (A2UI v1.0, 14 catalog variants, RFC 6901 JSON-Pointer), `AguiStreamSession` (AG-UI SSE/NDJSON + atomic RFC 6902 JSON-Patch), `McpAppUiResource` (`ui://` + Draft 2020-12 schema), `GenUiVerificationGate` (`GenUiRepairFeedback`) |

---

## 2. IEEE & UI Standards Traceability Matrix (`R1`)

All semantic abstraction layers (`SEM-*`) and domain implementations (`DOM1-*`, `DOM2-*`, `DOM3-*`) obey bidirectional traceability under **IEEE Std 830 / ISO/IEC/IEEE 29148** (`REQ-* -> SEM-* -> DOM*-* -> TEST-*`) across six governing standards:

### 2.1 Master Standards Alignment Matrix

| Standard | Governing Scope | VectorUX Grounding | Mandatory Engineering Invariants (`R2` & `R3`) |
|---|---|---|---|
| **IEEE 754-2019** | Deterministic `binary64`/`binary32` conditioning, NaN/Inf/subnormal safety | `vux_math::det_f64`, `require_finite`, `round_ties_even_f64`, `format_r3`, `Q16`/`Q30`, `f64 -> f32` origin rebasing | 1. **Finite-Input Gate:** All public geometry, grid, scale, and camera APIs reject `NaN`/`±Inf` with `SemError::NonFiniteInput` (`VuxError::NonFiniteInput`).<br>2. **Signed-Zero Normalization:** `-0.0 -> +0.0` before hashing, `r3` formatting, and BSP plane keys.<br>3. **Conditioning Guards:** Preserve subnormals (`5e-324`), clamp denominators ($\varepsilon = 10^{-12}$), and subtract camera origin in `f64` before `f32` GPU upload.<br>4. **Cross-ISA Determinism:** Sorted keys + deterministic `r3` / SHA-256 serialization. |
| **IEEE Std 830 / ISO/IEC/IEEE 29148** | Unambiguous, falsifiable, traceable requirements | `VUX-SPEC-01`–`10`, disjoint diagnostic prefixes (`L-*`, `PRES-*`, `HCI-P-*`, `CERT-*`) | 1. **Bidirectional Traceability:** Every requirement binds `REQ-* -> SEM-* -> DOM*-* -> TEST-*`.<br>2. **Quantitative Thresholds:** Explicit numeric bounds (`<= 1e-4` / `<= 1e-6`, `< 8.33 ms` / `< 16.67 ms`, `>= 4.5:1`, `>= 24×24px`) plus negative controls (`0×0` viewport, `M = 0` data, invalid spans).<br>3. **Disjoint Diagnostics:** `SEM-*`, `DOM1-*`, `DOM2-*`, `DOM3-*` never collide with existing codes. |
| **IEEE Std 1016-2009** | Multi-viewpoint Software Design Descriptions | Tier 0 (`#![no_std]`) vs. Tier 1 (`vux-runtime`) vs. Tier 2 (`vux-genui`) | 1. **Acyclic DAG:** `vux-semantic` depends *only* on core/runtime crates; domain crates (`vux-web`, `vux-viz3d`, `vux-present3d`) depend on `vux-semantic`, **never** on each other.<br>2. **Zero Domain Leakage:** `vux-semantic` contains zero `Bootstrap`, `HTML`, `PowerPoint`, `SlideDeck`, or `Telemetry` identifiers.<br>3. **Explicit Interfaces:** Pure-data state, trait contracts, typed errors, and deterministic lowering adapters. |
| **ISO 9241-110 & ISO 9241-210** | 7 Dialogue Principles & Human-Centered Design | `UxAuditReport`, `vux_html::hci` (87-pattern FSM), `GenUiVerificationGate` | Task suitability (clean progressive disclosure), self-descriptiveness (focus rings, axis units, step progress, breadcrumbs), controllability (undo/redo, jump-back, camera pause/scrub), expectation conformity (`Tab`/`Escape`/`Primary+K`/Arrows + OKLCH `Theme`), error tolerance (non-destructive validation + recovery), and individualization (`MotionProfile`, high contrast). |
| **W3C WCAG 2.1/2.2 (AA/AAA) & WAI-ARIA 1.2** | Perceptual contrast, target size, keyboard/focus, reduced motion, assistive semantics | `wcag_contrast_ratio`, `resolve_motion_profile` (`K-P-4`), `VuxAriaTree`, `build_accesskit_tree_update` | 1. **Contrast:** `>= 4.5:1` normal text, `>= 3.0:1` large text (`>= 24px` or `>= 18.66px @ 700+`) and UI/focus chrome.<br>2. **Target Size (SC 2.5.8):** `>= 24×24px` mandatory on all interactive controls (`>= 44×44px` primary touch targets), enforced by `verify_semantic_grid` (`SemDiagCode::TargetSizeViolation`).<br>3. **Keyboard & Focus:** Deterministic `Tab` order, modal focus trap (`FocusTrapStack`) + real `Command::SetFocusKey` post-reconcile focus restoration.<br>4. **Motion (`SC 2.3.3` / `K-P-4`):** `ua_prefers_reduced` caps `Full -> Reduce` (`parallax <= 0.3 * 200 ED`) and preserves `Still` (`parallax = 0.0`).<br>5. **ARIA/AccessKit:** Valid AccessKit roles (`Group`/`Table`/`Canvas`/`Dialog`/`Alert`), non-empty names, non-empty password `\u{2022}` masking. |
| **WHATWG HTML & CSS Grid / Responsive Specs** | Box model, breakpoints, 8-col Bootstrap-class grid, constraint validation | `vux_html::{w4_forms_inputs, layout3d}`, `vux_runtime::layout` (`taffy 0.16`) | 1. **8-Column Grid Algebra:** $W_{\text{avail}} = W_{\text{content}} - (C - 1)g$ ($C=8$), span $s \in \{1..8\}$, offset $o \in \{0..7\}$ with $s + o \le 8$, visual `order`, row wrapping when $\sum s_i > 8$, and nested 8-col subgrids.<br>2. **Breakpoints:** `xs < 576`, `576 <= sm < 768`, `768 <= md < 992`, `992 <= lg < 1200`, `xl >= 1200`.<br>3. **ValidityState:** `value_missing`, `type_mismatch`, `pattern_mismatch`, `too_short`, `too_long`, `range_underflow`, `range_overflow`, `step_mismatch`, `custom_error`. |

### 2.2 Bidirectional Traceability Matrix (`REQ -> SEM -> DOM -> TEST`)

| Req ID | Semantic Layer (`vux-semantic`) | Domain Realization | Automated Verification |
|---|---|---|---|
| `REQ-SEM-01` | `vux_semantic::layout` (`GridSpec`, `BreakpointSpec`, `ResponsiveValue`, `solve_responsive_grid`) | `vux-web::grid` (8-col Bootstrap-class grid, offsets, gutters, nesting) | `TEST-SEM-LAYOUT-*`, `TEST-DOM1-GRID-*` |
| `REQ-SEM-02` | `vux_semantic::forms` (`FieldSpec`, `FormModel`, `ValidationRule`, `WizardFsm`) | `vux-web::forms` / `wizard`; `vux-viz3d::controls`; `vux-present3d::inspector` | `TEST-SEM-FORM-*`, `TEST-DOM1-FORM-*` |
| `REQ-SEM-03` | `vux_semantic::dataviz` (`Analytical3DScene`, `ScaleMapping`, `LodCulledDataset`, `StreamingRingBuffer`) | `vux-viz3d` (math/bigdata/telemetry); `vux-present3d` (live embedded 3D views) | `TEST-SEM-DATA-*`, `TEST-DOM2-*` |
| `REQ-SEM-04` | `vux_semantic::navigation` (`SpatialGraph`, `NavigatorState`, `CommandRegistry`, `UndoStack`, `FocusTrapStack`) | `vux-present3d::graph`; `vux-web::nav`; `vux-viz3d::presets` | `TEST-SEM-NAV-*`, `TEST-DOM3-REACH-*` |
| `REQ-SEM-05` | `vux_semantic::cinematics` (`CameraPose3D`, `CameraTrajectory`, `TransitionTimeline`, `PerceptualFocusRig`, `ChoreographyClock`) | `vux-present3d::choreography`; `vux-viz3d::orbit`; `vux-web::transitions` | `TEST-SEM-MOTION-*`, `TEST-DOM3-CINEMATIC-*` |
| `REQ-SEM-06` | `vux_semantic::gate` (`SemanticGateReport`, pre-render layout/WCAG/A11y/bounds/motion audit) | All 3 domains + `vux-genui::gate` alignment | `TEST-GATE-*` (incl. negative controls) |

---

## 3. SOTA Engineering Synthesis & VectorUX Mechanism Selection

### 3.1 Five SOTA Domains Mapped to VectorUX

1. **SOTA UI Building:** Combines Elm/MVU (`VuxApp::view`/`update`/`CommandQueue`/`Subscription`) + `Signal<T>` reactivity with $O(N)$ keyed reconciliation (`reconcile_trees`) and retained `TaffyLayoutEngine` + `Parley` 128-bit `TextCacheKey` shaping. Algebraic grid constraints compute exact breakpoint-resolved track widths before lowering into `Taffy`, while `VelloVectorRenderer` enforces 5-pass 0-B Z-buffer compositing + `RenderMode::Wireframe`.
2. **Generative UI (GenUI):** `vux-genui` unifies A2UI v1.0 (`a2ui.rs`), AG-UI streaming JSON-Patch (`agui.rs`), MCP Apps `ui://` constrained JSON Schemas (`mcp_apps.rs`), and the `GenUiVerificationGate` (`gate.rs`). `VUX-SPEC-11` elevates this pre-render verification pattern into `vux_semantic::gate` so deterministic non-LLM UIs in Domains 1–3 enforce the exact same mathematical guarantees.
3. **Wizard Patterns:** Models multi-step flows as deterministic FSMs (`WizardFsm`, aligned with `vux_html::hci`) supporting conditional branching, per-field `{ value, dirty, touched, errors }` state, per-step and cross-step validation (marking downstream dependent steps `NeedsReview` without erasing input), non-linear jump-back, progress telemetry, and snapshot recovery.
4. **Core UX Patterns:** Unified semantic contracts in `vux-semantic::navigation` and `forms` cover: Command Palette (`Primary+K` + `vux_dsl::intellisense::score_fuzzy`), Progressive Disclosure (`Accordion`/`Tabs`/Inspector drawers), Optimistic Feedback (`CorrelationId` tickets + rollback), bounded `NotificationQueue` (`statusPersistMs >= 5000`, hover/focus pause), `FocusTrapStack` with exact `return_focus_id`, Pass-4 edge-flipped `ContextMenu`, `UndoStack<C>` (`>= 128` depth), and algebraic `Loadable<T>` (`Empty | Loading | Ready | Error`).
5. **Video Game UX/UI for Cinematic Immersion:**
   - **4-Layer Diegetic Taxonomy (Pure-Vector):**
     1. *Diegetic UI*: 3D world-space node badges, SDF status rings, and spline connectors depth-attenuated via `vux_math::perceptual::sample_diffumination`.
     2. *Spatial UI*: 3D coordinate axes, bounding wireframes, focus brackets, and camera-rail preview curves projected via `Camera3D` + `RenderBsp3D`.
     3. *Meta UI*: Focus-invariant parallax (`compute_parallax`), transition wipes, and subtle pure-vector vignette/reticle overlays.
     4. *Non-Diegetic HUD*: High-density crisp skewed/chamfered vector cockpit panels, minimap, sparklines, and timeline controls (`>= 4.5:1` OKLCH contrast).
   - **Motion & Camera Choreography:** Critically damped springs ($\zeta = 1.0$, `spring_eval_f64` + `spring_settle_time`) for zero-overshoot settle, bounded tactile micro-bounce ($0.7 \le \zeta < 1.0$) under `MotionProfile::Full` only, `catmull_rom_centripetal` ($\alpha = 0.5$) & `sample_uniform_cardinal_spline_vec3` 6-DOF rails, live `RenderMode::Wireframe` X-ray dissection, and strict `K-P-4` `resolve_motion_profile` gating (`Still` -> `parallax = 0.0` + instant snap).

### 3.2 VectorUX Application Mechanism Evaluation

| Mechanism | Strengths | Gaps / Constraints | Role in `VUX-SPEC-11` |
|---|---|---|---|
| **Tier 1 `VuxApp` + `Element` + `TaffyLayoutEngine` + `VelloVectorRenderer` + `SplatGpuCompositor` + `AppTestHarness`** | `< 8.33 ms` warm frame time, 35 pure-vector widgets, 36 icons, Parley multi-script, AccessKit, clipboard/IME/FS/HTTP, deterministic headless CI harness | Requires `node_layout_fingerprint` + per-row `taffy::GridPlacement` lowering (since `taffy::Style` lacks CSS `order`); `VectorCanvas` needs `CanvasPointerDown`/`CanvasPointerDrag`/`CanvasWheel` + `Action::Focus` | **Primary host runtime** for all R2 adapters and all 3 R3 domain apps |
| **Tier 0 `VUX-DSL` + `RuntimeWorld` + `GlobalNavigationFsm`** | `#![no_std]` cross-ISA parity, built-in `GlobalNavigationFsm`, `ScopeStore`, `EventBus`, `VectorUxTestVm` | Sandboxed AST (`MAX_EXPR_DEPTH = 64`) not suited for 50k-point data buffers or generic Rust domain logic | Design pattern & optional scripting bridge; `GlobalNavigationFsm` patterns mirrored/reused in `vux-semantic::navigation` |
| **Tier 0 `vux-math` + `vux-bsp` + `vux-render` (`CameraRig`, `RenderBsp3D`, `VuxbView`, `StiefelFrame`, `Scene3DTessellator`)** | True 3D `PrimitiveGeom`s, `0 B` Z-buffer BSP, $N$-D Stiefel SVD/Padé(13), `VUXB` LOD/range queries, `Det_f64` | `StudioState` lacks Taffy/Parley/AccessKit; WebGL2 shaders target browser rather than `winit` | **Core analytical 3D math/BSP/Stiefel/spline kernel** projected into `VectorCanvas` (CPU/CI/SVG parity) and `SplatViewport` (`wgpu` GPU) |
| **Tier 0 `vux-html::presentron`** | `PresentronSlideGraph` (`[i32; 3]`, `REACH-1`/`REACH-2`, `PRES-*`) + `K-P-4` motion lattice | No interactive runtime or 6-DOF spline rails | **Foundational 3D graph & reachability validator** consumed directly by Domain 3 (`vux-present3d`) alongside `vux-semantic::navigation` |
| **Tier 2 `vux-genui`** | A2UI/AG-UI/MCP Apps + `GenUiVerificationGate` | Closed 14-widget catalog | Optional live agentic surface integration; pattern source for `vux_semantic::gate` |

---

## 4. R2 & R3 System Architecture

### 4.1 Workspace Crate Topology (Zero Cross-Domain Coupling)

- **`crates/vux-runtime` (surgical non-breaking enablers):**
  - `LayoutStyle`: `grid_col_span`, `grid_col_start`, `row_gap`, `column_gap` wired into `taffy::Style`, `node_layout_fingerprint` (`layout.rs`), and `Element` (`builder.rs`).
  - `VectorCanvas` & `SplatViewport`: `VectorDrawCmd::{Line, Rect, Circle, Polyline, CubicBezier, Polygon, Text}` with inset border-safe clipping in `VelloVectorRenderer` & exact 2D Liang-Barsky/Sutherland-Hodgman clipping in `bridge_tier0.rs` (`0 <text>`, `0 <image>`); analytical CPU fallback rendering for `SplatViewport` when `skip_splat_viewports == false`; `UiEvent::{CanvasPointerDown, CanvasPointerDrag, CanvasPointerUp, CanvasWheel}` + `VuxApp::on_ui_event_with_tree` + `UiTree::key_of` + `Command::SetFocusKey` + AccessKit `Action::Focus`.
- **`crates/vux-cli` (First-Class Production Dogfooding):**
  - `vux demo <web|viz3d|present3d> [--mode ...] [--width W] [--height H] [--snapshot out.png] [--svg out.svg] [--wireframe]` launches live interactive `run_vux_app` windows or deterministic headless proof artifacts for all 3 domains.
- **`crates/vux-semantic` (R2 Tier-1 `std` crate — `#![forbid(unsafe_code)]`, `0` direct third-party dependencies in `Cargo.toml`, `0` new external crates in `Cargo.lock`):**
  - `layout.rs`: `BreakpointTier`, `BreakpointSpec`, `ResponsiveValue<T>`, `GridSpec`, `GridItemSpec`, `GridTrackLayout`, `solve_responsive_grid`, `lower_grid_to_element` (sorting by `(order, original_index)` and emitting per-row `grid(columns)` containers for exact Taffy placement).
  - `forms.rs`: `FieldValue`, `SemanticFieldKind`, `ValidationRule`, `ValidityState`, `FieldSpec`, `FormModel`, `WizardFsm`, `WizardStepSpec`, `WizardTransition`, `lower_form_to_element`.
  - `dataviz.rs`: `DataSeriesSpec` (`ExplicitCurve2D`, `ParametricCurve3D`, `ExplicitSurface3D`, `ImplicitSdf3D`, `VectorField3D`, `Scatter3D`, `Bar3D`, `ParallelCoords3D`, `IntervalHierarchySpan`, `TopologyNodeGraph`), `ScaleMapping`, `ColorRamp`, `LodCulledDataset`, `Analytical3DScene`, `StreamingRingBuffer<T>`, `project_scene_to_vector_canvas`, `lower_to_splat_viewport`.
  - `navigation.rs`: `SpatialNodeId`, `SemanticCoord`, `NavigationEdge`, `EdgeKind`, `SpatialGraph` (static `REACH-1`/`REACH-2` + cycle/collision verification), `NavigatorState`, `CommandRegistry`, `UndoStack<C>`, `FocusTrapStack`, `Loadable<T>`.
  - `cinematics.rs`: `CameraPose3D`, `CameraKeyframe`, `CameraTrajectory` (centripetal Catmull-Rom, Cardinal spline, cubic Bézier, Spring-driven, plus shortest-arc `up`/`roll` interpolation), `TransitionTimeline`, `PerceptualFocusRig`, `ChoreographyClock`.
  - `gate.rs`: `SemanticGateReport`, `SemanticGateViolation`, `SemDiagCode`, deterministic verification across all 5 semantic layers.
- **Sequential Domain Crates (R3 — `#![forbid(unsafe_code)]`, `0` new external deps, ZERO sibling imports):**
  - **`crates/vux-web`** (Domain 1): Bootstrap-class 8-column grid (`xs`/`sm`/`md`/`lg`/`xl`, `col-1..8`, `offset-0..7`, `order`, gutters, nesting) + form/wizard workbench consuming `vux-semantic::{layout, forms, navigation, cinematics, gate}`.
  - **`crates/vux-viz3d`** (Domain 2): 3D math plotter (explicit $z=f(x,y)$, parametric, implicit SDF, `VectorField3D` + RK4 streamlines), high-volume big-data visualizer (`VUXB` / `StiefelFrame` / LOD `VectorCanvas` + `SplatViewport`), and live 3D telemetry cockpit (ring buffers, node-health topology, flame bars) consuming `vux-semantic::{dataviz, layout, forms, navigation, cinematics, gate}`.
  - **`crates/vux-present3d`** (Domain 3): Multidimensional 3D graph presentation authoring & playback engine (`PresentronSlideGraph` + `SpatialGraph` + 6-DOF `CameraTrajectory` + `PerceptualFocusRig` + live embedded `vux-semantic::dataviz` 3D views & interactive `forms` widgets + X-Ray `RenderMode::Wireframe` + `K-P-4` `Full`/`Reduce`/`Still`) — depends ONLY on `vux-semantic` + core crates, **never** on `vux-web` or `vux-viz3d`.

---

## 5. Multi-Criterion Evaluation Rubrics (`Rubrics A–E`)

Each rubric uses a **0–100 weighted scale**. A deliverable PASSES only if it meets **both** the minimum total score threshold AND **zero critical gap disqualifiers**.

### 5.1 Rubric A — Research & Standards Alignment Rubric (`R1`)

**Pass Threshold:** `>= 85 / 100` AND **0 Critical Disqualifiers**.

| Criterion | Weight | Scoring Anchors (`0` / `50` / `100`) |
|---|---:|---|
| **A1. SOTA Completeness (5 Areas)** | 25% | `0`: Missing >=1 SOTA area. `50`: Superficial overview. `100`: Deep, actionable engineering coverage of UI Building, GenUI (A2UI/AG-UI/MCP Apps/Gate), Wizard FSMs, UX Patterns, and Video Game Cinematic UX. |
| **A2. IEEE & UI Standards Traceability** | 25% | `0`: Standards name-dropped without invariants. `50`: Partial mapping. `100`: Exact equations/rules mapped for IEEE 754-2019, IEEE 830/29148, IEEE 1016, ISO 9241-110/210, WCAG 2.1/2.2 + ARIA 1.2, and WHATWG/CSS Grid with `REQ->SEM->DOM->TEST` IDs. |
| **A3. Grounding in VectorUX Architecture** | 20% | `0`: Invents non-existent APIs or ignores existing crates. `50`: Generic mapping. `100`: Accurately maps to verified existing modules (`vux-math`, `vux-bsp`, `vux-html::hci`/`presentron`, `vux-runtime`, `vux-genui`) respecting Tier-0/Tier-1 boundaries and zero-Z-buffer Vector Law. |
| **A4. Cinematic Game-UX Applicability** | 15% | `0`: Generic web animations only. `50`: Mentions springs/camera. `100`: Concrete diegetic/spatial/meta/HUD taxonomy, critically damped springs, Catmull-Rom 6-DOF rails, wireframe X-ray, `<8.33/16.67 ms` budgets, and `K-P-4` reduced-motion enforcement. |
| **A5. Rubric & Verification Rigor** | 15% | `0`: Subjective pass/fail criteria. `50`: Qualitative checklists. `100`: Quantitative, falsifiable rubrics (`A–E`) with numeric thresholds and negative controls. |

*Disqualifiers:* Recommends copying OSS core logic or adding new external core frameworks; omits any of the 5 SOTA areas or 6 standard families; violates `K-P-4` reduced-motion or zero-Z-buffer / pure-vector constraints.

### 5.2 Rubric B — Semantic Abstraction Layer Contract Rubric (`R2`)

**Pass Threshold:** `>= 90 / 100` AND **0 Critical Disqualifiers**.

| Criterion | Weight | Scoring Anchors (`0` / `50` / `100`) |
|---|---:|---|
| **B1. Zero Domain Leakage (IEEE 1016)** | 25% | `0`: Semantic types import or name domain structs/CSS classes. `50`: Minor leaky helpers. `100`: 100% domain-agnostic contracts; static grep/AST + dependency audit confirms zero domain references inside `vux-semantic`. |
| **B2. Cross-Domain Reuse & Zero Duplication** | 25% | `0`: Domains reimplement grid/form/nav/motion locally. `50`: Partial sharing. `100`: Cross-domain conformance tests prove Domain 1, 2, and 3 consume the exact same `vux-semantic` types/solvers with zero duplicated core logic. |
| **B3. IEEE 754-2019 Numerical Conditioning** | 15% | `0`: `NaN`/`Inf` panics or silently propagates. `50`: Partial checks. `100`: Every boundary rejects non-finite inputs, normalizes `-0.0`, guards division by zero, and yields cross-ISA deterministic outputs. |
| **B4. Pre-Render Gate & Accessibility Readiness** | 20% | `0`: No pre-render checks. `50`: Contrast-only check. `100`: `sem-gate` enforces layout non-overlap, OKLCH WCAG contrast, `>=24×24px` target size, focus trap/return, ARIA roles, and `K-P-4` motion caps with negative-control tests. |
| **B5. Clean-Room & Zero-Unsafe Compliance** | 15% | `0`: Adds new external core crates or `unsafe`. `100`: `#![forbid(unsafe_code)]`, 0 direct external dependencies in `vux-semantic/Cargo.toml`, 0 new external crates in `Cargo.lock`, 0 copied OSS code, `clippy -D warnings` clean. |

*Disqualifiers:* Domain leakage into `vux-semantic`; duplicated core semantic logic across domains; any `NaN`/`Inf` panic; any new external core dependency or `unsafe` block.

### 5.3 Rubric C — Domain 1: Web Replacement Rubric (`R3.1`)

**Pass Threshold:** `>= 88 / 100` AND **0 Critical Disqualifiers**.

| Criterion | Weight | Scoring Anchors (`0` / `50` / `100`) |
|---|---:|---|
| **C1. 8-Column Responsive Grid Math** | 30% | `0`: Hardcoded widths or wrong column count. `50`: Fixed 8 cols without offset/order/wrap. `100`: Exact 8-col Bootstrap-class semantics (`container`, `row`, `col-1..8`, `offset-0..7`, `order`, gutters, automatic >8 wrap, nested subgrids) verified across `xs`/`sm`/`md`/`lg`/`xl` breakpoints. |
| **C2. Breakpoint Viewport Determinism** | 20% | `0`: Single viewport size only. `50`: Desktop + mobile only without boundary tests. `100`: Mobile-first cascade verified at exact breakpoint boundaries (`575/576`, `767/768`, `991/992`, `1199/1200`), container max-widths (`100%`, `540`, `720`, `960`, `1140`, `Fluid`), and `0×0` safe degenerate guard. |
| **C3. Form & Wizard Constraint Validation** | 25% | `0`: Unvalidated inputs. `50`: Basic required check only. `100`: Full `ValidityState` suite (`valueMissing`, `typeMismatch`, `patternMismatch`, `rangeUnderflow/Overflow`, `stepMismatch`, `tooShort/Long`, `customError`), dirty/touched state, multi-step wizard FSM with jump-back preservation across both desktop and mobile viewports. |
| **C4. WCAG 2.1/2.2 & WAI-ARIA 1.2 Parity** | 15% | `0`: Fails contrast or keyboard nav. `50`: Passes contrast only. `100`: `>=4.5:1` text / `>=3.0:1` UI contrast, `>=24×24px` targets, full `Tab`/Arrow/Escape keyboard nav, modal focus trap/return, live error announcements, password `U+2022` masking. |
| **C5. Pure-Vector & Spec Parity** | 10% | `0`: Uses raster/HTML DOM cheats. `100`: 100% pure-vector lowering (`UiTree` / `Tier0VectorScene`), `RenderMode::Wireframe`, zero overlap, deterministic snapshot hash. |

*Disqualifiers:* Column math mismatch (`offset + span > 8` unchecked or wrong pixel width); missing desktop/mobile form & breakpoint parity; cleartext password exposure in ARIA/render output; interactive target `< 24×24px` or contrast `< 4.5:1` failing unchecked.

### 5.4 Rubric D — Domain 2: 3D Visualization Rubric (`R3.2`)

**Pass Threshold:** `>= 88 / 100` AND **0 Critical Disqualifiers**.

| Criterion | Weight | Scoring Anchors (`0` / `50` / `100`) |
|---|---:|---|
| **D1. Mathematical Graphing Accuracy** | 25% | `0`: Visual approximation without ground-truth bounds. `50`: 2D curves only. `100`: Exact parametric curves, implicit/explicit 3D surfaces $z = f(x,y)$, vector fields, and analytical derivatives/normals verified against known closed-form reference solutions (`rel/abs error <= 1e-6` in `f64`, `<= 1e-4` projected). |
| **D2. 3D Projection, BSP & Occlusion Correctness** | 25% | `0`: Z-fighting or unsorted overlap. `50`: Painter sort by centroid only. `100`: Camera-relative `f64 -> f32` origin rebasing, Tier-2 BSP visibility (`z_buffer_bytes == 0`), Beer-Lambert depth cues, accurate 3D-to-2D hit-testing & screen-space callouts. |
| **D3. Big-Data Visualization & Frame-Time Budget** | 25% | `0`: Linear brute-force stalls frame time. `50`: Renders `<1k` points only. `100`: Handles high-volume data (`>= 10,000`–`50,000` points/series) via deterministic LOD/decimation/Tier-1 `VUXB` + `StiefelFrame` within `< 16.67 ms` (60 FPS) / `< 8.33 ms` (120 FPS target) verified by wall-clock benchmark harness (`--release`). |
| **D4. Live Application Telemetry Binding** | 15% | `0`: Static mock arrays only. `50`: Single scalar counter. `100`: Streaming time-series/flame/node-health topology bound via `StreamingRingBuffer` & `Signal` reactivity with live threshold alerts (`OKLCH` optimal/suboptimal/critical). |
| **D5. Accessibility & Wireframe Auditability** | 10% | `0`: Inaccessible canvas blob. `100`: `Role::Canvas`/`GraphicsDocument`/`GraphicsObject` structural summaries, keyboard/pointer orbit/zoom/inspect, `RenderMode::Wireframe` audit, WCAG contrast on all HUD axes/legends. |

*Disqualifiers:* `NaN`/`Inf` singularities crash surface plotter; Z-order inversions in 3D geometry; unmeasured or failing frame-time budget on high-volume dataset; non-deterministic plot output.

### 5.5 Rubric E — Domain 3: Sequenced 3D Presentation & Cinematic UX Rubric (`R3.3`)

**Pass Threshold:** `>= 90 / 100` AND **0 Critical Disqualifiers**.

| Criterion | Weight | Scoring Anchors (`0` / `50` / `100`) |
|---|---:|---|
| **E1. Multidimensional 3D Graph Authoring & Topology** | 20% | `0`: Linear 1D slide array disguised in 3D. `50`: Static 2D grid. `100`: Arbitrary multidimensional (`N >= 3` / multi-axis) directed/lattice graph with runtime node/edge/keyframe authoring + `Undo`/`Redo`, branching edges, semantic clusters, `REACH-1`/`REACH-2` verification, and non-collinear spatial layout. |
| **E2. Camera-Path Smoothness & Choreography** | 25% | `0`: Instant teleport or linear jitter. `50`: Straight-line lerp with abrupt velocity snaps. `100`: $C^1$-smooth centripetal Catmull-Rom / Cardinal 6-DOF rails, smooth look-at target & shortest-arc `up`/`roll` interpolation, FOV breathing, critically damped settle (`zeta = 1.0`), zero gimbal lock or velocity spikes. |
| **E3. Capabilities Impossible in 2D PowerPoint** | 20% | `0`: Just sliding flat rectangles. `50`: Basic 3D card flip. `100`: Live interactive capabilities impossible in 2D decks: (a) spatial 3D graph fly-through & non-linear branch detours, (b) live embedded interactive 3D math/telemetry nodes & sliders during playback, (c) multi-layer depth parallax & Beer-Lambert focus isolation, (d) live X-ray/Wireframe structural dissection (`RenderMode::Wireframe`). |
| **E4. Diegetic & Cinematic Game-UX Polish** | 20% | `0`: Unstyled boxes. `50`: Basic shadows/borders. `100`: Cohesive 4-layer UI (diegetic 3D node badges, spatial edge callouts, meta focus vignette/parallax, crisp HUD timeline + `Primary+K` presenter command palette + speaker notes/minimap), strictly pure-vector at `< 16.67 ms` (`--release`). |
| **E5. Accessibility & Reduced-Motion (`K-P-4`)** | 15% | `0`: Motion sickness hazard with no override. `50`: Motion toggle exists but leaks parallax. `100`: Full `K-P-4` `Full`/`Reduce`/`Still` compliance (`Still` forces `parallax = 0.0` and instant clean cuts), keyboard graph traversal (`Arrows`, `Enter` drill-down, `Space`/`N`/`P`), and live `AccessKit` slide announcements. |

*Disqualifiers:* Deck is merely a linear 1D list (`0..N-1`) lacking true multidimensional graph navigation; camera jumps/teleports under `MotionProfile::Full` or retains parallax/oscillation under `MotionProfile::Still`; scripted visual walkthrough fails to demonstrate live 3D capabilities impossible in 2D PowerPoint; missing keyboard/ARIA slide navigation.
