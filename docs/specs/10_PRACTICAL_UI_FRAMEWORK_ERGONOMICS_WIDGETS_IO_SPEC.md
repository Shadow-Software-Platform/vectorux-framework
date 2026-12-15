# VUX-SPEC-10 — Practical Pure-Vector UI Framework: Application Ergonomics, Complete Interactive Widget Library & Real-World I/O Plumbing

- **Spec ID:** `VUX-SPEC-10`
- **Author:** Raul Astudillo Markoch
- **Date:** `2026-12-15`
- **Status:** `SPECIFICATION COMPLETE — READY FOR PHASE 5 EXECUTION`
- **Number One Arbitration:** `APPROVE_WITH_CONDITIONS` (`0` blocking conflicts; `party-01M9X48WWKWJPAXN9DYPP6X2JB`; sole author attribution enforced)
- **Tracked Open Issues Addressed:** `VUX-STRESS-01`, `VUX-STRESS-02`, `VUX-STRESS-03`, `VUX-STRESS-04`
- **Non-Negotiable Law:** **The VectorUX Law (`DIR-01`, `DIR-02`, `DIR-03`, `DIR-05`, `DIR-07`) — EVERYTHING VISIBLE MUST BE A PURE ANALYTICAL VECTOR.**

---

## 0. Sacred Invariant Contract (Zero Compromise on the VectorUX Law)

To make `vectorux-framework` practical for real applications **without** turning it into a wrapper around native widgets or HTML/CSS, every deliverable in `VUX-SPEC-10` obeys six hard mathematical and architectural laws:

1. **100% Analytical Vector Visuals (`DIR-01`):** Every widget chrome, glyph, icon, scrollbar thumb, dropdown popup, context menu, tooltip, calendar/color picker, sparkline/chart, text selection highlight, caret, IME wavy preedit underline, split sash, toast, and file browser renders exclusively via analytical parametric curves, SDFs, analytical OpenType vector glyph outlines, or Gaussian splats. **Zero** native OS visual controls (`HWND`/`NSView`/`GtkWidget`), **zero** HTML/CSS UI chrome, **zero** bitmap font atlases, **zero** raster PNG/JPEG icons.
2. **Zero-Byte Hardware Z-Buffer (`DIR-01`, `DIR-05`):** Every render pass executes with `depth_stencil_attachment: None` using deterministic painter/BSP/layer ordering (`Background -> SplatBack -> Normal UI -> SplatFront -> Floating Vector Overlays -> Top-Layer Modal Scrim & Dialogs`).
3. **Full Pure-Vector Wireframe Inspection (`DIR-05`):** `VelloVectorRenderer` exposes `RenderMode::Wireframe` which strokes every widget path, icon contour, overlay, caret, selection rect, and glyph outline box as pure vector geometry so 100% vector compliance is visually and programmatically provable on any screen.
4. **Universal Display-Class Portability (`D = (Ω, Φ, Γ, κ)`):** `UiTree::to_scene_graph(&ComputedLayout) -> vux_math::SceneGraph` lowers any application built with the new ergonomic API & 28-widget library directly into Tier-0 `vux-render` backends (`svg_path` with `0 <text>`, `plotter_hpgl`, `mono_1bit` Flipper Zero, `braille_tty`, `rgb_raster`, `webgl2_sdf`).
5. **Pure-Data OS I/O Boundary:** Real-world I/O plumbing (`ClipboardPort`, `WindowEvent::Ime`, `FileSystemPort`, `AppStorage`, `HttpPort`, `SseStreamClient`, `TaskExecutor`, `TimerScheduler`, `AccessKit`) exchanges **only non-visual data streams** (UTF-8 strings, byte slices, file paths, JSON/SSE frames, invisible OS accessibility trees, window events). All visual feedback (including IME preedit, file picker, context menus, and dropdowns) is rendered **100% as vectors inside VectorUX**.
6. **Strict Tier-0 Zero-Dep Moat & Zero Unsafe (`DIR-02`, `DIR-03`, `G-03`):**
   - Tier-0 kernel crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-dsl`) and `vux-splat` remain strictly **0 external runtime crates** (`audit_workflows.py` enforced).
   - ARMv6-M `vux-thumb-harness` stays `<= 32,768 B` Flash, `0` floats, `0` heap allocations.
   - All workspace crates enforce `#![forbid(unsafe_code)]` with **0** `unsafe` tokens across `crates/`.

---

## 1. Phase 1 — Grounded Codebase Audit & SOTA Gap Analysis

Audited directly against `main` (`fcf7b62`) and Number One empirical receipts (`lesson-01M9DR7W6N17B09V0TN5ZNEK92`, `lesson-01M9DR7W8ETKP15CBTEHWXW0Z8`):

