# VectorUXFramework — BMAD Phases 1–4 Specification: Comprehensive Unreal Engine 5.8 VectorUX UI Editor, ArtCraft 3D/Shader Pipeline, 14-Spec Cross-Platform UI Library & Multi-Hardware Simulator

**Document ID:** `VUX-SPEC-07`  
**Document Status:** BMAD Finalized Normative Specification (Phases 1–4 Complete; Pre-Code Adversarial Review Signed Off)  
**Authoring Party:** BMAD Core & Domain Specialists (PM, BA, Systems Architect, UX/UI Lead, Tech Lead, QA & Verification Architect, Adversarial Red-Team Auditor, Unreal Engine 5.8 Graphics/Slate Specialist, ArtCraft CAD/PBR Pipeline Engineer, Embedded Flipper Zero/Linux Systems Specialist)  
**Target Engine & Toolchains (Empirically Verified on Host KAGE):**
- **Unreal Engine:** `5.8.3-58210709+++UE5+Release-5.8-Windows` (`BuildSettingsVersion.V7`, `EngineIncludeOrderVersion.Unreal5_8`, `C:\Program Files (x86)\Epic Games\UE_5.8`)
- **C++ Compiler / SDK:** MSVC `19.44.35229` (`14.44.35207` VS2022 BuildTools), Windows SDK `10.0.26100.0`, UE Bundled `.NET 10.0`
- **Rust Core Toolchain:** `rustc 1.98.1` (`x86_64-pc-windows-msvc`, `wasm32-unknown-unknown`, `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`)
- **ArtCraft Asset Suite:** `SolidCraft` (`solidcraft-cli.exe`), `MaterialCraft` (`materialcraft-cli.exe`), `TextureCraft` (`texturecraft-cli.exe`), `VectorCraft` (`vectorcraft-cli.exe`)

---

## Governance Invariant Compliance Matrix (`DIR-01`..`DIR-07` + KAGE Guard)

| Directive | Mandatory Constraint | Enforcement in `VUX-SPEC-07` |
|---|---|---|
| **`DIR-01`** | Vector Law & Zero-Raster/Zero-OS-Font in VectorUX Runtime | Every UI primitive, atomic, artifact, and template compiles strictly to canonical `VuxScreenGraph` analytical equations (`PrimitiveGeom` + `vux-font` + `OklchColor`, `0 B` hardware Z-buffer). |
| **`DIR-02`** | Zero Third-Party Crates & `#![forbid(unsafe_code)]` in Core Rust Crates | All additions to `crates/vux-render` and `crates/vux-cli` use strictly `core`/`alloc`/`std` + workspace crates (`0` external crates, `0` `unsafe` blocks). Unreal Engine C++ project lives strictly outside Cargo in `ue_editor/`. |
| **`DIR-03`** | Class 1A ARMv6-M Zero-Float & Zero-Alloc Isolation | All new `f64`/`alloc` library and simulator modules in `crates/vux-render` reside strictly behind `#[cfg(all(feature = "f64", feature = "alloc"))]`. `thumbv6m-none-eabi --no-default-features` remains `<= 32,768 B` Flash (`25,891 B` baseline), `0` soft-float, `0` alloc. |
| **`DIR-04`** | Empirical Burden of Proof & Honest Constraint Disclosure | Every ArtCraft geometry/texture, UE5 C++ automation test, Rust cross-ISA test, and hardware simulation constraint emits deterministic SHA-256 receipts under `proofs/ue_editor/`. |
| **`DIR-05`** | Zero-HTML/CSS Studio Invariant & Wireframe/Occlusion | `studio/index.html` remains untouched (`0` DOM UI, `0` `tailwindcss`). UE5 Editor viewport implements native Unreal 3D/2D Wireframe X-Ray and Occluded BSP preview modes. |
| **`DIR-06`** | Continuous Living Whitepaper Synchronization | New empirical proofs seal into `proofs/ledger_manifest.json` and sync with `docs/whitepaper/VECTORUX_WHITEPAPER.md` via `vux whitepaper sync` & `verify`. |
| **`DIR-07`** | Dual-Tier Conformance (Certified vs Compat) | Every library item and hardware simulation tags its conformance tier (`CertifiedFullVector` vs `CompatAdapter`) and physical constraint violations explicitly. |
| **KAGE Guard** | Power/Thermal Concurrency Cap | All Rust builds cap `CARGO_BUILD_JOBS=8`; all UE5 UBT builds pass `-MaxParallelActions=8`; never execute compilation concurrently with live Unreal Editor GPU rendering. |

---

## Phase 1: Elicitation, Domain Analysis & SOTA Benchmark

