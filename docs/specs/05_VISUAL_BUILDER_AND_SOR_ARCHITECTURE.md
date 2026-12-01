# VectorUXFramework — BMAD Phase 5: Visual Screen Builder & Equation-SoR Multi-Runtime Architecture

**Document ID:** `VUX-SPEC-05`  
**Document Status:** BMAD Finalized Deliverable (Grounded in `screen_sor.rs`, `vux-cli`, `proofs/`, and `TEST_INFRA.md`)  
**Authoring Party:** BMAD Core Architecture & Dual-Audience UX Party (PM, BA, Systems Architect, UX/UI Lead, Tech Lead, QA Architect, Red-Team Auditor)  
**Upstream Normative Specifications:**
- `VUX-SPEC-01`: `docs/specs/01_DOMAIN_ANALYSIS_AND_SOTA.md`
- `VUX-SPEC-02`: `docs/specs/02_PRD.md`
- `VUX-SPEC-03`: `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md`
- `VUX-SPEC-04`: `docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md`
- Normative SoR Module: `crates/vux-render/src/screen_sor.rs`
- Normative Geometry Modules: `crates/vux-math/src/scene_prim.rs`, `crates/vux-math/src/scene_prim_q16.rs`
- Proof Ledger: `proofs/ledger_manifest.json` (`51` sealed proof & specification files)

**Absolute Core Policy & Anti-Hallucination Rule:**  
VectorUX strictly prohibits OSS code copying (never copying from existing open-source projects for core logic) and forbids pre-built third-party libraries, external frameworks, or external crates (`Cargo.toml` and `Cargo.lock` maintain strictly `6` workspace `[[package]]` entries with zero external dependencies, `#![forbid(unsafe_code)]` across all `6` core crates, and zero `unsafe {}` blocks across all shims). Every quantitative metric in this specification is anchored verbatim to committed machine-readable receipts in `proofs/`.

---

## Normative Governance Enforcement Matrix (`DIR-01`–`DIR-06`)

| Directive | Normative Mandate | Architectural & Visual-Builder Enforcement |
|---|---|---|
| **`DIR-01`** | **Vector Law & Zero-Raster / Zero-OS-Font Invariant** | Every visible primitive, glyph (`vux-font`), control, and studio widget evaluates strictly from analytical parametric or SDF equations with `0 B` hardware Z-buffer. `fillText`, `strokeText`, `measureText`, `drawImage`, `putImageData`, `new Image`, `createImageBitmap`, and SVG `<text>` are strictly forbidden (`zero_banned_js_tokens: true` in `proofs/ledger_manifest.json`). |
| **`DIR-02`** | **Zero Third-Party Dependencies & Zero `unsafe` Blocks** | All `6` core crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-cli`) enforce `#![forbid(unsafe_code)]` with zero external crates (`zero_third_party_deps: true`, `zero_unsafe_blocks: true` in `proofs/ledger_manifest.json`). Shims (`vux-thumb-harness`, `vux-wasm-shim`) enforce `#![deny(unsafe_code)]`, `0` `unsafe {}` blocks, and `0` WASM host imports. |
| **`DIR-03`** | **Class 1A ARMv6-M Zero-Float & Zero-Alloc Isolation** | `vux-render --no-default-features --target thumbv6m-none-eabi` compiles unconditionally with `0` `__aeabi_d*`, `0` `__aeabi_f*`, `0` `__rust_alloc*`, and `0` 64-bit inner-loop raster ops (`ScreenDiagnosticsQ16` and `ScreenProjectionQ16<'a>` live outside `#[cfg(feature = "f64")]`). |
| **`DIR-04`** | **Empirical Burden of Proof & Honest Constraint Disclosure** | Every hardware budget, cycle bound, contrast audit, and determinism claim maps to SHA-256 receipts in `proofs/` and `vux screen` outputs. Hardware ceilings (`D_Q = [-128, +128]`, `5x7` Nyquist glyph legibility, `8,192 B` Braille PTY cap) are explicitly surfaced via `TargetDiagnostics` and `ScreenDiagnosticsQ16`. |
| **`DIR-05`** | **Pure-Vector Zero-HTML/CSS Studio & Occlusion Invariant** | `studio/index.html` contains strictly `<canvas id="vux">` + minimal WebGL2/WASM `<script type="module">` (`body_child_tags: ["CANVAS", "SCRIPT"]`, `dom_inner_text_len: 0`, `zero_html_css_studio_ui: true`). `tailwindcss` is forbidden. All UI chrome, `Play`/`Craft`/`Engineer` controls, and 3D scenes support full wireframe and `RenderBsp3D` occlusion with `0 B` Z-buffer. |
| **`DIR-06`** | **Continuous Living Whitepaper Synchronization** | `docs/whitepaper/VECTORUX_WHITEPAPER.md` and `proofs/ledger_manifest.json` remain cryptographically sealed and verifiable via `vux whitepaper verify` and `n1 verify --local-only`. |

### Grounded Empirical Proof Baseline (`proofs/`)