| Pillar | Current Empirical State (`main` @ `fcf7b62`) | Exact Gap Blocking Practical App Development |
| :--- | :--- | :--- |
| **1. Application Ergonomics** | `examples/counter_todo.rs` requires `247 LOC` of imperative `tree.add_node` + `if let Some(n) = tree.get_mut(id)` + full `self.rebuild_tree()` on every click (destroying focus, scroll, & input state). Only `6` `UiEvent` variants exist (`scene.rs:605`). `UiTree::from_dsl_world` (`scene.rs:1092`) is one-way and strips event handlers, context menus, and modal children. | No declarative fluent Rust builder (`col/row/btn/...`), no OKLCH `Theme` token system, no state-preserving keyed reconciliation, no Elm/MVU `VuxApp` + `CommandQueue`/`Subscription`/`Signal<T>`, no `KeyMap` shortcuts, no hover/drag/double-click/right-click events, no dynamic cursor icons, no `vux run <app.vuxdsl>` live runner. |
| **2. Interactive Pure-Vector Widgets** | Only `13` `UiNodeKind` variants (`scene.rs:379`), of which `5` are interactive (`Button`, `Input`, `Checkbox`, `Switch`, `Slider`). Clicking `Input` jumps caret to end (`scene.rs:982`). `Slider` ignores drag (`window.rs:672`). `ScrollView` is Y-only with no scrollbar thumb and renders all 10k off-screen children on CPU (`1,350.83 ms`, `0.7 FPS`). `live_dashboard_1000` runs at `39.38 ms` (`25.4 FPS`). No wireframe mode in `vux-runtime`. | Missing production `TextBuffer` (click-to-caret, selection, undo/redo, word-nav, `Delete`/`Home`/`End`, horizontal scroll, IME preedit), `Textarea`, `NumberInput`, `RadioGroup`, `Select`/`Combobox`, `Tabs`, virtualized `Table`/`DataGrid`, `TreeView`/`Accordion`, `SplitPane`, `MenuBar`/`ContextMenu`/`Popover`/`Tooltip`, `Toast`, `ColorPicker` (OKLCH), `VectorIcon`/`VectorChart`/`VectorCanvas`, `FileBrowser`, retained layout/text cache + viewport culling (`< 8.33 ms`), `RenderMode::Wireframe`, and `UiTree::to_scene_graph()`. |
| **3. Real-World I/O Plumbing** | `window.rs:513` `EventLoopProxy` carries only `accesskit_winit::Event`. `window.rs:758` explicitly drops all `Ctrl`/`Super` shortcuts. Zero clipboard, zero `WindowEvent::Ime`, zero drag-and-drop files, zero timers/async tasks/channels, zero filesystem/persistence storage, zero HTTP/SSE client, zero `ThemeChanged` / `CloseRequested` hook, zero deterministic headless app test harness. | Apps cannot copy/paste, type CJK/accented IME input, drag sliders/scrollbars/splitters, drop or browse files, persist settings, run timers/animations, call background threads or HTTP/SSE APIs (including AG-UI streams), update window title/cursor, or run fast deterministic full-app tests. |

---

## 2. Phase 2 — Product Requirements Document (PRD)

### 2.1 Target Personas & Core Workflows
1. **Rust Native App Engineer:** Builds a crisp, 120 FPS pure-vector desktop tool (IDE, telemetry cockpit, database viewer, creative editor) in `< 100 LOC` using fluent builders, OKLCH themes, complete form/table/tree/overlay widgets, clipboard/IME/file/HTTP plumbing, and millisecond headless tests.
2. **Universal Vector / Embedded / Plotter Developer:** Writes ONE VectorUX app and renders it natively via `wgpu`/`vello` AND exports identical vector geometry to Tier-0 `svg_path` (`0 <text>`), `plotter_hpgl`, `mono_1bit` (Flipper Zero), `braille_tty`, and `webgl2_sdf`.
3. **Agentic / GenUI Platform Developer:** Streams live AG-UI / A2UI v1.0 JSON-Patch surfaces over real non-blocking SSE HTTP directly into `vux-runtime`, verified pre-render by `GenUiVerificationGate` (zero overlap, WCAG AA contrast, `>= 24×24 px` targets, focusable modal dismiss).

### 2.2 Lean Capability Matrix (All 3 Pillars)