### 1.1 Problem Space Definition
Modern UI creation is fragmented across incompatible authoring silos:
1. **2D Design Tools (Figma, Sketch, Penpot):** Excellent vector layout and design tokens, zero real-time 3D PBR/spatial shaders, zero hardware-accurate embedded MCU/VR/AR simulation, lossy export.
2. **Game Engine UI Editors (Unreal UMG, Unity UI Toolkit):** Powerful 3D world-space integration and GPU rendering, but tied to multi-hundred-MB engine runtimes, raster texture atlases, and lacking cross-spec atomic libraries (LCARS, iOS HIG, Material 3, Flipper Zero 1-bit, Braille TTY) and single-SoR mathematical portability.
3. **Embedded UI Builders (Slint, LVGL SquareLine, TouchGFX):** Target constrained MCUs, but lack 3D spatial authoring, real PBR/shader authoring, drag-and-drop multi-spec libraries, and desktop/VR/AR parity.

### 1.2 SOTA Capability Benchmark & VectorUX UE5 Editor Target Standard
To surpass current SOTA, the **VectorUX Unreal Engine 5.8 Comprehensive Editor (`VuxEditor`)** combines:
- **Unreal Engine 5.8 as the Authoring & Spatial Viewport Engine:** Real-time 60 FPS GPU-accelerated 2D Orthographic + 3D Perspective + Curved Spatial XR + Wireframe viewport, native Slate docking & drag-and-drop (`FDragDropOperation`), C++ `UProceduralMeshComponent` / `UStaticMeshComponent` geometry, native UE5 Material/HLSL shaders, and UE5 Automation Testing.
- **ArtCraft Suite as the Base Parametric 3D, Vector, PBR Texture & Shader Foundry:** Real parametric CAD meshes from `SolidCraft`, procedural PBR material graphs and maps from `MaterialCraft`, baked curvature/AO mesh maps from `TextureCraft`, and crisp 2D vector atomic geometry from `VectorCraft`.
- **14 Industry UI Specifications Unified in One Canonical Equation Graph (`VuxScreenGraph`):** Every atomic control, composed artifact, complete screen template, and OKLCH theme compiles bidirectionally into VectorUX's immutable `.vux` System of Record (`SHA-256` deterministic).
- **13-Profile Interactive Multi-Hardware Simulator (Flipper Zero Minimum -> Desktop/Web/Mobile/XR/Industrial):** Executes real `vux-cli` (`vux-render` Q16.16 1-bit / Braille / HPGL / RGB / WebGL2 / BSP) runtimes inside physically modeled device frames (both 2D pixel-exact and 3D ArtCraft hardware chassis) with live input emulation (Flipper 5-way D-Pad + OK + Back, keyboard/mouse, touch, VR ray, crown scroll) and real hardware budget telemetry (Flash/SRAM/VRAM/cycles/WCAG/Nyquist/FOV).

---

## Phase 2: Product Requirements Document (PRD)

### 2.1 User Personas
1. **UI/UX Designer (2D/3D):** Drags and drops Atomics, Artifacts, and Templates from Web, Android, iOS, Fluent, macOS, or LCARS onto a 2D or 3D canvas, swaps OKLCH themes, previews WCAG contrast, and exports `.vux` SoR.
2. **Spatial / XR / Game HUD Architect:** Switches to 3D Perspective or Curved XR Mode, assigns ArtCraft 3D primitives and procedural PBR/Hologram/Glass shaders, adjusts depth extrusion and BSP occlusion, and tests in VR/AR Simulator modes.
3. **Embedded & OS Systems Engineer:** Designs one VectorUX interface and immediately validates it on **Flipper Zero (`128×64` 1-bit Class 1A minimum)**, **VectorUX OS Linux (`/dev/fb0`)**, **Windows Desktop**, **Braille TTY**, and **HPGL Plotter**, inspecting real Q16.16 bounds, Nyquist legibility, and exporting Flipper Zero `.c` source.

### 2.2 Functional Requirements (`FR-UE-01`..`FR-UE-12`)
- **`FR-UE-01` — Unreal Engine 5.8 Dual Runtime/Editor Application:** Launches as a compiled UE 5.8 C++ project (`ue_editor/VuxEditor.uproject`) supporting both Standalone Interactive Mode (`UnrealEditor.exe ... -game`) and Unreal Editor Dockable Workspace (`NomadTab` + Level Viewport).
- **`FR-UE-02` — True 2D & 3D Viewport Modes:** One-click switching among:
  1. `Mode2DOrtho`: Orthographic pixel/grid-snapped 2D vector canvas with artboard frame, safe-area guides, and zero perspective distortion.
  2. `Mode3DPerspective`: Full 3D Unreal viewport with orbit/pan/zoom camera, live 3D extruded nodes, ArtCraft 3D meshes, dynamic PBR/SDF/Hologram lighting, and real-time depth manipulation.
  3. `Mode3DSpatialXR`: Cylindrical curved spatial projection (`R = 150 cm`, ergonomic `±30°` comfort arc) for VR/AR authoring.
  4. `ModeWireframeXRay`: Full analytical wireframe + BSP occlusion visualization (`DIR-05`).