| Verified Workspace Metric | Measured Value | Proof Receipt Source |
|---|---|---|
| ARMv6-M Class 1A Core Flash (`.text` + `.rodata`) | **`25,891 B`** (`25,408 B` `.text` + `483 B` `.rodata`, `0 B` `.data`) | `proofs/cross_isa/thumbv6m_elf_audit.json`, `proofs/adr/adr01_stack_parity.json` |
| ARMv6-M Class 1A Static SRAM (`.bss`) | **`1,040 B`** (`<= 16,384 B` cap; `0` `alloc`, `0` soft-float) | `proofs/cross_isa/thumbv6m_elf_audit.json` |
| ARMv6-M Q16 Math Kernel vs Soft-Float `f64` | **`6,056 B`** vs **`19,708 B`** (`3.2543x` Flash reduction) | `proofs/cross_isa/thumbv6m_elf_audit.json`, `proofs/adr/adr03_q16_vs_softfloat.json` |
| ARMv6-M `mono_1bit` `128x64` Frame Cycles | **`227,507`** weighted cycles (`<= 2,000,000` cap, `0` 64-bit inner ops) | `proofs/adr/adr03_q16_vs_softfloat.json` |
| `vux-font` Analytical Tier-1 Glyphs & ROM | **`486`** glyphs (`6,088 B` core ROM, `20,254 B` full Mode 1, `0 B` delta RAM `1x->1000x`, `0.006132 px` Hausdorff) | `proofs/adr/adr06_font_modes.json` |
| Z-Buffer Allocation Across All 7 Backends & Studio | **`0 B`** (`z_buffer_bytes: 0`, `DEPTH_BITS == 0`, `STENCIL_BITS == 0`) | `proofs/renders/manifest.json`, `proofs/renders/studio_wasm32_webgl2_e2e.json` |
| Class 0 `braille_tty` PTY Frame Cap & Showcase | **`8,192 B`** cap (`BRAILLE_MAX_FRAME_BYTES`), **`5,784 B`** (`80x24` showcase) | `proofs/renders/manifest.json` |
| Class 1A `mono_1bit` `128x64` PBM P4 Showcase | **`1,034 B`** (`P4\n128 64\n` + `1,024 B` packed 1-bit VRAM) | `proofs/renders/manifest.json` |
| Class 3 WASM32 Studio (`DIR-01`, `DIR-02`, `DIR-05`) | **`0`** WASM imports (`3,113,085 B` `.wasm`), **`0`** DOM UI elements, **`0 B`** 120-frame leak, **`13,016`** extra X-RAY px, `22.1 ms` median / `25.5 ms` p99 (120 frames) | `proofs/renders/studio_wasm32_webgl2_e2e.json` |

---

## 1. Executive Design Thesis & Dual-Audience Problem Statement

Visual UI authoring tools historically fail when forced to bridge novice accessibility and demanding production engineering:

1. **The Toy-vs-Pro Schism:** Child-friendly block environments hide structural types, coordinate spaces, and deterministic state lifecycles behind closed toy sandboxes, whereas professional design/engine tools expose hundreds of nested inspectors, shader graphs, and layout matrices on first launch—overwhelming beginners.
2. **The Lossy Export Trap:** Design tools store scenes in proprietary DOM/vector hybrids and "export" lossy snapshots (rasterized PNG atlases, flat CSS snippets, baked animation keyframes) to downstream runtimes, severing round-trip parity between visual editing and production builds.
3. **Raster & Hardware Lock-In:** Conventional UI builders assume hardware floating-point units, GPU Z-buffers, OS font rasterizers (`FreeType`, `DirectWrite`, `CoreText`), and megabytes of RGBA framebuffers—excluding `128x64` ARMv6-M OLEDs, `80x24` Braille terminals, and HPGL pen plotters.

VectorUX resolves all three defects by elevating **`VuxScreenGraph`**—a pure-Rust, finite-guarded, canonically serialized analytical equation graph—to the sole **immutable System of Record (SoR)**, paired with **3-tier Progressive Disclosure (`Play` $\to$ `Craft` $\to$ `Engineer`)** inside a zero-HTML/CSS WebGL2 studio (`DIR-05`) and **stateless runtime projection** (`project_screen`) across Application UI, Gaming UI, Cinematic UI, and Physical Display targets.

---

## 2. Comparative Tool Research Across UI Domains

All tool evaluations below cite primary official documentation URLs. VectorUX studies interaction models and architectural invariants conceptually without copying any open-source code or adopting external frameworks.

### 2.1 Application UI Tools (4 Evaluated)

| Tool | Primary Documentation URL | Authoring Paradigm & Strengths | Architectural / Dual-Audience Limitations vs VectorUX SoR |
|---|---|---|---|
| **Figma** | `https://help.figma.com/hc/en-us/articles/360040451373-Guide-to-auto-layout` `https://help.figma.com/hc/en-us/articles/14737220803479-Guide-to-variables` `https://help.figma.com/hc/en-us/articles/15159495796247-Variables-in-Dev-Mode` `https://help.figma.com/hc/en-us/articles/360039957734-Apply-constraints-to-define-how-layers-resize` | Direct-manipulation vector canvas with Auto Layout flex stacking, constraint pins, and typed design variables exposed in Dev Mode. | Proprietary cloud document model; Dev Mode requires codegen export rather than sharing an executable runtime SoR; relies on OS/browser font rasterization and pixel-grid compositing. |
| **Penpot** | `https://help.penpot.app/` | Open-source SVG/CSS-native vector design workspace with flex/grid layout rules aligned directly with web standards. | Coupled to browser DOM/CSS layout and SVG `<text>` OS font pipelines; lacks 3D zero-Z BSP occlusion, ODE spring dynamics, and fixed-point MCU projection. |
| **SwiftUI + Xcode Previews** | `https://developer.apple.com/swiftui/` `https://developer.apple.com/documentation/xcode/previewing-your-apps-interface-in-xcode` `https://developer.apple.com/documentation/xcode/interacting-with-previews-in-the-canvas` | Bidirectional canvas-to-code SoR synchronization: dragging or inspecting in the live canvas edits the declarative Swift source directly without a separate design file. | Platform-locked to Apple OS/Metal/CoreText runtimes; declarative DSL syntax has a steep initial barrier for children compared to typed snap blocks. |
| **FlutterFlow** | `https://docs.flutterflow.io/` | Visual widget-tree builder with drag-and-drop containers, visual action flowcharts, and state bindings generating Flutter Dart code. | Heavy one-way framework code generation tied to the Skia/Impeller rasterizer and Dart VM; unsuitable for `thumbv6m-none-eabi` bare-metal targets. |