#### Pillar A — Standard Application Ergonomics (`vux_runtime::{theme, builder, reconcile, app, keymap}`)
- **A1. Fluent Declarative `Element` API:** Zero-boilerplate composable constructors (`col`, `row`, `grid`, `card`, `text`, `heading`, `button`, `input`, `textarea`, `number_input`, `checkbox`, `switch`, `radio_group`, `slider`, `select`, `combobox`, `tabs`, `table`, `tree_view`, `accordion`, `scroll_view`, `split_pane`, `menu_bar`, `context_menu`, `popover`, `tooltip`, `toast_stack`, `modal`, `color_picker`, `vector_icon`, `vector_chart`, `vector_canvas`, `file_browser`, `splat_viewport`) with chainable layout/paint/a11y modifiers (`.key()`, `.gap()`, `.pad()`, `.grow()`, `.width()`, `.bg_oklch()`, `.disabled()`, `.tooltip()`, `.context_menu()`, `.on_click()`).
- **A2. OKLCH `Theme` Design System:** Built-in `Theme::obsidian()`, `Theme::porcelain()`, `Theme::high_contrast()` computed strictly via `vux_math::OklchColor`, with automated WCAG 2.1 AA (`>= 4.5:1` text, `>= 3.0:1` UI chrome) invariant self-tests and live `WindowEvent::ThemeChanged` syncing.
- **A3. State-Preserving Keyed Reconciliation (`UiTree::reconcile_from`):** Diffs old vs. rebuilt trees by stable `key` in $O(N)$ time, preserving `focused_node`, `hovered_node`, `active_node`, `TextBuffer` caret/selection/undo/IME/scroll_x, `ScrollView` `(scroll_x, scroll_y)`, `Select`/`Combobox` open & filter state, `Table` sort/selection, `TreeView` expanded keys, and `SplitPane` ratio!
- **A4. Reactive `VuxApp` Architecture + `Signal<T>`:** Elm/MVU lifecycle (`view`, `update`, `subscriptions`, `on_close_requested`) with typed `CommandQueue<M>` side effects, `Subscription<M>` event streams (timers, keyboard shortcuts, SSE feeds, file drops), and version-stamped `Signal<T>` cells driving dirty-only re-layout and re-paint.
- **A5. Complete Event & `KeyMap` System:** Full `UiEvent` enum (pointer hover/capture/drag/double-click/right-click, focus/blur, all widget changes, IME preedit/commit, file drop, resize, theme change, shortcut chords) + platform-aware `KeyMap` (`Primary` = `Ctrl` on Win/Linux, `Super` on macOS) + dynamic OS `CursorIcon` resolution.
- **A6. Live `vux run <file.vuxdsl>` & Bidirectional `DslApp`:** Unified bridge (`VUX-STRESS-04`) preserving DSL layout geometry, modal children, context menus, and routing native clicks/typing/navigation back into `vux_dsl::RuntimeWorld`.

#### Pillar B — Complete 28-Widget Pure-Vector Library (`vux_runtime::{text_edit, icons, scene, layout, renderer, a11y, bridge_tier0}`)
- **B1. Production Pure-Vector `TextBuffer`:** UTF-8 char-boundary safe editing (`lesson-01M964VXQYGHVDM2XYN11ZT5J7`), Parley `Cursor::from_point` click-to-caret, drag/double-click/triple-click selection, `Shift+Arrow`, `Ctrl+Left/Right` word boundaries, `Home`/`End`/`Ctrl+Home`/`Ctrl+End`, `Backspace`/`Delete`/`Ctrl+Backspace`/`Ctrl+Delete`, `Ctrl+A`/`C`/`V`/`X`, bounded `>= 128`-step Undo/Redo (`Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Y`), horizontal scroll offset, password masking (vector circles), and pure-vector **IME preedit composition** (wavy Bezier underline + preedit range highlight).
- **B2. Complete 28 Pure-Vector Widgets:**
  1. *Layout & Containers (6):* `Container`, `Card`, `ScrollView` (X/Y + draggable vector scrollbars + viewport culling), `SplitPane` (draggable vector sash), `Divider`, `Modal` (scrim + close button + focus trap & restore).
  2. *Text & Display (6):* `Text`, `Badge`, `Progress`, `Spinner` (analytical rotating vector arc), `VectorIcon` (24+ built-in analytical SVG-path glyphs, 0 PNGs), `VectorChart` (`Sparkline`, `Bar`, `Line`, `Gauge` — pure Bezier/rect vectors) + `VectorCanvas` (custom `BezPath` draw list) + `SplatViewport`.
  3. *Forms & Input (9):* `Button` (5 variants + hover/active/loading), `Input` (single-line `TextBuffer`), `Textarea` (multiline `TextBuffer` + line wrap + vertical scroll), `NumberInput` (`−`/`+` steppers + min/max/step clamping), `Checkbox` (tri-state: `Unchecked`/`Checked`/`Indeterminate`), `Switch`, `RadioGroup`, `Slider` (continuous pointer-drag capture + ticks + keyboard), `Select` & `Combobox` (searchable filterable dropdown in Top-Layer Overlay Pass), `ColorPicker` (analytical OKLCH L/C/H vector sliders + live swatch + contrast readout).
  4. *Navigation, Data & Overlays (7):* `Tabs`, `Table` / `DataGrid` (sortable columns, row selection, **virtualized `10,000+` rows < 4 ms**), `TreeView` (expand/collapse vector chevrons + keyboard nav), `Accordion`, `MenuBar` & `ContextMenu` (top-layer floating vector menu with edge-flip + submenus), `Popover` & `Tooltip` (hover/focus delayed vector overlay), `ToastStack` (timed dismissible vector notifications), `FileBrowser` (100% pure-vector in-app file & directory picker!).