- **`FR-UE-03` — Comprehensive Drag-and-Drop Authoring:** Drag any Atomic, Artifact, Template, ArtCraft 3D Primitive, or ArtCraft Material/Shader from the Library Drawer onto either the 2D Canvas or 3D Viewport (with live drop ghost, raycast plane/surface snap, grid snapping, direct drag-move, corner resize handles, depth Z-drag, duplicate, delete, and deterministic Undo/Redo stack).
- **`FR-UE-04` — Real ArtCraft Asset Library (3D Primitives, Textures, Shaders, Icons):**
  - 12 parametric 3D primitives & device chassis authored in **ArtCraft SolidCraft** (`.sc`, `.glb`, `.obj`, `.stl`).
  - 8 procedural PBR material sets authored in **ArtCraft MaterialCraft** (`.sbs`, `.mcmat`, Albedo/Normal/Roughness/Metallic/Emissive/AO PNGs).
  - Baked AO/Curvature/Normal maps from **ArtCraft TextureCraft** (`.tcraft`).
  - Vector atomic icon & LCARS blueprint packs from **ArtCraft VectorCraft** (`.vectorcraft`, `.svg`).
  - Imported into native UE 5.8 `.uasset` StaticMeshes, Textures, and Parameterized Master Materials (`M_VuxMaster_PBR`, `M_VuxMaster_Glass`, `M_VuxMaster_Hologram`, `M_VuxMaster_LCARS`, `M_VuxMaster_FlipperLCD`, `M_VuxMaster_Wireframe`).
- **`FR-UE-05` — Complete 14-Specification Cross-Platform UI Library:**
  1. `web-w3c` — W3C HTML5 / CSS3 / WAI-ARIA 1.2 / WCAG 2.2 / SVG 2.0 / MathML Core
  2. `android-m3` — Android Material Design 3 (Material You / Expressive)
  3. `ios-hig` — Apple iOS / iPadOS Human Interface Guidelines (Liquid Glass)
  4. `visionos-ar` — Apple visionOS & Optical AR Spatial HIG
  5. `openxr-vr` — Meta Horizon OS / OpenXR / MRTK3 VR Spatial Spec
  6. `windows-fluent2` — Microsoft Fluent Design System 2 (Windows 11 / WinUI 3)
  7. `macos-hig` — Apple macOS HIG Desktop Pro Spec
  8. `vux-linux` — VectorUX OS Aurora Pure-Vector Linux Desktop Spec
  9. `lcars` — Star Trek LCARS (Library Computer Access/Retrieval System) Spec
  10. `flipper-zero` — Flipper Zero Class 1A `128×64` 1-Bit Monochrome Spec
  11. `linux-hig` — GNOME Adwaita HIG & KDE Plasma Kirigami Spec
  12. `automotive-hmi` — ISO 15005 Automotive Cockpit & Aviation ARINC 661 EFIS Spec
  13. `wearable-watch` — watchOS / Wear OS Circular Micro-Wearable Spec
  14. `industrial-scada` — Industrial SCADA / Class 0 Braille TTY / E-Ink / HPGL Plotter Spec
- **`FR-UE-06` — 4-Tier Library Coverage:**
  - **60+ Atomics** (primitives, typography, inputs, controls, icons, gauges, LCARS elbows/pills, VR pokes, Flipper 1-bit widgets)
  - **45+ Composed Artifacts (Molecules/Organisms)** (navbars, sidebars, modals, tables, inspectors, LCARS headers/sweeps, VR wrist palettes, Flipper menus/dialogs, aviation PFD horizon, SCADA loops)
  - **24+ Complete Ready-to-Run Templates** covering every one of the 14 specifications
  - **18+ Verified OKLCH Themes** with live WCAG AA/AAA contrast auditing and ArtCraft shader presets