### 2.2 Gaming UI Tools (3 Evaluated)

| Tool | Primary Documentation URL | Authoring Paradigm & Strengths | Architectural / Dual-Audience Limitations vs VectorUX SoR |
|---|---|---|---|
| **Unreal Engine UMG & CommonUI** | `https://dev.epicgames.com/documentation/en-us/unreal-engine/umg-ui-designer-for-unreal-engine` `https://dev.epicgames.com/documentation/en-us/unreal-engine/common-ui-plugin-for-advanced-user-interfaces-in-unreal-engine` | Visual hierarchy designer with anchor presets, Blueprint visual scripting, and CommonUI cross-platform gamepad focus routing. | Requires full Unreal Slate/RHI GPU pipeline, texture/MSDF font atlases, and multi-hundred-MB engine runtime; high UI density overwhelms novice creators. |
| **Unity UI Toolkit & UI Builder** | `https://docs.unity3d.com/Manual/UIE-introduction.html` `https://docs.unity3d.com/Manual/UIBuilder.html` `https://docs.unity3d.com/Manual/UIE-UXML.html` `https://docs.unity3d.com/Manual/UIE-USS.html` `https://docs.unity3d.com/Manual/UIE-LayoutEngine.html` `https://docs.unity3d.com/Manual/UIE-Runtime-Data-Binding.html` | Split UXML structural tree + USS stylesheet + live UI Builder canvas + runtime data binding across Editor and Player targets. | Split UXML/USS authoring increases cognitive load for beginners; relies on Yoga/C++ layout and GPU/atlas rendering without analytical 3D BSP or 1-bit MCU backends. |
| **Godot Engine Control Nodes** | `https://docs.godotengine.org/en/stable/tutorials/ui/index.html` | Clean scene-tree `Control` containers (`HBoxContainer`, `VBoxContainer`), anchor presets, and theme overrides inside a lightweight editor. | Container/anchor rules remain coupled to Godot's scene tree and 2D/3D viewport servers; lacks canonical mathematical SoR hashing and HPGL/OLED/Braille projections. |

### 2.3 Cinematic UI Tools (3 Evaluated)

| Tool | Primary Documentation URL | Authoring Paradigm & Strengths | Architectural / Dual-Audience Limitations vs VectorUX SoR |
|---|---|---|---|
| **Rive** | `https://rive.app/docs/interactivity/state-machines` `https://rive.app/docs/feature-highlights/vector-feathering` `https://rive.app/docs/data-binding/overview` | Tight integration of vector shapes, vector feathering, timeline keyframes, interactive State Machines, and ViewModel data binding in one compact runtime file. | Binary `.riv` runtime relies on proprietary Skia/Tessellation/Feathering renderers and does not compile to `no_std` Q16.16 `128x64` displays, Braille TTYs, or HPGL plotters. |
| **Adobe After Effects + Lottie / dotLottie** | `https://helpx.adobe.com/after-effects/using/expression-language-reference.html` `https://helpx.adobe.com/after-effects/using/motion-graphics-templates.html` `https://lottiefiles.github.io/lottie-docs/` `https://lottie-specs.github.io/` `https://github.com/LottieFiles/dotlottie-web` | Industry-standard keyframe graph editor, cubic Bezier easing, expressions, and Motion Graphics Templates exported to JSON/dotLottie runtime players. | Heavy split between authoring suite (AE) and lossy JSON export (`Lottie` lacks full 3D BSP occlusion, interactive ARIA trees, and analytical SDF/ODE physics). |
| **Cavalry** | `https://cavalry.studio/docs/` | Procedural node-graph motion graphics: parametric duplicators, fields, and non-destructive behaviours driving vector geometry. | Desktop-only procedural renderer focused on video/image output; lacks interactive multi-runtime UI focus graphs and bare-metal deterministic integer rendering. |

### 2.4 Child-Friendly Visual Programming Paradigms (3 Evaluated)

| Tool | Primary Documentation URL | Authoring Paradigm & Strengths | Architectural / Dual-Audience Limitations vs VectorUX SoR |
|---|---|---|---|
| **MIT Scratch** | `https://scratch.mit.edu/about` | Immediate-feedback stage + colorful snap-together blocks with rounded/notched shapes that physically prevent syntax errors (`<= 3` clicks to first result). | Pixel/bitmap sprite stage and untyped global scripts cannot express 3D analytical SDFs, WCAG contrast verification, or deterministic `no_std` embedded constraints. |
| **UC Berkeley Snap!** | `https://snap.berkeley.edu/` `https://docs.snap.berkeley.edu/` | Microworld visual blocks scaling smoothly from child-friendly sprites up to first-class procedures, lambdas, and higher-order data structures. | Browser-bound Morphic/Canvas2D runtime (`fillText`, raster costumes) violates `DIR-01` and lacks multi-runtime static diagnostics. |
| **Google Blockly** | `https://developers.google.com/blockly/guides/create-custom-blocks/type-checks` `https://developers.google.com/blockly/guides/create-custom-blocks/code-generation/overview` | Explicit typed input/output connection checks (`setCheck`) that structurally reject invalid block compositions before deterministic AST/code generation. | Generates untyped host scripts inside HTML/DOM containers; VectorUX adopts the *typed-port rejection concept* natively in pure Rust (`SnapBlockPortKind`). |