- **B3. Retained Performance & VectorUX Law Proof Hooks:**
  - `TaffyLayoutEngine` dirty-version & `Parley` shaped-text cache + `VelloVectorRenderer` strict viewport culling (`live_dashboard_1000` warm `< 8.33 ms`, `10k`-row `Table` / `ScrollView` warm `< 8.33 ms`, closing `VUX-STRESS-03`).
  - `RenderMode::Solid` & `RenderMode::Wireframe` (`DIR-05`).
  - `UiTree::to_scene_graph(&ComputedLayout) -> vux_math::SceneGraph` lowering every widget to Tier-0 pure-vector primitives (verifiable via `svg_path` with `0 <text>`, `mono_1bit`, `plotter_hpgl`).
  - Full `AccessKit` semantic role/value/bounds/action mapping for all 28 widgets (`Role::TextInput`, `Role::MultilineTextInput`, `Role::SpinButton`, `Role::RadioButton`, `Role::ComboBox`, `Role::TabList`/`Tab`, `Role::Table`/`Row`/`Cell`, `Role::Tree`/`TreeItem`, `Role::Menu`/`MenuItem`, `Role::Tooltip`, `Role::Alert`).

#### Pillar C — Real-World Pure-Data I/O Plumbing (`vux_runtime::{io, http_sse, window, harness}`)
- **C1. Unified Event-Loop Wakeup (`RuntimeEvent<M>`):** Replaces `EventLoop<accesskit_winit::Event>` with `EventLoop<RuntimeEvent<M>>` multiplexing `AccessKit`, `AppMessage(M)`, `TimerFired(u64)`, `IoComplete`, and `WindowCommand` — waking `winit` immediately with 0% idle CPU spin.
- **C2. OS Clipboard (`ClipboardPort`):** Trait (`get_text`, `set_text`) with `MemoryClipboard` (deterministic headless CI) and `NativeClipboard` (`arboard = "3"` under `native-window`, pure UTF-8 data only, 0 native UI chrome).
- **C3. OS IME Stream (`WindowEvent::Ime`):** Calls `window.set_ime_allowed(true)` + `window.set_ime_cursor_area(...)` on focused text widgets and routes `Enabled`/`Preedit`/`Commit`/`Disabled` into `TextBuffer` pure-vector rendering.
- **C4. Complete Native Windowing & Pointer Plumbing:** Continuous pointer capture (`active_drag_node`), hover enter/leave tracking, double/triple-click synthesis, right-click `ContextMenu` trigger, dynamic `window.set_cursor(...)`, `HoveredFile`/`DroppedFile`/`HoveredFileCancelled`, `ThemeChanged`, `CloseRequested` interception, and `WindowCommand` (`SetTitle`, `SetInnerSize`, `SetFullscreen`, `SetCursor`, `RequestClose`).
- **C5. Async Tasks, Timers & Subscriptions:** Bounded `TaskExecutor` worker pool (`<= 8` threads respecting KAGE thermal guard `lesson-01M8W0X41BQP1HSJ3BWWRC9PV8`), `TimerScheduler` + deterministic `VirtualClock`, and non-blocking correlation-ID dispatch.
- **C6. Filesystem & Persistent `AppStorage`:** Path-validated `FileSystemPort` (`read_bytes`, `write_bytes`, `list_dir`, `canonical_safe_join` rejecting `..` escapes) + atomic write-and-rename JSON `AppStorage` (saving app preferences/layout state safely).
- **C7. Non-Blocking HTTP/1.1 & SSE Streaming Client (`HttpPort` + `SseStreamClient`):** Clean, `#![forbid(unsafe_code)]`, zero-extra-dep pure-Rust HTTP/1.1 (`GET`/`POST`/`PUT`/`DELETE`, headers, timeouts, `Content-Length` & chunked decoding, size caps, SSRF/scheme validation) + incremental SSE line/event parser streaming directly into `vux-genui::AguiStreamSession` or `VuxApp::subscriptions()`, plus pluggable `HttpTransport` trait for TLS backends.
- **C8. Deterministic Headless `AppTestHarness<A>`:** Drives any `VuxApp` with synthetic clicks, drags, multi-clicks, wheel X/Y, keystrokes, shortcuts, IME preedit/commit, mock clipboard, file drops, `VirtualClock` ticks, and mock HTTP/SSE responses — verifying state, WCAG/UX equations, AccessKit tree, wireframe render, and Tier-0 SVG parity in milliseconds!