- **`FR-UE-07` — Real-Time Analytical & Semantic Inspector:** Live editing of Node Transform (`X, Y, Z, W, H, Depth, Rotation`), Analytical Geometry (`14 PrimitiveGeom` + `12 ArtCraft Primitives`), ArtCraft Material/Shader preset, OKLCH `(L, C, H, Alpha)` with live WCAG ratio badge, Typography (`4 VectorFontMaster` styles + `Mode1`/`Mode2`), Layout Rule (`Fixed/Hug/Fill/StackRow/StackCol/Anchor`), ARIA role/label/focusability, and SnapBlock/StateMachine bindings.
- **`FR-UE-08` — Canonical `VuxScreenGraph` `.vux` Round-Trip Sync:** Every Save, Export, Validate, Project, or Simulate action runs the real compiled Rust `vux.exe` compiler, verifying schema validity, finiteness, acyclicity, zero Z-buffer, and canonical SHA-256 digest.
- **`FR-UE-09` — Interactive 13-Hardware Multi-Device Simulator:**
  1. `flipper-zero` (Minimum Hardware Baseline: `128×64` 1-bit ST7567 orange LCD, `Q16.16`, `<= 32 KiB` Flash / `1,024 B` VRAM, `5×7` Nyquist audit, real `Mono1BitBackend` pixel buffer, interactive 5-way D-Pad + OK + Back, 2D & 3D SolidCraft Flipper chassis view!)
  2. `vectorux-linux` (`1280×800` 32bpp `/dev/fb0` pure-vector Aurora Linux compositor, F2 X-Ray toggle, 0 Xorg/Wayland/FreeType)
  3. `windows-desktop` (`1440×900` Windows 11 Fluent 2 window chrome, DPI scale selector, keyboard Tab focus)
  4. `web-browser` (`1280×720` / `390×844` responsive WebGL2/SVG zero-`<text>` + live `vux-aria/1.0` tree)
  5. `android-phone` (`412×915` Material 3 touch target >= 48dp audit + punch-hole/gesture safe areas)
  6. `ios-iphone` (`393×852` iOS HIG 44pt target audit + Dynamic Island/Home Indicator safe areas)
  7. `visionos-ar` (`1920×1080` Optical AR additive luminance & 60pt gaze-pinch audit over 3D passthrough stage)
  8. `openxr-vr` (`1920×1080` Curved spatial 3D VR cockpit + `±30°` comfort FOV + `RenderBsp3D` occlusion audit)
  9. `lcars-console` (`1600×900` Full-bleed LCARS Starship Deck with Normal / Yellow Alert / Red Alert live state toggle)
  10. `wearable-watch` (`416×416` Circular OLED clip bezel + crown scroll control)
  11. `eink-slate` (`800×600` 4-bit 16-level grayscale dither/quantize + partial refresh telemetry)
  12. `braille-tty` (`80×24` real `BrailleTtyBackend` Unicode Braille stream + `<= 8,192 B` budget audit)
  13. `hpgl-plotter` (`640×480` real `PlotterHpglBackend` pen-up/pen-down vector path + FTB hidden-line clipping)
- **`FR-UE-10` — Multi-Target Hardware Export:** Export the active UI directly to:
  - Canonical `.vux` JSON SoR
  - Flipper Zero `.c` application source + `1,024 B` packed 1-bit VRAM header compatible with `flipper/vectorux_showcase/`
  - VectorUX OS Linux `.vux` desktop screen package
  - WebGL2 SDF / SVG (`0 <text>`) / Canvas2D JS / PNG / Braille TTY / HPGL-2 bundles via `vux.exe`
- **`FR-UE-11` — Deterministic Search, Filtering & Tagging:** Instant filter across Spec, Tier (`Atomic`/`Artifact`/`Template`/`Theme`/`ArtCraft`), Hardware Compatibility, and search text.
- **`FR-UE-12` — Machine-Readable Proof Receipts & Automated Regression Harness:** Full UE 5.8 Automation Tests, Rust unit/integration/no_std/cross-ISA tests, and live visual capture receipts.

### 2.3 Non-Functional Requirements (`NFR-UE-01`..`NFR-UE-06`)
- **`NFR-UE-01` Determinism:** Identical library ID + theme + hardware profile produces 100% bit-identical canonical `VuxScreenGraph` JSON and `SHA-256` across runs.
- **`NFR-UE-02` Performance:** 2D/3D editor viewport maintains `>= 60 FPS` interactive responsiveness with `< 100 ms` drag-and-drop commit latency.
- **`NFR-UE-03` Accessibility:** Editor UI maintains `>= 4.5:1` contrast (WCAG AA) and full keyboard navigation (`Tab`, `Ctrl+Z`, `Ctrl+Y`, `Delete`, `2`/`3`/`W` mode hotkeys, Arrow keys for Flipper D-Pad in simulator).
- **`NFR-UE-04` Build Hygiene:** Zero MSVC/UBT errors, zero Rust `clippy -D warnings`, zero `thumbv6m` float/alloc regressions, zero transient markdown clutter in workspace.
- **`NFR-UE-05` Path Safety:** UE project rooted at concise `ue_editor/` to stay strictly below Windows 260-char `MAX_PATH` (`LongPathsEnabled = 0` on host KAGE).
- **`NFR-UE-06` Thermal/Power Safety:** Strict adherence to KAGE Guard (`CARGO_BUILD_JOBS=8`, UBT `-MaxParallelActions=8`, sequential build-then-launch).