### 2.5 Physical Display & Embedded Runtime Builders (3 Evaluated)

| Tool | Primary Documentation URL | Authoring Paradigm & Strengths | Architectural / Dual-Audience Limitations vs VectorUX SoR |
|---|---|---|---|
| **Slint** | `https://docs.slint.dev/` `https://docs.rs/slint/latest/slint/docs/mcu/index.html` `https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers.html` | Declarative `.slint` UI compiled for both desktop GPUs and `#![no_std]` microcontrollers (`Slint MCU`) via software line-by-line rendering. | Uses pre-rasterized bitmap font tables on MCU and lacks child-friendly visual block authoring, 3D BSP occlusion, and Class 0 Braille / Class 2 HPGL backends. |
| **LVGL + SquareLine / EEZ Studio** | `https://docs.lvgl.io/` `https://squareline.io/docs` `https://github.com/eez-open/studio` | Drag-and-drop embedded screen builder emitting C widget structs for pixel-buffered MCU LCD/OLED controllers. | Raster pixel-buffer widget architecture (`lv_font` bitmaps, C codegen) breaks scale invariance and lacks 3D gaming/cinematic SDFs and analytical vector plotters. |
| **TouchGFX Designer** | `https://support.touchgfx.com/` | Visual screen designer generating C++ MVP skeletons and pre-rendered texture/font assets for STM32 displays. | Vendor-locked C++ codegen dependent on pre-baked bitmap assets and hardware framebuffer DMA; no single analytical equation SoR. |

### 2.6 Dual-Audience Synthesis & Architectural Gap Matrix

*(Non-tool summary matrix synthesizing the architectural patterns VectorUX adapts natively from first principles—zero OSS code copied.)*

| Design Mechanism | Inspiration Domain | How VectorUX Realizes It Natively in `VuxScreenGraph` |
|---|---|---|
| **3-Click Immediate Canvas & Microworld Scaling** | Scratch / Snap! | `BuilderMode::Play` exposes direct shape creation (`PrimitiveGeom`), tactile drag/resize handles, and curated OKLCH swatches on a live WebGL2 vector stage (`0` boilerplate). |
| **Compile-Time Typed Block Connections** | Blockly `type-checks` | `SnapBlockPortKind` (`5` typed ports) + `SnapBlockOp` (`6` operations) reject mismatched ports/targets in `VuxScreenGraph::compile_snap_blocks()` before projection. |
| **Single-SoR Canvas Sync (Zero Lossy Export)** | SwiftUI + Xcode Previews | Studio edits mutate `&mut VuxScreenGraph` directly in memory; `vux screen export` writes the exact canonical `.vux` JSON SoR shared by CLI and `project_screen`. |
| **Unified State Machine + ViewModel + Easing** | Rive / Cavalry / AE | `StateMachineSpec` (`ScreenStateDef`, `NodeStateOverride`, `StateTransition`, `ViewModelVar`) and `KeyframeTrack` (`CubicBezier2D`, `Linear`, `Step`) live inside the SoR. |
| **Cross-Class Physical & Accessibility Safety** | Slint MCU / Web ARIA | `TargetDiagnostics` + `ScreenDiagnosticsQ16` + `ScreenAriaTree` (`vux-aria/1.0`) statically verify `D_Q = [-128, +128]`, `5x7` Nyquist legibility, `8,192 B` Braille cap, BSP depth `<= 64`, and WCAG AA `>= 4.5:1`. |

---

## 3. Dual-Audience 3-Tier Progressive Disclosure UX (`Play` / `Craft` / `Engineer`)

VectorUX resolves the Toy-vs-Pro tension via `BuilderMode`:

```rust
pub enum BuilderMode {
    Play,     // "play"     — Child-safe direct manipulation + typed snap blocks + OKLCH swatches
    Craft,    // "craft"    — Multi-runtime layout rules, states, spring presets, WCAG/Nyquist badges
    Engineer, // "engineer" — Full analytical vector equations, D_Q bounds, BSP depth, SHA-256 inspector
}
```

**Single-SoR Invariance Guarantee:** Switching between `Play`, `Craft`, and `Engineer` changes **only** the pure-vector studio UI tessellation (`studio_app.rs`) and visible control density. It **never** converts file formats, resets coordinates, or mutates `VuxScreenGraph::sha256()`. A screen created by a child in `Play` mode is immediately inspectable down to Q16.16 fixed-point domain margins and `RenderBsp3D` plane counts in `Engineer` mode.

### 3.1 Tiered Control Visibility Matrix