### 2.3 Non-Functional Requirements (Empirical Gates)
- **Latency:** Warm `live_dashboard_1000` `< 8.33 ms` (`> 120 FPS`); warm `10,000`-row virtualized `Table`/`ScrollView` `< 8.33 ms`; single widget interaction dispatch `< 0.5 ms`.
- **Accessibility:** WCAG 2.1 AA contrast (`>= 4.5:1` text, `>= 3.0:1` UI chrome), WCAG 2.2 AA touch targets (`>= 24×24 px`), 100% keyboard navigability (`Tab`/`Shift+Tab`/Arrows/`Enter`/`Space`/`Escape`), full AccessKit tree validation via `accesskit_consumer`.
- **Safety & Governance:** `0` clippy warnings (`-D warnings`), `0` `unsafe` tokens, `0` external deps on Tier-0 crates, `audit_workflows.py` PASS, bounded allocations & UTF-8 char-boundary safety on all inputs, `CARGO_BUILD_JOBS=8`.

---

## 3. Phase 3 — System Architecture Document (SAD) & ADRs

### 3.1 Modular Crate & File Topology

```text
crates/vux-runtime/src/               (Tier 1, #![forbid(unsafe_code)], 0 B Z-buffer)
├── lib.rs                            Public re-exports & prelude (`vux_runtime::prelude::*`)
├── theme.rs          [NEW]           OKLCH Theme tokens (Obsidian, Porcelain, HighContrast) + WCAG validator
├── icons.rs          [NEW]           24+ built-in pure analytical BezPath vector icons (0 raster PNGs)
├── text_edit.rs      [NEW]           UTF-8 safe TextBuffer: selection, undo/redo, word-nav, IME preedit, password
├── scene.rs          [EXTENDED]      28 pure-vector UiNodeKind variants, full UiEvent enum, hover/active/overlay state
├── builder.rs        [NEW]           Fluent declarative Element API (`col`, `row`, `btn`, `table`, `file_browser`, ...)
├── reconcile.rs      [NEW]           O(N) state-preserving keyed UiTree reconciliation
├── keymap.rs         [NEW]           Platform-aware Shortcut / KeyMap chord registry
├── layout.rs         [EXTENDED]      Retained Taffy + Parley LRU cache, Parley click-to-caret hit-test, 28-widget audit
├── renderer.rs       [EXTENDED]      6-pass 0-B Z-buf pure-vector renderer, viewport culling, RenderMode::Wireframe
├── bridge_tier0.rs   [NEW]           UiTree::to_scene_graph() lowering to Tier-0 vux-math/vux-render (SVG/1-bit/HPGL)
├── a11y.rs           [EXTENDED]      Full AccessKit roles/bounds/values/actions for all 28 widgets + overlay isolation
├── io.rs             [NEW]           ClipboardPort (Native/Memory), FileSystemPort, AppStorage, TaskExecutor, VirtualClock
├── http_sse.rs       [NEW]           Pure-Rust non-blocking HTTP/1.1 + chunked + SSE stream client -> AguiStreamSession
├── app.rs            [NEW]           VuxApp trait, CommandQueue<M>, Subscription<M>, Signal<T>, DslApp adapter
├── window.rs         [EXTENDED]      RuntimeEvent<M> wakeup bus, IME, clipboard, pointer capture, drag-drop, cursor, ThemeChanged
├── harness.rs        [NEW]           Deterministic headless AppTestHarness<A> for millisecond E2E + equation verification
└── splat_gpu.rs      [EXISTING]      4-pass wgpu 30 zero-Z splat compositor (unchanged 0-B Z-buffer contract)

crates/vux-cli/src/
└── run_cmd.rs        [NEW]           `vux run <file.vuxdsl>` live native pure-vector runner + `--wireframe` / `--snapshot`

crates/vux-runtime/examples/
├── counter_todo.rs   [REFACTORED]    Refactored to declarative VuxApp + fluent builder (~65 LOC vs 247 LOC!)
├── vector_workbench.rs [NEW]         Flagship pure-vector desktop showcase exercising all 28 widgets + I/O + wireframe + Tier-0 SVG
└── live_dashboard_1000.rs [UPGRADED] Verifies retained cache + viewport culling (< 8.33 ms warm)
```

### 3.2 Six-Pass Zero-Z-Buffer Pure-Vector Rendering Pipeline

```mermaid
flowchart LR
  P0["Pass 0: Background OKLCH Fill"] --> P1["Pass 1: SplatBack (wgpu 0-B Z)"]
  P1 --> P2["Pass 2: Normal UI Vectors (Viewport-Culled + Cached Parley Outlines)"]
  P2 --> P3["Pass 3: SplatFront (wgpu 0-B Z)"]
  P3 --> P4["Pass 4: Floating Vector Overlays (Select/Combobox/ContextMenu/Popover/Tooltip/Toast)"]
  P4 --> P5["Pass 5: Top-Layer Modal Scrim & Dialogs (Focus-Trapped)"]
  P5 --> WF["Optional RenderMode::Wireframe (Strokes All Vector Geometry — DIR-05)"]
```