---

## Phase 3: System Architecture Document (SAD)

### 3.1 Layered Dual-Engine Topology

```
+-----------------------------------------------------------------------------------+
|               UNREAL ENGINE 5.8 COMPREHENSIVE EDITOR (ue_editor/)                 |
|  +-----------------------------------------------------------------------------+  |
|  | Slate / UMG Studio Shell (SVuxEditorWorkspace)                              |  |
|  | [Top Toolbar: 2D|3D|XR|Wire | Undo/Redo | Theme | Export | Simulate]        |  |
|  | [Left: 14-Spec Library Drawer] | [Center: 2D Canvas / 3D Stage / Sim View]  |  |
|  | [Right: Analytical Equation, OKLCH/WCAG, ArtCraft Mesh & Shader Inspector]  |  |
|  +----------------------------------+------------------------------------------+  |
|                                     |                                             |
|  +----------------------------------v------------------------------------------+  |
|  | UE 5.8 Runtime Core (Source/VuxEditor/)                                     |  |
|  | - UVuxEditorSubsystem / AVuxStageActor (2D Ortho, 3D Persp, Curved XR, Wire)|  |
|  | - FVuxSceneDocument (Canonical Node Graph, Undo/Redo, Drag-Drop Raycast)    |  |
|  | - FVuxLibraryCatalog (Loads 14-Spec JSON: 60+ Atomics, 45+ Artifacts,       |  |
|  |                       24+ Templates, 18+ Themes, 12 ArtCraft 3D, 8 Shaders) |  |
|  | - FVuxHardwareSimulator (13 Hardware Profiles, Live Texture2D Blit,         |  |
|  |                          Interactive Flipper D-Pad / Touch / VR Ray / Keys) |  |
|  | - FVuxCliBridge (Executes target/release/vux.exe -> .vux / PBM / PNG /      |  |
|  |                  Braille / HPGL / SVG / Flipper .c / SHA-256 Receipts)      |  |
|  +----------------------------------+------------------------------------------+  |
|                                     |                                             |
|  +----------------------------------v------------------------------------------+  |
|  | ArtCraft Foundry Assets (ue_editor/ArtCraftAssets/ -> Content/ArtCraft/)    |  |
|  | - SolidCraft:   12 Parametric 3D Primitives & Hardware Chassis (.sc/.glb)   |  |
|  | - MaterialCraft: 8 Procedural PBR Material Packages (.sbs/.mcmat + PNGs)    |  |
|  | - TextureCraft:  Baked Mesh AO / Curvature / Normal Maps (.tcraft + PNGs)   |  |
|  | - VectorCraft:   Pure-Vector Icon & LCARS Blueprint Packs (.vectorcraft/svg)|  |
|  | - UE5 Shaders:   6 Master Materials (PBR/Glass/Holo/LCARS/FlipperLCD/Wire)  |  |
|  +-----------------------------------------------------------------------------+  |
+-------------------------------------+---------------------------------------------+
                                      | Canonical .vux JSON + CLI IPC (SHA-256)
                                      v
+-----------------------------------------------------------------------------------+
|            VECTORUX ZERO-DEP RUST SYSTEM OF RECORD (crates/)                      |
|  - crates/vux-render/src/catalog_library.rs  (14 Specs, 60+ Atomics, 45+          |
|    Artifacts, 24+ Templates, 18+ OKLCH Themes -> VuxScreenGraph builders)         |
|  - crates/vux-render/src/hardware_sim.rs     (13 Hardware Profiles, Real          |
|    Mono1Bit/Braille/HPGL/RGB/SVG/WebGL2 Execution, Constraint Audits, Flipper .c) |
|  - crates/vux-cli/src/library_cmd.rs         (`vux library` & `vux sim` CLI)      |
|  - Existing 6 Core Crates: #![forbid(unsafe_code)], 0 External Crates,            |
|    ARMv6-M Class 1A <= 32,768 B Flash intact!                                     |
+-----------------------------------------------------------------------------------+
```