| Authoring Capability | `Play` (Child / Novice) | `Craft` (Designer / UI Builder) | `Engineer` (Systems / Graphics Pro) |
|---|---|---|---|
| **Shape Stamps & Primitives** | 6 friendly stamps (`stamp_box` `ExtrudedRoundedRect`, `stamp_pill` `Capsule`, `stamp_sphere` `Sphere`, `stamp_torus` `Torus`, `stamp_gauge` `RationalArc`, `stamp_label` `ExtrudedRoundedRect` + `ScreenTextSpec`) | All 14 `PrimitiveGeom` variants + `ScreenTextSpec` + `FontMode` | Full 14 `PrimitiveGeom` + 8 `PrimitiveGeomQ16` quantization bounds |
| **Canvas Manipulation** | Direct click-to-place (`<= 3` clicks), drag move, corner resize handles | Numeric transform, `LayoutRule` (`Fixed`, `Hug`, `Fill`, `StackRow`, `StackCol`, `Anchor`) | Exact world/local `Transform3D` matrices & camera-relative rebasing |
| **Behavior Composition** | Snap-block palette (`SnapBlockOp` with color/shape-coded `SnapBlockPortKind` ports) | Parameterized `SpringPreset` (`Snappy`, `Gentle`, `Bouncy`, `Critical`) + `StateMachineSpec` | Raw `SpringParams` ($\omega_0, \zeta$), `VectorFieldSpec` RK4 (`PlummerGravity`, `LambOseenVortex`, `WendlandCursor`), `smin_k` |
| **Color & Accessibility** | Curated high-contrast OKLCH swatches with auto-legible ink | Full OKLCH `(L, C, H, alpha)` picker + live WCAG AA (`>= 4.5:1`) & `ScreenAriaTree` (`vux-aria/1.0`) badge | Per-node `wcag_contrast`, gamut boundary check, `GradientStop` offsets |
| **Runtime Target Preview** | 1-click friendly preview switcher (`App`, `Game`, `Movie`, `Tiny Screen`) | All 6 `RuntimeTarget`s + `2D FLATTEN` toggle + `KeyframeTrack` scrub ($t$) | Live `RenderBsp3D` plane count (`depth <= 64`), `OCCLUDED WIRE` vs `X-RAY WIRE`, `D_Q = [-128, +128]`, Nyquist `5x7`, `sha256` & `.vux` JSON |

### 3.2 Typed `SnapBlockOp` Grammar & Child-Safe Guardrails

To guarantee a child cannot author an invalid or crashing UI graph, every snap block attaches via a `SnapBlockBinding { id, target_node_id, port, op }` where `op.required_port()` must equal `port`:

| `SnapBlockOp` Variant | Required `SnapBlockPortKind` | Validation & Guardrail (`compile_snap_blocks`) | Compiled SoR Effect |
|---|---|---|---|
| `MeltGlue(k)` | `GeometryFusion` (`"geometry_fusion"`) | Requires `k.is_finite() && k > 0.0 && k <= 64.0`, target `node.geom.is_some()`, and `>= 2` geometry nodes in graph. | Sets `node.smin_k = Some(k)` for smooth cubic SDF union (`smin_cubic_f64`). |
| `StackRow(gap)` | `ContainerLayout` (`"container_layout"`) | Requires `gap.is_finite() && gap >= 0.0`. | Sets `node.layout = LayoutRule::StackRow` preserving parent `origin_xy` & `depth_z`. |
| `StackColumn(gap)` | `ContainerLayout` (`"container_layout"`) | Requires `gap.is_finite() && gap >= 0.0`. | Sets `node.layout = LayoutRule::StackCol` preserving parent `origin_xy` & `depth_z`. |
| `BounceSpring(preset)` | `MotionKinematics` (`"motion_kinematics"`) | Uses curated stable `SpringPreset` (`Snappy`, `Gentle`, `Bouncy`, `Critical`). | Attaches `SpringBinding::from_preset(preset, initial)` ODE solver (`omega0 > 0, zeta >= 0`). |
| `SwirlField(strength)` | `FieldMotion` (`"field_motion"`) | Requires `strength.is_finite()`, target node has `geom.is_some()` or `text.is_some()`. | Attaches `VectorFieldSpec::LambOseenVortex` (`axis: Vec3::Z`, `core_r0: 1.5`) for RK4 advection. |
| `StateFlip(to_state)` | `StateTrigger` (`"state_trigger"`) | Requires `to_state` to exist in `state_machine.states`. | Appends deterministic `StateTransition { from_state, trigger, to_state }` if absent. |

### 3.3 Pure-Vector Studio Host Invariant (`DIR-05`)

The visual builder runs inside `studio/index.html` + `studio/vux_wasm_shim.wasm` backed by `vux-render::studio_app`:
- **Zero HTML/CSS UI chrome:** `<body>` contains strictly `<canvas id="vux">` and `<script type="module">` (`domUiElementCount == 0`, `body_child_tags == ["CANVAS", "SCRIPT"]`, `tailwindcss` absent).
- **Zero WASM imports:** `studio/vux_wasm_shim.wasm` imports `0` host functions and runs in linear memory with `AtomicUsize` frame-arena reset (`0 B` leak over 120 frames per `proofs/renders/studio_wasm32_webgl2_e2e.json`).
- **Deterministic analytical hit-testing:** Every button, swatch, slider, snap-block slot, and resize handle is tessellated into `UiHitZone` rectangles and rendered via WebGL2 with `DEPTH_BITS == 0`.

---

## 4. Vector Equations as Immutable System of Record (SoR) & Multi-Runtime Isolation

VectorUX enforces a strict separation between **Authoring Truth (SoR)** and **Target Execution (Runtime Projection)**:

$$\mathcal{P}(G, \tau, t, s) \longrightarrow \text{ProjectionResult}, \qquad \operatorname{SHA256}(G_{\text{after}}) \equiv \operatorname{SHA256}(G_{\text{before}})$$

### 4.1 Canonical `VuxScreenGraph` Schema & Pure-Rust Deterministic Codec