### 3.3 Architectural Decision Records (ADRs)

- **ADR-23 (Pure-Vector Ergonomic Application Layer & Keyed Reconciliation):** Adopt a declarative fluent `Element` builder paired with $O(N)$ keyed `UiTree::reconcile_from` and an Elm/MVU `VuxApp` + `CommandQueue<M>` + `Subscription<M>` + `Signal<T>` loop. Keeps existing `NativeAppHandler` 100% backwards-compatible while cutting boilerplate by `>= 70%` and eliminating focus/scroll/caret loss on state updates.
- **ADR-24 (Pure-Vector 28-Widget Suite, Top-Layer Overlays & Wireframe/Tier-0 Law Bridge):** Implement all 28 interactive widgets purely via analytical Bezier/SDF/glyph vectors with isolated floating overlay rendering (eliminating parent-clip truncation and text bleed-through), `RenderMode::Wireframe` (`DIR-05`), and `UiTree::to_scene_graph()` lowering so every Tier-1 app projects cleanly to Tier-0 `svg_path`, `plotter_hpgl`, `mono_1bit`, and `braille_tty`.
- **ADR-25 (Hexagonal Pure-Data I/O Plumbing):** Isolate all OS I/O behind safe traits (`ClipboardPort`, `FileSystemPort`, `HttpPort`, `ClockPort`) with concrete cross-platform implementations (`arboard` behind `native-window` for OS clipboard; `WindowEvent::Ime` + `HoveredFile`/`DroppedFile` + `ThemeChanged` in `winit`; bounded std `TaskExecutor`; pure-Rust HTTP/1.1 + SSE client) and deterministic in-memory test doubles in `AppTestHarness<A>`. Zero native OS visual widgets permitted anywhere.
- **ADR-26 (Retained Parley/Taffy Caching & Strict Viewport Culling):** Cache shaped `Parley` text layouts and skip off-screen `ScrollView`/`Table` subtrees during layout measurement and `vello_cpu` painting, closing `VUX-STRESS-03` (`< 8.33 ms` warm on `live_dashboard_1000` and `10,000`-row virtualized `Table`/`ScrollView`).

---

## 4. Phase 4 — Epics, Stories & Gherkin Verification Harnesses

### EPIC-V3-01: Standard Application Ergonomics, OKLCH Themes & Keyed Reconciliation
- **Story 1.1 (`ERG-BUILDER-01`):**
  - *Given* a Counter + Todo app authored using `vux_runtime::prelude::*` (`VuxApp`, `col/row/btn/checkbox/input`, `Theme::obsidian()`),
  - *When* state mutates via `VuxApp::update` and `reconcile_from` diffs the rebuilt `Element` tree,
  - *Then* boilerplate drops from `247 LOC` to `< 95 LOC`, active focus, text caret/selection, and scroll offsets survive state updates intact, and all `Theme::obsidian()`, `Theme::porcelain()`, and `Theme::high_contrast()` token pairs pass WCAG 2.1 AA (`>= 4.5:1`).
- **Story 1.2 (`ERG-KEYMAP-01`):**
  - *Given* a `VuxApp` registering `KeyMap` shortcuts (`Primary+S`, `Primary+K`, `Escape`) and dynamic widget cursor hints,
  - *When* key chords and pointer moves are dispatched through `AppTestHarness`,
  - *Then* scoped shortcuts fire deterministic `UiEvent::KeyShortcut` messages without leaking characters into focused inputs, and cursor icons update (`Pointer`, `Text`, `Grab`, `ColResize`, `NotAllowed`).