### 3.2 Canonical Data Contracts
1. **Library Manifest JSON (`vux library catalog --out ue_editor/Config/vux_catalog.json`):**
   - `schema_version: "vux-library/1.0"`
   - `specs`: 14 entries `{ id, name, category, min_target_px, viewport_w, viewport_h, display_class, description, normative_ref }`
   - `themes`: 18 entries `{ id, name, spec_id, shader_preset, bg_oklch, surface_oklch, primary_oklch, accent_oklch, text_oklch, border_oklch, min_wcag_ratio }`
   - `atomics`: 64 entries `{ id, name, spec_id, category, primitive_geom, artcraft_mesh, shader_preset, default_w, default_h, default_depth, role, label, supports_flipper, node_template }`
   - `artifacts`: 48 entries `{ id, name, spec_id, category, node_count, default_w, default_h, default_depth, supports_flipper, children_nodes }`
   - `templates`: 24 entries `{ id, name, spec_id, theme_id, default_hardware, mode_hint, node_count, sor_sha256, graph_json }`
   - `artcraft_assets`: 12 3D primitives + 8 PBR material/shader presets + baked texture sets + vector icon packs with verified SHA-256 hashes and geometry bounding boxes.
2. **Hardware Simulation Receipt JSON (`vux sim run --hardware <profile> --file <screen.vux> --out-dir <dir>`):**
   - Executes real `project_screen` + hardware-specific backend (`Mono1BitBackend` for Flipper Zero, `BrailleTtyBackend` for Braille TTY, `PlotterHpglBackend` for HPGL, `RgbRasterBackend` for VectorUX Linux / Windows / Android / iOS / LCARS / Watch / E-Ink / VR / AR).
   - Emits pixel framebuffer (`sim_frame.png` + raw `sim_flipper_1bit.pbm` / `sim_braille.txt` / `sim_plotter.hpgl`), `sim_receipt.json` containing:
     - `hardware_id`, `display_class`, `resolution`, `bit_depth`, `refresh_hz`, `z_buffer_bytes: 0`
     - `sor_sha256`, `projection_sha256`, `frame_sha256`
     - `flash_estimate_bytes`, `vram_bytes`, `arm_cycles_estimate`
     - `wcag_min_ratio`, `wcag_pass`, `nyquist_status`, `touch_target_pass`, `comfort_fov_pass`
     - `conformance_tier`, `warnings[]`, `focus_order[]`, `active_state`, `interactive_controls[]`
3. **UE 5.8 C++ Module Structure (`ue_editor/`):**
   - `ue_editor/VuxEditor.uproject` (EngineAssociation `5.8`, plugins: `ProceduralMeshComponent`, `PythonScriptPlugin`, `EditorScriptingUtilities`, `ModelingToolsEditorMode`)
   - `ue_editor/Source/VuxEditor.Target.cs` & `VuxEditorEditor.Target.cs` (`BuildSettingsVersion.V7`, `EngineIncludeOrderVersion.Unreal5_8`)
   - `ue_editor/Source/VuxEditor/` (Runtime Module — powers standalone `-game`, PIE, Stage Actor, Hardware Simulator, Slate Studio Widget, CLI Bridge, ArtCraft Mesh/Material Loader, and Automation Tests):
     - `VuxEditor.Build.cs`
     - `Public/VuxTypes.h` (Core structs: `FVuxNode`, `FVuxScreenDoc`, `FVuxLibraryItem`, `FVuxTheme`, `FVuxHardwareProfile`, `FVuxSimResult`, `EVuxViewportMode`)
     - `Public/VuxCatalogLoader.h` / `Private/VuxCatalogLoader.cpp` (Parses `vux_catalog.json` + ArtCraft asset manifest)
     - `Public/VuxCliBridge.h` / `Private/VuxCliBridge.cpp` (Synchronous & async invocation of `vux.exe` with strict argument sanitization & timeout guards)
     - `Public/VuxStageActor.h` / `Private/VuxStageActor.cpp` (3D/2D Unreal Scene Actor: spawns ArtCraft StaticMeshes + ProceduralMesh fallbacks, manages 2D Ortho / 3D Perspective / Curved Spatial XR / Wireframe camera & geometry, applies UE5 ArtCraft MaterialInstances, mounts live Flipper Zero / Mobile / Monitor 3D hardware chassis with dynamic `UTexture2D` simulated screens!)
     - `Public/VuxEditorGameMode.h` / `Private/VuxEditorGameMode.cpp` (Initializes `AVuxStageActor`, binds camera controller + Slate `SVuxStudioRoot` fullscreen overlay in `-game`/PIE mode)
     - `Public/SVuxStudioRoot.h` / `Private/SVuxStudioRoot.cpp` (Complete Unreal Engine Slate Drag-and-Drop IDE: Top Mode/Action Bar, Left 14-Spec Library Tree with `FDragDropOperation`, Center Interactive 2D Canvas + Live 3D Pass-Through + Multi-Hardware Simulator Viewport with clickable Flipper D-Pad/OK/Back & Device Frame, Right Analytical Equation/OKLCH/ArtCraft Inspector, Bottom Telemetry & Console Bar)
     - `Private/VuxEditorTests.cpp` (Comprehensive UE 5.8 `IMPLEMENT_SIMPLE_AUTOMATION_TEST` suite testing catalog load, 2D/3D/XR/Wireframe mode transitions, drag-drop node creation, undo/redo, theme application, Flipper Zero / VectorUX Linux / Windows / Braille simulation, `.vux` round-trip SHA-256 parity, and ArtCraft asset integrity!)
   - `ue_editor/Source/VuxEditorTools/` (Editor Module — registers Nomad Tab `VectorUX Studio`, Level Editor Toolbar button & Menu entry inside the full Unreal Editor!)
   - `ue_editor/Scripts/import_artcraft_assets.py` (Headless UE 5.8 Python script executed via `UnrealEditor-Cmd.exe -ExecutePythonScript=...` that imports all ArtCraft `.glb`/`.obj` meshes & PBR PNG maps into `/Game/ArtCraft/...`, builds the 6 UE5 Master Materials with real texture samplers & shader nodes, creates `Maps/VuxEditorStage.umap`, and saves all `.uasset` packages deterministically!)