Defined in `crates/vux-render/src/screen_sor.rs` (`SCREEN_SOR_SCHEMA_VERSION = 1`, `SCREEN_ARIA_SCHEMA_VERSION = "vux-aria/1.0"`):

- **`VuxScreenGraph` Fields:**
  - `schema_version: u32`, `id: String`, `title: String`, `mode_hint: BuilderMode`
  - `camera: Camera3D`, `background: OklchColor`, `design_viewport: Viewport`
  - `nodes: Vec<ScreenNode>`
  - `gradient_stops: Vec<GradientStop>`, `contour_segs: Vec<ContourSeg2D>`
  - `snap_blocks: Vec<SnapBlockBinding>`
  - `state_machine: StateMachineSpec` (`initial_state`, `states: Vec<ScreenStateDef>`, `transitions: Vec<StateTransition>`, `vars: Vec<ViewModelVar>` with `ViewModelValue::{Number, Bool, StateIndex, Text}`)
  - `keyframes: Vec<KeyframeTrack>` (`node_id`, `channel: KeyframeChannel`, `samples: Vec<KeyframeSample>` with `KeyframeEasing::{Linear, Step, CubicBezier2D { c1x, c1y, c2x, c2y }}`)
- **`ScreenNode` Fields:**
  - `id: u32`, `name: String`, `role: String`, `aria_label: String`, `focusable: bool`, `tab_index: Option<i32>`, `parent: Option<u32>`
  - `layout: LayoutRule` (`Fixed`, `Hug`, `Fill`, `StackRow`, `StackCol`, `Anchor`)
  - `geom: Option<PrimitiveGeom>`, `material: MaterialStyle`, `transform: Transform3D`
  - `text: Option<ScreenTextSpec>` (`content`, `style: FontStyle`, `color: OklchColor`, `offset: Vec3`)
  - `spring: Option<SpringBinding>`, `field: Option<VectorFieldSpec>`, `smin_k: Option<f64>`, `morph_target_center: Option<Vec3>`, `visible_in_states: Option<Vec<u8>>`
- **8 `KeyframeChannel` Variants:** `TranslateX`, `TranslateY`, `TranslateZ`, `ScaleUniform`, `Opacity`, `HueRad`, `MorphAlpha`, `FontWeight`.
- **Canonical Codec Hardening:** `VuxScreenGraph::to_canonical_json()` / `from_canonical_json()` normalize `-0.0 -> 0.0`, reject `NaN`/`±Inf` with `VuxError::NonFiniteInput`, enforce `MAX_JSON_BYTES = 16 MiB`, `MAX_JSON_DEPTH = 64`, `MAX_JSON_ITEMS = 16_384`, reject duplicate object keys, validate parent acyclicity (`VuxError::CyclicReference`), and compute a canonical 256-bit digest via `VuxScreenGraph::sha256()`.

### 4.2 Analytical Primitives: 14 `PrimitiveGeom` (`f64`) $\to$ 8 `PrimitiveGeomQ16` (`Q16.16`)

All SoR shapes are stored as exact continuous `PrimitiveGeom` equations (`crates/vux-math/src/scene_prim.rs`). When projecting to Class 0/1A integer hardware (`D_Q = [-128.0, +128.0]`), `quantize_primitive_to_q16` maps all 14 `PrimitiveGeom` variants onto the 8 compact `PrimitiveGeomQ16` variants inside `RenderPrimitiveQ16` (`<= 128 B`, carrying `id: u16`, `dom_node_id: u16`, `geom: PrimitiveGeomQ16`, `transform: Transform3DQ30`, `material: MaterialStyleQ16`):

| # | `PrimitiveGeom` (`f64` SoR) | `PrimitiveGeomQ16` (`Q16.16` Class 0/1A Projection) | Notes |
|---:|---|---|---|
| 1 | `Line(Line3)` | `Line { p0: Vec3Q16, p1: Vec3Q16 }` | Exact endpoint quantization |
| 2 | `QuadBezier(QuadBezier3)` | `QuadBezier { p0, p1, p2 }` | Exact quadratic control polygon |
| 3 | `CubicBezier(CubicBezier3)` | `CubicBezier { p0, p1, p2, p3 }` | Exact cubic control polygon |
| 4 | `RationalArc(RationalConicArc3)` | `QuadBezier { p0, p1, p2 }` | Midpoint-weighted conic reduction |
| 5 | `Superellipse(Superellipse3)` | `RoundedBox { center, half_extents, radius }` | Analytical superellipse bounding/corner fit |
| 6 | `Sphere { center, radius }` | `Sphere { center: Vec3Q16, radius: Q16 }` | Exact isotropic SDF sphere |
| 7 | `RoundedBox { center, half_extents, radius }` | `RoundedBox { center, half_extents, radius }` | Exact box + Minkowski bevel |
| 8 | `ExtrudedRoundedRect { center, half_extents_xy, corner_radius, half_depth_z, bevel_radius }` | `RoundedBox { center, half_extents, radius }` | Preserves 3D half-depth and corner radius |
| 9 | `ClosedContour2D { seg_offset, seg_len, z_center, half_depth_z, fill_rule_evenodd }` | `RoundedBox { center, half_extents, radius }` | Bounded AABB proxy in Q16; exact segments on Class 1B–3 |
| 10 | `Capsule { a, b, radius }` | `Capsule { a: Vec3Q16, b: Vec3Q16, radius: Q16 }` | Exact 30-step `u64` restoring division SDF |
| 11 | `Torus { center, normal, major_r, minor_r }` | `Torus { center: Vec3Q16, major_r: Q16, minor_r: Q16 }` | Exact major/minor ring SDF |
| 12 | `Superquadric { center, semi_axes, eps1, eps2, leaf_id }` | `RoundedBox { center, half_extents, radius }` | Exponent-mapped rounded extent |
| 13 | `QuadPanel { corners, corner_radius, thickness }` | `QuadPanel { corners: [Vec3Q16; 4], corner_radius: Q16 }` | Exact 4-corner 3D plane panel |
| 14 | `ColorSlice2D { center, half_extents, hue_rad }` | `RoundedBox { center, half_extents, radius }` | OKLCH slice panel in Q16; full chromatic slice on Class 1B–3 |