### EPIC-V3-02: Production Pure-Vector Text Editing Engine, IME Preedit & Clipboard
- **Story 2.1 (`TXT-EDIT-01`):**
  - *Given* focused `Input` and multiline `Textarea` widgets containing mixed ASCII, Arabic RTL, Japanese CJK, and multi-byte Emoji (`"Hello مرحبا 日本語 🚀"`),
  - *When* the user clicks mid-string (Parley `Cursor::from_point`), drags to select, presses `Shift+Left`, `Ctrl+Right`, `Home`, `End`, `Delete`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`, `Ctrl+X`, `Ctrl+Z`, `Ctrl+Y`, and submits IME `Preedit("にほん", Some((0, 9)))` followed by `Commit("日本")`,
  - *Then* zero UTF-8 slicing panics occur, caret lands at the exact clicked grapheme (never jumping blindly to end), clipboard round-trips via `ClipboardPort`, undo/redo restores exact states (`>= 128` depth), and IME preedit renders with an analytical wavy Bezier underline (verified by non-identical pixel hash vs. non-preedit frame).

### EPIC-V3-03: Complete 28-Widget Pure-Vector Library, Overlays, Virtualization & Law Bridges
- **Story 3.1 (`WDG-SUITE-01`):**
  - *Given* all 28 widgets (`Button`, `Input`, `Textarea`, `NumberInput`, `Checkbox` tri-state, `Switch`, `RadioGroup`, `Slider` drag, `Select`, `Combobox`, `ColorPicker` OKLCH, `Tabs`, `Table` 10k virtualized, `TreeView`, `Accordion`, `ScrollView` X/Y + vector scrollbars, `SplitPane`, `MenuBar`, `ContextMenu`, `Popover`, `Tooltip`, `ToastStack`, `Modal`, `VectorIcon`, `VectorChart`, `VectorCanvas`, `FileBrowser`, `Spinner`/`Progress`/`Badge`),
  - *When* exercised interactively in `AppTestHarness` and audited via `layout.audit_ux_equations` + `build_accesskit_tree_update`,
  - *Then* all 28 widgets pass zero-overlap, WCAG AA contrast, and `>= 24×24 px` target audits, every floating overlay (`Select`/`Combobox`/`ContextMenu`/`Popover`/`Tooltip`/`Toast`) paints cleanly above normal layers with `0.0%` text bleed-through, and `accesskit_consumer` validates every semantic role/action.
- **Story 3.2 (`WDG-LAW-01` — VectorUX Law & Performance Proof):**
  - *Given* the full 28-widget showcase tree, `live_dashboard_1000`, and a `10,000`-row `Table` / `ScrollView`,
  - *When* rendered in `RenderMode::Solid`, `RenderMode::Wireframe`, and lowered via `UiTree::to_scene_graph()` into `SvgPathBackend` and `Mono1BitBackend`,
  - *Then* `RenderMode::Wireframe` produces distinct pure-stroke vector output (non-identical pixel hash, `0` filled raster bitmaps), SVG export contains `0` `<text` / `<image` tags and `> 0` `<path` vector elements, `Mono1BitBackend` renders cleanly within `128×64` 1-bit VRAM, and warm `live_dashboard_1000` + `10,000`-row `Table` both execute in **`< 8.33 ms`** (`> 120 FPS`).

### EPIC-V3-04: Real-World Pure-Data I/O Plumbing
- **Story 4.1 (`IO-PLUMB-01`):**
  - *Given* a `VuxApp` wired to `TaskExecutor`, `TimerScheduler`/`VirtualClock`, `ClipboardPort`, `FileSystemPort`, `AppStorage`, and `HttpPort`/`SseStreamClient`,
  - *When* a background task completes, a periodic timer fires, a file is dropped (`HoveredFile`/`DroppedFile`), preferences are saved/reloaded via `AppStorage`, and a local loopback `TcpListener` serves HTTP JSON + chunked AG-UI SSE `STATE_SNAPSHOT`/`STATE_DELTA` frames,
  - *Then* `RuntimeEvent<M>` wakes the app without blocking the UI thread, `AppStorage` survives reload atomically, `FileSystemPort` rejects `../` path traversal, `SseStreamClient` streams patches cleanly into `vux-genui::AguiStreamSession`, and `0` native OS dialogs/widgets are ever invoked.

### EPIC-V3-05: Live `vux run`, Bidirectional `DslApp`, Showcase App & Full Verification
- **Story 5.1 (`APP-RUN-01`):**
  - *Given* a `.vuxdsl` application file (`PRESET_MISSION_DASHBOARD`) and the new flagship `examples/vector_workbench.rs` app,
  - *When* executed via `vux run <file.vuxdsl> --snapshot` / `--wireframe` and `cargo run -p vux-runtime --example vector_workbench --release -- --snapshot`,
  - *Then* DSL events/modals/context menus round-trip bidirectionally with `vux-runtime` (`VUX-STRESS-04`), both solid & wireframe PNGs + Tier-0 SVG proof render deterministically with `0` errors, `audit_workflows.py` passes, `cargo clippy --workspace --all-targets -j 8 -- -D warnings` passes, and `cargo test --workspace --release -j 8` passes 100%.

---

## 5. Adversarial Red-Team Review & Risk Mitigations

| Adversarial Vector | Threat / Edge Case | Mandatory Design Guardrail & Regression Test |
| :--- | :--- | :--- |
| **1. VectorUX Law Erosion (`DIR-01`/`05`)** | Adding `arboard`, OS IME, or file pickers accidentally pulls in native OS dialogs or bitmap icons. | `arboard` is strictly UTF-8 text clipboard data; IME receives text events while VectorUX draws wavy Bezier preedit; `FileBrowser` is 100% pure-vector widgets; `VectorIcon` uses analytical `BezPath`; `RenderMode::Wireframe` + `UiTree::to_scene_graph()` SVG (`0 <text>/<image>`) test proves vector purity every CI run. |
| **2. UTF-8 & Surrogate Boundary Panics** | Clicking, selecting, word-jumping, or IME preediting inside Arabic/CJK/ZWJ Emoji strings slices mid-codepoint (`lesson-01M964VXQYGHVDM2XYN11ZT5J7`). | `TextBuffer` stores canonical char/grapheme-clamped byte offsets validated via `is_char_boundary`; adversarial fuzz/property test hammers 500 random edit sequences over `"a🇺🇸مرحبا日本語\n"`. |
| **3. Floating Overlay Clip & Click-Through** | `Select` dropdown or `ContextMenu` opened inside a clipped `ScrollView` gets sliced off or clicks leak through to widgets underneath. | Dedicated Pass 4 Floating Overlay layer sits outside ancestor `push_clip_rect`, auto-flips at viewport edges, and `hit_test_interactive` checks Modal -> Overlay -> Normal strictly in reverse paint order! |
| **4. Reconciler State Wipe & Cycle Bombs** | Key collisions, duplicate keys, or cyclic parent links panic or corrupt focus/scroll state. | Keyed reconciler deduplicates keys deterministically, enforces cycle-safe traversal (`BTreeSet` visited guard + depth cap `<= 128`), and preserves focus/scroll/caret across rebuilds. |
| **5. I/O Security & Blocking Stalls** | `FileSystemPort` path traversal (`../../etc/passwd`), HTTP response OOM bomb (unbounded body), SSRF scheme abuse (`file://`), or UI-thread deadlocks. | `FileSystemPort` canonicalizes & confines root-jailed access; `HttpClient` rejects non-`http://` schemes, caps response body (`<= 16 MiB`) & headers (`<= 64 KiB`), enforces connect/read timeouts, and runs strictly on bounded background workers (`<= 8` threads). |
| **6. Performance Illusion / Theatrics** | Claiming `120 FPS` without actually measuring warm `live_dashboard_1000` and `10k`-row `Table` (`lesson-01M9DR7W6N17B09V0TN5ZNEK92`). | Dedicated benchmark test in `vux-runtime` asserts real wall-clock warm frame times `< 8.33 ms` AND asserts off-screen culled nodes are genuinely skipped (`nodes_drawn << total_nodes`). |
| **7. Host KAGE Stability & V: Space** | Unbounded parallel builds risk Kernel-Power 41 (`lesson-01M8W0X41BQP1HSJ3BWWRC9PV8`) or V: `< 50 GB` free (`98.89 GB` currently). | Cap all builds with `-j 8` (`CARGO_BUILD_JOBS=8`), keep `target/` lean, and check `(Get-PSDrive V).Free / 1GB` before heavy release runs. |