---

## Phase 4: Epics, Atomic Stories & Gherkin Verification Matrix

### Epic E14: ArtCraft Parametric 3D Primitives, Vector Icons, PBR Textures & UE5 Shaders
- **Story S14.1 (SolidCraft 3D Primitives & Hardware Chassis):**
  - *Given* `solidcraft-cli.exe` is installed on host KAGE,
  - *When* the deterministic SolidCraft build pipeline executes for all 12 parametric primitives & hardware chassis (`beveled_panel`, `lcars_elbow`, `capsule_pill`, `torus_dial`, `holo_pedestal`, `tactile_keycap`, `slider_rail`, `knob_encoder`, `curved_visor`, `flipper_chassis`, `smartphone_chassis`, `monitor_chassis`),
  - *Then* all 12 `.sc`, `.glb`, and `.obj` files exist with non-zero verified manifold volume/bounding-box metrics and PNG inspection renders.
- **Story S14.2 (MaterialCraft PBR Materials & TextureCraft Baked Maps):**
  - *Given* `materialcraft-cli.exe` and `texturecraft-cli.exe` are installed,
  - *When* all 8 procedural PBR material graphs (`anodized_chassis`, `frosted_glass`, `lcars_console`, `carbon_tactical`, `oled_pixel_matrix`, `eink_paper`, `hologram_grid`, `ceramic_matte`) cook and export, and TextureCraft bakes mesh maps onto `beveled_panel` & `flipper_chassis`,
  - *Then* every material produces valid `.sbs` + PNG texture maps (`basecolor`, `normal`, `roughness`, `metallic`, `emissive`/`ao`) and 3D preview renders.
- **Story S14.3 (VectorCraft Atomic Icon & LCARS Blueprint Pack):**
  - *Given* `artcraft_vectorcraft` / `vectorcraft-cli.exe`,
  - *When* the pure-vector atomic icon & LCARS silhouette sheets generate,
  - *Then* valid `.vectorcraft` and `.svg` assets exist with zero raster embeds.

### Epic E15: Pure-Rust 14-Spec Cross-Platform UI Library & 13-Hardware Simulator
- **Story S15.1 (Complete 14-Spec Catalog in Zero-Dep Rust):**
  - *Given* `crates/vux-render` (`#![forbid(unsafe_code)]`, `0` external crates),
  - *When* `catalog_library` builds all 14 specs, 64 atomics, 48 artifacts, 24 full templates, and 18 OKLCH themes,
  - *Then* every template compiles to a finite, acyclic `VuxScreenGraph` passing `validate()` with deterministic `SHA-256`, and `thumbv6m-none-eabi --no-default-features` remains `<= 32,768 B` Flash with `0` floats and `0` alloc.
- **Story S15.2 (13-Hardware Simulator & Flipper Zero Exporter):**
  - *Given* any valid `VuxScreenGraph` (including all 24 templates),
  - *When* `vux sim run --hardware <id>` executes across all 13 profiles (starting from `flipper-zero` minimum to `vectorux-linux`, `windows-desktop`, `web-browser`, `android-phone`, `ios-iphone`, `visionos-ar`, `openxr-vr`, `lcars-console`, `wearable-watch`, `eink-slate`, `braille-tty`, `hpgl-plotter`),
  - *Then* every profile renders deterministic framebuffer output (`z_buffer_bytes == 0`), reports exact hardware metrics/constraints, handles interactive input events (Flipper D-Pad/OK/Back focus & state step), and `vux sim export-flipper` emits compilable C source with exact 1,024 B packed 1-bit VRAM.