### 4.3 Stateless `project_screen` & 6-Target `RuntimeTarget` Isolation Matrix

`project_screen(graph: &VuxScreenGraph, target: RuntimeTarget, time_s: f64, state_id: u8) -> Result<ProjectionResult, VuxError>` evaluates layout hierarchies, `StateMachineSpec` overrides, `KeyframeTrack` interpolation, `SpringBinding` ODE solutions, `VectorFieldSpec` RK4 streamlines, `smin_cubic_f64` samples, `ScreenAriaTree` (`vux-aria/1.0`), `TargetDiagnostics`, and `ScreenDiagnosticsQ16` without ever mutating `graph`:

| `RuntimeTarget` | `DisplayClass` | Default Viewport & Camera | Projection & Backend Mapping | Key Runtime Guarantees |
|---|---|---|---|---|
| **`AppUi`** | `Class2Vector` | `design_viewport` (`>= 320x240`, fallback `1280x720`), `orthographic = true` | `2D FLATTEN` (`z = 0` plane flattening), emits `ScreenAriaTree` (`vux-aria/1.0`), `focus_order`, and WCAG AA diagnostics; renders via `svg_path`, `canvas2d_js`, `webgl2_sdf`. | `0` `<text>` elements in SVG; `0` banned JS tokens in Canvas2D; WCAG `>= 4.5:1` audit. |
| **`GamingHud`** | `Class3GpuSdf` | `1280x720`, `orthographic = false` (perspective) | Builds `RenderBsp3D` (`depth <= 64`), evaluates `SpringBinding` analytical ODEs and RK4 `VectorFieldSpec` streamlines, preserves focus graph; renders via `webgl2_sdf`, `rgb_raster`. | `0 B` Z-buffer (`z_buffer_bytes == 0`); `0` occlusion inversions. |
| **`Cinematic`** | `Class1BRgbRaster` | `640x360`, `orthographic = false` | Evaluates `KeyframeTrack` (`CubicBezier2D` solver), OT centroid morphing (`morph_target_center`), `smin_cubic_f64` blending, and variable `FontWeight`; renders via `rgb_raster` (PNG), `svg_path`, `webgl2_sdf`. | Bit-identical deterministic frames for fixed `time_s`; `0 B` Z-buffer. |
| **`PhysicalOled`** | `Class1AMono1Bit` | `128x64` (`1-bit`), `orthographic = true` | Enforces `D_Q = [-128, +128]`, `FontMode::Mode1MinkowskiStroke`, `5x7` Nyquist legibility check, and `ScreenProjectionQ16<'a>`; renders via `mono_1bit` (`PbmP4` / `Ssd1306Pages`). | `0` `__aeabi_d*`, `0` alloc, `0` 64-bit inner ops, `<= 2e6` ARMv6-M cycles (`227,507` measured), `1,034 B` PBM P4. |
| **`PhysicalBraille`** | `Class0BrailleTty` | `80x24` (`2W x 4H` dot lattice), `orthographic = true` | Quantizes to `Q16.16` with `(160, 96)` glyph dot grid, verifies `braille_estimated_bytes <= 8,192 B` (`BRAILLE_MAX_FRAME_BYTES`), renders via `braille_tty`. | `5,784 B <= 8,192 B` TTY frame; Nyquist fallback diagnostics. |
| **`PhysicalPlotter`** | `Class2Vector` | `640x480`, `orthographic = true` | Preserves 3D depth for Front-to-Back Tier 2 `RenderBsp3D` analytical hidden-line clipping (`PlotterHpglBackend::hpgl2()`); transparent primitives (`alpha <= 0.5` or `opaque == false`) never occlude background segments. | `IN;PU...;PD...;SP0;` HPGL-2 output; `0` occluded hidden lines. |

---

## 5. Emblematic Domain Use Cases & Cross-Display Presets

Four runnable presets in `crates/vux-render/src/screen_sor.rs` anchor each target domain and stretch goal:

| Preset Name (CLI) | Rust Constructor (`screen_sor.rs`) | Primary `RuntimeTarget` | `BuilderMode` Hint | Verified Capabilities & Proof Invariants |
|---|---|---|---|---|
| **`app-inspector`** | `preset_app_inspector()` | `AppUi` | `Craft` | `5` nodes (`header_bar`, `sidebar_tree`, `property_card`, `oklch_swatch` `ColorSlice2D`, `apply_btn`), `2` `gradient_stops`, `StackColumn(1.5)` + `StateFlip(1)` snap blocks, `Idle`/`Applied` states, `focus_order = [2, 3, 5]`, WCAG AA `>= 4.5:1` (`0` failures). |
| **`mech-hud`** | `preset_gaming_mech_hud()` | `GamingHud` | `Engineer` | `5` nodes (`left_visor_wing`, `right_visor_wing` `QuadPanel`s, `targeting_reticle` `Torus` + `Snappy`/`Bouncy` spring, `radar_core` `Sphere` + `WendlandCursor`/`LambOseenVortex` field, `ballistic_arc` `CubicBezier`), `RenderBsp3D` (`depth <= 64`, `0 B` Z-buffer), `Patrol`/`TargetLock` states. |
| **`cinema-pulse`** | `preset_cinematic_pulse()` | `Cinematic` | `Play` | `4` nodes (`pulse_orb_a`, `pulse_orb_b` `Sphere`s with `MeltGlue(2.4)`, `kinetic_wave` `CubicBezier` + `SwirlField(8.0)`, `hero_title` `"VECTOR PULSE"`), `3` `KeyframeTrack`s (`MorphAlpha` with `CubicBezier2D(0.42, 0.0, 0.58, 1.0)`, `HueRad`, `FontWeight` `300..850`). |
| **`physical-gauge`** | `preset_physical_gauge()` | `PhysicalOled` (`PhysicalBraille` / `PhysicalPlotter`) | `Engineer` | `6` nodes (`gauge_bezel` `Torus`, `gauge_arc` `RationalArc`, `gauge_needle` `Line`, `gauge_hub_occluder` opaque `QuadPanel`, `"84%"` + `"PSI"` in `Mode1MinkowskiStroke`), pre-normalized in `D_Q = [-60, 60]`, `1,034 B` PBM P4, `5,784 B` Braille (`<= 8,192 B`), FTB HPGL occlusion clip. |

---

## 6. `vux screen` CLI Compiler, Exporter & Proof Contract

`crates/vux-cli/src/screen_cmd.rs` exposes the `VuxScreenGraph` SoR compiler and multi-backend exporter as a deterministic, dependency-free CLI (`#![forbid(unsafe_code)]`, `BTreeMap`-sorted JSON, zero timestamps):

| Subcommand | Contract & Required Flags | Output & Exit Semantics |
|---|---|---|
| `vux screen list` | Lists all `4` canonical presets (`app-inspector`, `mech-hud`, `cinema-pulse`, `physical-gauge`). Optional `-o\|--out <path>`. | Deterministic JSON (`schema_version`, `presets` array with `id`, `name`, `default_target`, `mode_hint`, `node_count`, `sha256`). Exit `0`. |
| `vux screen inspect <preset_or_file>` | Accepts positional source, `--preset <name>`, or `--file <path>`, plus `--target <t>`, `--time <f64>`, `--state <u8>`, `--aria <path>`, `--diagnostics-out <path>`, `-o\|--out <path>`. | Emits JSON with `sha256`, `sor_sha256`, `projection_sha256`, `node_count`, `state_count`, `primitive_count`, `glyph_count`, `focus_order`, `z_buffer_bytes: 0`, and full `diagnostics`. Writes `vux-aria/1.0` to `--aria` if specified. Non-zero exit on missing/invalid input. |
| `vux screen validate <preset_or_file>` | Validates canonical JSON syntax, finiteness, acyclicity, and `SnapBlockOp` bindings. | Prints `{ "valid": true, "sha256": "...", ... }` and exits `0`; exits non-zero with stderr diagnostic on malformed/`NaN`/cyclic SoR. |
| `vux screen hash <preset_or_file>` | Computes canonical `sor_sha256` and target `projection_sha256` at `(--target, --time, --state)`. | Deterministic JSON with `sha256`, `sor_sha256`, `projection_sha256`. |
| `vux screen project <preset_or_file>` | Executes stateless `project_screen` for `--target <app\|gaming\|cinematic\|oled\|braille\|plotter>` at `--time <f64>` and `--state <u8>`. | Deterministic JSON with `projection_sha256`, `z_buffer_bytes: 0`, `viewport`, `camera`, `has_bsp`, `has_q16_input`, `focus_order`, and `diagnostics`. |
| `vux screen render <preset_or_file>` | Renders to `--backend <braille\|mono1bit\|png\|svg\|hpgl\|canvas2d\|webgl2\|all>` with optional `--target`, `--time`, `--state`, `--width <>=2>`, `--height <>=2>`, `--zoom <>0>`, `--tilt <f64>`, `--out-dir <dir>`, `-o\|--out <path>`, `--aria <path>`, `--diagnostics-out <path>`, `--receipt <path>`. | When `--backend all`, writes strictly the `7` backend artifacts (`<stem>_class0_braille.txt`, `..._class1a_mono1bit.pbm`, `..._class1b_rgb_raster.png`, `..._class2_svg_path.svg`, `..._class2_plotter_hpgl.hpgl`, `..._class2_canvas2d.js`, `..._class3_webgl2_sdf.json`) + `manifest.json` (`z_buffer_bytes: 0`, bit-identical across runs). Rejects invalid flags (`--width 0`, `--zoom NaN`, unknown backend) with exit `1`. |
| `vux screen export <preset_or_file>` | Alias: `vux screen export-preset <preset_or_file>`. Optional `-o\|--out <path>`. | Emits canonical `.vux` JSON (to stdout or `-o <file>` with SHA-256 receipt) for bit-exact `vux screen validate` / `vux screen inspect` round-trip. |

### Verification Cross-Reference (`TEST_INFRA.md`)

All 81 opaque-box verification checks in `studio/verify_visual_builder_e2e.py` (Tiers 1–4 across `F1`–`F6`) plus `crates/vux-cli/tests/screen_cli_verification.rs` enforce this specification without stubs, mocks, or ungrounded claims.