---

## 6. Execution Plan (5 Incremental Verified Waves)

1. **Wave 1 (`EPIC-V3-01`):** `theme.rs`, `icons.rs`, `keymap.rs`, `builder.rs`, `reconcile.rs`, `app.rs`, `harness.rs` + unit & WCAG/reconciliation tests (~1 session).
2. **Wave 2 (`EPIC-V3-02`):** `text_edit.rs` (`TextBuffer` + Parley click-to-caret + selection + undo/redo + wavy Bezier IME preedit), `Input` + `Textarea` upgrades + `ClipboardPort` + adversarial UTF-8/IME/clipboard tests.
3. **Wave 3 (`EPIC-V3-03`):** Remaining 21 pure-vector widgets (`NumberInput`, `RadioGroup`, `Select`, `Combobox`, `ColorPicker`, `Tabs`, virtualized `Table`, `TreeView`, `Accordion`, `ScrollView` X/Y + vector scrollbars, `SplitPane`, `MenuBar`, `ContextMenu`, `Popover`, `Tooltip`, `ToastStack`, `Spinner`, `VectorIcon`, `VectorChart`, `VectorCanvas`, `FileBrowser`), Pass 4 Overlay layer, `RenderMode::Wireframe`, retained layout/text cache + viewport culling (`< 8.33 ms`), `a11y.rs` full roles, and `bridge_tier0.rs` (`UiTree::to_scene_graph()`).
4. **Wave 4 (`EPIC-V3-04`):** `io.rs` (`NativeClipboard` via `arboard`, `FileSystemPort`, `AppStorage`, `TaskExecutor`, `TimerScheduler`/`VirtualClock`), `http_sse.rs` (pure-Rust HTTP/1.1 + chunked + SSE -> `AguiStreamSession`), `window.rs` (`RuntimeEvent<M>`, IME, pointer capture, drag-drop, cursor icons, `ThemeChanged`, `CloseRequested`).
5. **Wave 5 (`EPIC-V3-05`):** Bidirectional `DslApp` + `vux run`, refactored `counter_todo.rs`, flagship `vector_workbench.rs` (solid + wireframe + Tier-0 SVG/1-bit proof), full workspace `clippy -D warnings` + `cargo test --release -j 8` + `audit_workflows.py` + `docs/specs/10_...` commit + PR & Number One sync.