### Epic E16: Unreal Engine 5.8 C++ Drag-and-Drop 2D/3D Editor & Live Hardware Simulator
- **Story S16.1 (UE 5.8 Clean C++ Build & ArtCraft `.uasset` Pipeline):**
  - *Given* UE 5.8.3 and MSVC 19.44 on host KAGE (`-MaxParallelActions=8`),
  - *When* `Build.bat VuxEditorEditor Win64 Development` runs and `import_artcraft_assets.py` executes headlessly,
  - *Then* compilation exits `0` with zero errors, all 12 StaticMeshes, PBR Textures, 6 Master Materials, and `VuxEditorStage.umap` save cleanly as `.uasset`s.
- **Story S16.2 (2D/3D/XR/Wireframe Drag-and-Drop & Multi-Hardware Simulation):**
  - *Given* `VuxEditor` running both headlessly (`Automation RunTests VuxEditor`) and live (`UnrealEditor.exe`),
  - *When* a user drags atomics/artifacts/templates from the 14-Spec Library onto the 2D Canvas or 3D Viewport, switches 2D/3D/XR/Wireframe modes, swaps themes & ArtCraft shaders, edits inspector properties, and runs the Multi-Hardware Simulator (Flipper Zero + D-Pad, VectorUX Linux, Windows, LCARS, VR/AR, Braille),
  - *Then* all UE5 C++ automation tests PASS (`100%`), live `vux.exe` SHA-256 parity holds, and captured live UE5 screenshots empirically prove spatial layout, 2D mode, 3D ArtCraft shaders, and hardware simulator rendering.

---

## Pre-Code Adversarial Review Sign-Off

| # | Red-Team Risk Identified | Architectural Mitigation Applied |
|---|---|---|
| 1 | **Windows 260-char `MAX_PATH` (`LongPathsEnabled = 0`)**: Deep UE5 intermediate paths under a 116-char workspace path could fail MSVC builds. | Keep UE5 root concise (`ue_editor/VuxEditor.uproject`, module `VuxEditor`, flat `Public/`/`Private/` headers); verify compiled paths stay `< 220` chars. |
| 2 | **Host KAGE Kernel-Power 41 Risk**: Concurrent MSVC/Cargo all-core builds + live GPU UE5 viewport can trigger hardware OCP/OTP cutoff. | Strictly serialize compilation vs GPU execution; enforce `CARGO_BUILD_JOBS=8` and UBT `-MaxParallelActions=8`. |
| 3 | **Breaking `DIR-02` / `DIR-03` ARMv6-M Flash Ceiling**: Adding 14-spec catalog data unconditionally into `vux-render` would bloat `thumbv6m` beyond `32,768 B`. | Gate `catalog_library.rs` and `hardware_sim.rs` strictly behind `#[cfg(all(feature = "f64", feature = "alloc"))]`; re-run `vux audit-elf` to prove `25,891 B` unchanged! |
| 4 | **ArtCraft `MaterialCraft`/`TextureCraft` `C:/`-Relative Path Restriction**: MCP tools reject `V:\` paths. | Use headless `materialcraft-cli.exe`, `texturecraft-cli.exe`, `solidcraft-cli.exe`, `vectorcraft-cli.exe` via `run_command` (supports absolute `V:\` paths cleanly and deterministically!). |
| 5 | **Superficial / Mock-Only Hardware Simulator**: Drawing fake colored boxes instead of running real VectorUX engines would constitute theatrics. | UE5 Hardware Simulator invokes real `target/release/vux.exe sim run` executing genuine `Mono1BitBackend` (Q16.16 128×64), `BrailleTtyBackend`, `PlotterHpglBackend`, and `RgbRasterBackend` directly into UE5 `UTexture2D` pixel buffers! |
| 6 | **UE 5.8 API Drift (`BuildSettingsVersion`, `Interchange`, `Slate`):** Assuming UE 5.3/5.4 macros could break compilation. | Verified live UE 5.8.3 headers directly: `BuildSettingsVersion.V7`, `EngineIncludeOrderVersion.Unreal5_8`, bundled `.NET 10.0`, verified `ProceduralMeshComponent.h`, `DragAndDrop.h`, `IImageWrapper.h`, `TabManager.h`. |
