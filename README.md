# VUX (`VectorUXFramework` `v0.3.0` — Rust Zero-DOM Pure-Vector UI & Verified GenUI Engine)

[![GitHub Release](https://img.shields.io/github/v/release/Shadow-Software-Platform/vectorux-framework?color=0ea5e9&label=Release)](https://github.com/Shadow-Software-Platform/vectorux-framework/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/ci.yml?branch=main&label=CI)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/ci.yml)
[![CodeQL](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/codeql.yml?branch=main&label=CodeQL)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/codeql.yml)
[![Docs Portal](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/pages.yml?branch=main&label=Docs%20Portal)](https://shadow-software-platform.github.io/vectorux-framework/)
[![Release Pipeline](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/release.yml?label=Release%20Pipeline)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/release.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024%20%7C%20forbid%28unsafe__code%29-f97316.svg)](./Cargo.toml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-059669.svg)](./Cargo.toml)

**Author:** Raul Astudillo Markoch

**Deterministic `#![no_std]` Equation Kernel + Native Production Zero-DOM UI Runtime (`winit`/`wgpu 30`/`vello_cpu`/`taffy`/`parley`/`accesskit`) + Verified 2026 GenUI Protocol (`A2UI v1.0`, `AG-UI`, `MCP Apps`) + Domain-Agnostic Semantic & Multi-Domain UI Layer (`VUX-SPEC-11`: Web Replacement, 3D Visualization, Sequenced 3D Presentations)**

> **Disambiguation:** **VUX (`VectorUXFramework`, [`Shadow-Software-Platform/vectorux-framework`](https://github.com/Shadow-Software-Platform/vectorux-framework))** is an open-source (`MIT OR Apache-2.0`) Rust zero-DOM pure-vector UI, bare-metal embedded, and verified GenUI engine. It is unrelated to `vectorux.com` (digital design studio), `JingMatrix/Vector` (Android ART/Zygisk hooking framework), `Vector UI` (React/shadcn registry), `VectoJS`, `Vectora`, or Eclipse/Vector Informatik `VAF`.

> **Visit the Pure-VectorUX Documentation Portal:**  
> **[https://shadow-software-platform.github.io/vectorux-framework/](https://shadow-software-platform.github.io/vectorux-framework/)**  
> 100% WebGL2 pure-vector portal (`0` HTML UI DOM, `0 B` Z-buffer, Lengyel/Slug GPU Bézier typography, `30` 2DGS splat plates, `17` public zero-unsafe Rust crates, flagship Live VUX-DSL IDE `/ide/`, live Atari 520STfm & Flipper Zero emulators, Interactive Training Course, Archify blueprints, and sealed scientific whitepaper).

> **The Vector Law:** *Every UI surface has a deterministic mathematical representation (exact layout geometry, perceptual OKLCH contrast, touch-target bounds, and accessibility semantics) that can be verified BEFORE a single pixel is committed to screen.*

---

## v2.0 Tiered & Multi-Domain Architecture (`VUX-SPEC-09..14`, ADR-19..25)

VectorUX enforces a strict **layered boundary** across **17 public workspace crates** (every workspace crate enforces `#![forbid(unsafe_code)]`):

| Tier | Crates | Dependencies | Role |
|---|---|---|---|
| **Tier 0 — Deterministic Kernel** | `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html`, `vux-dsl` | **Zero external runtime crates** (`#![no_std]` + `alloc` / `f64`) | Cross-ISA bit-exact math (`Q16`/`det_f64`), OKLCH/WCAG 2.1, SDFs, EWA 3DGS & 2DGS Gaussian splats (`Q16` + `det_f64`), BSP compression (`VUXB` v1.0 + `.vuxs`), 7 zero-Z display backends + `#![no_std]` RGB565 scanline streaming (`640 B` SRAM for `320×240`) & `DirtyRectTracker`, `VuxScreenGraph` v2 SoR (`v1 -> v2` migration + fractional indexing), reactive VUX-DSL v2 compiler/VM + span-preserving `ast_patch` + cycle-safe `import`s |
| **Tier 1 — Native Runtime & Codecs** | [`crates/vux-runtime`](crates/vux-runtime), [`crates/vux-splat`](crates/vux-splat) | `winit 0.30`, `wgpu 30`, `vello_cpu 0.5`, `vello_gpu 0.5`, `taffy 0.16`, `parley 0.14`, `accesskit 0.25`, `accesskit_consumer 0.39` (`vux-splat`: **0 external deps**) | Real CSS Flexbox & Grid with affine-vs-geometry invalidation + incremental `Memo`/`Store` subtree relayout + `BezPath` cache + `BoundsTree` R-tree batcher (`36` `UiNodeKind` widgets, Tier-1 `SpringStepperQ30` motion, RBAC/Optimistic, focus-bubbling `Action`s, live zero-recompile VUX-DSL hot-reload), `vello_gpu 0.5` Sparse Strips (`4K @ 254.81 FPS p95`), public-domain Lengyel WGSL Slug text, analytical `erf` vector feathering, safe `SharedOffscreenGpu` pool, native Android/iOS mobile core (`SafeAreaInsets`, `SoftKeyboardState`, `TouchGestureRecognizer`, `MobileClipboardBridge`), `accesskit_consumer` `A11yTreeDelta`, 4-pass `0 B` Z-buffer `wgpu 30` multi-cloud + 4DGS compositor; clean-room `.ply`/`.spz` v1–v4 (RFC 8878 ZSTD + Wigner D-matrix SH)/`.glb` codecs, 1M Hierarchical LOD Tree, analytic 3D ray-ellipsoid BVH picking & 2DGS fitter |
| **Tier 2 — Verified GenUI, Platform, Studio & DX** | [`crates/vux-genui`](crates/vux-genui), [`crates/vux-studio-core`](crates/vux-studio-core), [`crates/vux-platform`](crates/vux-platform), [`crates/vux-cli`](crates/vux-cli), [`extensions/vscode-vux-dsl`](extensions/vscode-vux-dsl) | `serde`, `serde_json`, `ed25519-dalek` (Ring-3 `vux-platform` only), `vux-runtime` | Official externally-tagged **A2UI v1.0** (`@catalogId`, `@path`, `@call`, `@checks`, `@accessibility`, `21` components + `INV-SPLAT-01..04` + SSRF allowlist), **AG-UI 1.0** (`STEP_*`, `REASONING_*`, `ACTIVITY_*`, HITL `interrupt`/`resume`, RFC 6902 JSON-Patch), **MCP Apps SEP-1865** (`2026-01-26` JSON-RPC bridge, App-Provided Tools, CSP sandbox), `SpecStreamDecoder` & `CompactVuxGenUiCodec` (`69%` payload cut), **Pre-Render Equation Verification Gate**, `.agents/skills/vux-genui/`, `vux-studio-core` inspector + 3-way-merge codegen + 5-target exporter + `R-09` sanitizer, `vux-platform` local & SaaS daemon (`vux platform`, `.vuxproj/` WAL, `.vuxbundle`, Ed25519/RBAC, LWW/WS sync, WASI/Firecracker sandboxes), `vux build --platform android\|ios`, `vux run --watch`, `vux splat --v4`, zero-dep LSP 3.17 (`vux dsl lsp`) + VS Code live sync |
| **Tier 3 — Semantic & Multi-Domain (`VUX-SPEC-11`)** | [`crates/vux-semantic`](crates/vux-semantic), [`crates/vux-web`](crates/vux-web), [`crates/vux-viz3d`](crates/vux-viz3d), [`crates/vux-present3d`](crates/vux-present3d) | **Zero external crates** (`std` + workspace only, `#![forbid(unsafe_code)]`) | Domain-agnostic semantic contracts (responsive 8/12-col grids, constraint `WizardFsm`, `CameraBasis` + near-plane clipping, `SpatialGraph`, `K-P-4` cinematics, pre-render gates) powering **Domain 1** (`vux-web`), **Domain 2** (`vux-viz3d`: math surfaces, 50k `VUXB`+Stiefel big data, live 3D telemetry), and **Domain 3** (`vux-present3d`: 3D slide constellation with diegetic 3D cards, embedded live scenes/widgets & JSON round-trip persistence) |
| **Target Shims (Dual-WASM & Bare-Metal)** | `crates/vux-thumb-harness`, `crates/vux-wasm-shim` (Module A), `crates/vux-studio-compat-wasm` (Module B) | `#![no_std]` / `std` `wasm32`, zero `unsafe {}` blocks | ARM Cortex-M0+ (`thumbv6m-none-eabi`) ELF audit (`25,895 B` Flash); Module A `0`-import `wasm32` with O(1) coalescing segregated free-list & `256 KiB` linear-memory TLV ring-buffer (`3.3 ms` p99, `0.1 ms` incremental input, `0 B` leak across `10k` alloc/free cycles & `500` frames); Module B `CompatMode` WebWorker (`1.56 MiB <= 128 MiB`) |
| **Experimental / Lab Targets** | `crates/vux-desktop`, `distro/`, `ue_editor/`, `flipper/`, `formal/` | Linux framebuffer / UE5 / Flipper / Lean 4 | Experimental showcase & hardware targets (security-hardened; not required for core desktop/GenUI production usage) |

---

## Quickstart & Peer-Reviewer Reproduction (Runs Out-of-the-Box with Cargo)

```powershell
# 1. Run full workspace test suite (649/649 passed in --release; cap parallel jobs on KAGE)
$env:CARGO_BUILD_JOBS = "8"
cargo test --workspace --release

# 1b. Initialize & launch local VUX-Studio platform daemon, export/import .vuxbundle & verify P7 E2E parity
cargo run --release -p vux-cli -- platform init ./my-app --name "My App"
cargo run --release -p vux-cli -- platform --project ./my-app --port 8787
cargo run --release -p vux-cli -- platform verify-e2e --out-dir proofs/platform
cargo run --release -p vux-cli -- bundle export ./my-app -o ./my-app.vuxbundle
cargo run --release -p vux-cli -- bundle import ./my-app.vuxbundle --out-dir ./my-app-copy

# 2. Launch Multi-Domain VUX-SPEC-11 Apps (native GPU window, or pass --snapshot / --svg / --wireframe)
cargo run --release -p vux-cli -- demo web
cargo run --release -p vux-cli -- demo viz3d --mode math
cargo run --release -p vux-cli -- demo viz3d --mode bigdata --dataset-size 50000
cargo run --release -p vux-cli -- demo viz3d --mode telemetry
cargo run --release -p vux-cli -- demo present3d --mode live3d
cargo run --release -p vux-cli -- demo present3d --mode overview --wireframe --snapshot present3d_xray.png

# 3. Round-2 SOTA Benchmarks (`VUX-SPEC-14` P4–P8), Mobile Packaging & Live DSL Hot-Reload
cargo run --release -p vux-runtime --example bench_4k_vello_gpu -- -o proofs/perf/p5_gpu_vector_slug_feather.json
cargo run --release -p vux-runtime --example bench_10k_interactive -- -o proofs/perf/high_entity_10k_interactive.json
cargo run --release -p vux-cli -- splat bench --splats 100000 --width 640 --height 480 --warm-frames 60 -o proofs/perf/splat_100k_warm_throughput.json
cargo run --release -p vux-cli -- build --platform android --app ./app.vuxdsl --out-dir ./android_scaffold --bundle-id io.vectorux.app --json
cargo run --release -p vux-cli -- run ./app.vuxdsl --watch
cargo run --release -p vux-cli -- dsl codegen preset:mission --out-dir ./generated_app --json

# 4. Launch native GPU examples (or pass --snapshot / --gpu-snapshot <file.png>)
cargo run -p vux-runtime --example counter_todo --release
cargo run -p vux-genui --example genui_agent_surface --release
cargo run -p vux-runtime --example live_dashboard_1000 --release

# 5. Regenerate & verify Gaussian Splat ADR receipts (ADR-13 & ADR-14) + full peer-review audit
cargo run --release -p vux-cli -- verify-adrs --out-dir proofs/adr --adr 13,14
python scripts/audit_workflows.py
python scripts/verify_gaussian_splats_peer_review.py
python docs/whitepaper/build_ieee_whitepaper.py --verify
cargo run --release -p vux-cli -- whitepaper verify
n1 whitepaper verify --json

# 6. Start the VUX-DSL Language Server or local Pure-Vector Studio & Live DSL IDE (`http://127.0.0.1:8080/ide/`)
cargo run -p vux-cli --release -- dsl lsp
cargo run -p vux-cli --release -- serve --port 8080

# 7. Run cross-ISA WASM bit-parity & 1,000-button zero-OOM stress test (Node.js)
node crates/vux-wasm-shim/verify_wasm32_parity.mjs
node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs
```

---

## Verified v2.0, Multi-Domain & Gaussian Splat Empirical Proofs

| Verification Gate | Measured Outcome | Proof Artifact |
|---|---|---|
| **Round-2 SOTA Leap (`VUX-SPEC-14` P4–P8)** | **P4 2026 GenUI Interop:** Externally-tagged A2UI v1.0 (`@catalogId`/`@path`/`@call`/`@checks`/`@accessibility`), AG-UI 1.0 HITL `interrupt`/`resume` + `STEP_*`/`REASONING_*`/`ACTIVITY_*`, MCP Apps SEP-1865 (`2026-01-26` + App-Provided Tools + CSP), `SpecStreamDecoder` & `CompactVuxGenUiCodec` (`650 B` vs `2,107 B` JSON = `30.84%`, `18` negative controls); **P5 Tier-1 GPU Vector/Text:** `vello_gpu 0.5` Sparse Strips **4K (`3840×2160`) `warm_p50 = 3.039 ms` (`329.07 FPS`) / `warm_p95 = 3.925 ms` (`254.81 FPS`)** (`59.25 dB` parity, `0 B` Z-buf), Lengyel Slug WGSL (`71.57–81.80 dB` PSNR incl. 45° perspective + browser WebGPU HUD), analytical `erf` vector feathering (`<= 1/255` delta, `0` blur textures), safe `SharedOffscreenGpu` pool (`840.98 ms -> 0.763 ms`, **`99.91%` init cut**, `0` unsafe); **P6 Next-Gen 3DGS:** Clean-room zero-dep RFC 8878 ZSTD + `.spz` v4 (`0x184D2A53` + 16 frames + exact Wigner D-matrix SH), **1M-splat Hierarchical LOD Tree** (`99,629` cut @ **`255.08 FPS p50` / `240.16 FPS p95`**, `16` radix dispatches, `0 B` Z-buf), analytic 3D ray-ellipsoid BVH picking (`0.0 mm` err), multi-cloud unified sort + `K-P-4` 4DGS playback; **P7 Native Android/iOS & Web A11y v2:** 8-crate `--no-default-features` `cargo check` PASS on `aarch64-linux-android` & `aarch64-apple-ios`, `SafeAreaInsets`/`SoftKeyboardState`/`TouchGestureRecognizer`/`MobileClipboardBridge`, `vux build --platform android\|ios` (`R-09` sanitized), `accesskit_consumer 0.39.3` `A11yTreeDelta`, WASM32 `TLV_OUT_A11Y_DELTA_JSON (0x8006)` (`0` imports), Zero-URL-Flag `Alt+Shift+A` lazy discovery, virtual `10,000`-row `role="grid"` + `autocomplete`, `0` painted DOM px; **P8 MCU Scanline, Hot-Reload, Reactive, Actions & `BoundsTree`:** Tier-0 `#![no_std]` RGB565 scanline (`640 B` SRAM for `320×240` = **`240×` reduction**, `3.27%` dirty flush, bit-exact oracle, `thumbv6m` `15/15` `25,895 B` Flash), live VUX-DSL hot-reload (`0.322 ms < 16 ms`, scroll/focus preserved, syntax-error rollback, `vux run --watch`), `Memo`/`Store` (`0` recomputes on 50 unrelated writes; `480 -> 3` incremental Taffy measures, `24` subtree skips), focus-bubbling `Action`s & `BoundsTree` (`196 -> 4` batches = `49×`, `0` inversions across `238` overlap pairs) | [14_VUX_ROUND2_SOTA_ENHANCEMENTS_SPEC.md](docs/specs/14_VUX_ROUND2_SOTA_ENHANCEMENTS_SPEC.md), [p4_genui_2026_interop.json](proofs/v2/p4_genui_2026_interop.json), [p5_gpu_vector_slug_feather.json](proofs/perf/p5_gpu_vector_slug_feather.json), [p6_splat_v4_lod_picking_4dgs.json](proofs/perf/p6_splat_v4_lod_picking_4dgs.json), [p7_mobile_cross_compile_and_runtime.json](proofs/mobile/p7_mobile_cross_compile_and_runtime.json), [browser_a11y_v2_e2e.json](proofs/a11y/browser_a11y_v2_e2e.json), [p8_mcu_scanline_hotreload_reactive_actions.json](proofs/v2/p8_mcu_scanline_hotreload_reactive_actions.json) |
| **Gap-Closure & SOTA Parity (`VUX-SPEC-13` P0–P3)** | **P0 Browser A11y/IME:** Opt-in `CompatMode` (`CERT-0001`, `?compat=1`) 0-px ARIA/IME projection (`vux-a11y.js` + `vux-wasm-shim` TLV opcodes `0x0009`/`0x000A`/`0x8005`, `0` rendered DOM px, `<= 256` cap); **P1 SEO/Brand:** `sitemap.xml` (`197` URLs), `robots.txt`, JSON-LD + `<noscript>` crawlable shells (`0` rendered px) & crates.io 5-keyword compliance; **P2 Motion, Enterprise & GenUI-21:** Tier-1 `SpringStepperQ30` + `K-P-4`, analytical animated icons, `SlideToConfirm` (`36` `UiNodeKind`), `PermissionPolicy` (`0.0 px` RBAC layout invariance), `Optimistic<T>`, editable/filterable/multi-select `Table`, `21`-component A2UI catalog + `.agents/skills/vux-genui/`; **P3 High-Entity Perf, WebGPU Probe & 3-Way Codegen:** `bench_10k_interactive` (`10k` Table rows + `10k` ScrollView items = `20k` entities: `0` warm Taffy solves, `60/60` affine fast-paths, **`cpu_p50 = 3.866 ms`**, **`cpu_p95 = 5.000 ms`**, **`gpu_p95 = 0.542 ms`**, `hit_p95 = 82.6 us`, `0 B` Z-buf); `100k` warm GPU splats on RTX 4080 SUPER Vulkan **`warm_p50 = 4.679 ms` (`213.74 FPS`)**, **`warm_p95 = 4.938 ms` (`202.52 FPS`)**, `16` radix dispatches, `0 B` Z-buf; single-canvas browser WebGPU (`backend=webgpu`, `100,000` WGSL splats, NVIDIA Ada Lovelace, `depth=0`) + forced WebGL2 fallback; VAF-style LCS 3-way-merge `vux dsl codegen` (`exit 0` clean / `exit 2` conflict / `exit 1` unsafe traversal); **`625/625`** workspace `--release` tests PASS (`0` clippy warnings) | [13_VUX_GAP_CLOSURE_AND_SOTA_PARITY_SPEC.md](docs/specs/13_VUX_GAP_CLOSURE_AND_SOTA_PARITY_SPEC.md), [p2_motion_enterprise_genui.json](proofs/v2/p2_motion_enterprise_genui.json), [high_entity_10k_interactive.json](proofs/perf/high_entity_10k_interactive.json), [splat_100k_warm_throughput.json](proofs/perf/splat_100k_warm_throughput.json), [browser_webgpu_probe_e2e.json](proofs/perf/browser_webgpu_probe_e2e.json), [vux_3way_merge_codegen.json](proofs/codegen/vux_3way_merge_codegen.json) |
| **Phase P0–P7 Complete Local + SaaS `VUX-Studio` Platform & Sealed Parity (`VUX-SPEC-11..12`)** | `607/607` unfiltered workspace `--release` tests across `17` crates (`0` warnings, `0` unsafe, `VUX-STRESS-01..06` resolved); `VuxScreenGraph` v2 (`vux screen migrate`), `vux_dsl::ast_patch` (`1.634 ms` `wasm32`), `vux-studio-core` GenUI repair loop + `vux demo export-all` (`14` artifacts) + `vux sim run --all --json` (`13/13` HW); converged 7-pane `studio/vux_studio.html` Dual-WASM (`0`-import Module A `3.3 ms` p99 / `0.1 ms` input / `0 B` 10k-cycle leak / `0` full reparses across `500` frames + Module B `1.56 MiB` WebWorker, `0` DOM UI px, `0 B` Z-buf); `vux-platform` `.vuxproj/` SHA-256 WAL crash recovery `< 50 ms`, `.vuxbundle` `100%` SHA-256 round-trip, SaaS Ed25519 (`RFC 8032`) auth + 4-role RBAC + `500`-op LWW chaos `< 100 ms` + `deploy/edge/` TLS 1.3; WASI zero-capability & Firecracker zero-NIC SquashFS runners (`deploy/microvm/`), lease-expiry `DeadLetter` reaper (`0` orphaned sandboxes), per-tenant quotas, `100%` `< 100 ms` block rate on `.spz` bomb, cyclic `.vuxdsl` import, `50,001`-splat A2UI & SSRF (`adversarial_saas.rs`); `vux platform verify-e2e` (`9/9` E2E + `12/12` security, bit-exact across runs, cryptographically sealed in `proofs/ledger_manifest.json` with 1-byte tamper negative control verified) | [12_VECTORUX_PLATFORM_LOCAL_SAAS_SPEC_AND_PLAN.md](docs/specs/12_VECTORUX_PLATFORM_LOCAL_SAAS_SPEC_AND_PLAN.md), [platform_e2e_parity.json](proofs/platform/platform_e2e_parity.json), [adversarial_security_receipt.json](proofs/platform/adversarial_security_receipt.json) |
| **Gaussian Splat Kernel & 7 Backends (`ADR-13`)** | Tier 0 EWA/2DGS/`Q16` (`2.286 LSB <= 2.5`), Stiefel `VUXB` (`5.2e-16`), `.vuxs` 10k `170,393 B` (`12/12` KNN, `7.58×` vs linear), `7/7` display classes (`0 B` Z-buf), ARMv6-M core `25,895 B` / linked `q16_splat_summary` `11,440 B` Flash (`0` float/alloc) | [adr13_gaussian_splat_kernel.json](proofs/adr/adr13_gaussian_splat_kernel.json) |
| **Clean-Room Codecs, 2DGS & `wgpu 30` (`ADR-14`)** | Clean-room `.spz` v2 (`20.83×` vs `.ply` @ `1,024` noisy SH-3 splats), same-image `128×128` `2DGS` `19.81 dB` / `64,780 B` (`> 18.154 dB` BFOS, `20.85 dB` Bayes floor), `wgpu 30` RTX 4080 SUPER `66.19 dB` parity + `O(N)` 4-pass GPU LSD radix sort (`100k` splats / `16` fixed dispatches), 4-pass `0 B` Z-buf compositor, `4/4` `INV-SPLAT` | [adr14_gaussian_splat_runtime_codecs.json](proofs/adr/adr14_gaussian_splat_runtime_codecs.json) |
| **Tier 1 Multi-Script + GPU Runtime** | Real mixed-case Latin, RTL Arabic, Japanese, Color Emoji, Gaussian shadows, 0/N modal text bleed-through, `AriaLive` -> `accesskit::Live`, Windows `wgpu` DX12/Vulkan hardware present | [runtime_multiscript_card.png](proofs/v2/runtime_multiscript_card.png), [example_counter_todo_gpu.png](proofs/v2/example_counter_todo_gpu.png) |
| **1,000-Widget Live CSS Grid (`--bench-frames 60`)** | `3,005` live nodes (`277` visible culled): **`gpu_p95 = 7.62 ms`** (`< 8.33 ms`, `120+ FPS`), **`cpu_p95 = 6.88 ms`** (`< 16.67 ms`), **`z_buffer_bytes = 0`** | [example_dashboard_1000.png](proofs/v2/example_dashboard_1000.png) |
| **Verified GenUI (A2UI + AG-UI + Sealed Gate)** | Incremental chunked SSE + RFC 6902 JSON-Patch; sealed `VerifiedUiSurface` + atomic `AguiSessionTransaction`; rejects `12×12 px` / `1.5:1` / overlapping / WCAG 1.4.11 `< 3:1` / unsafe `SplatView` surfaces (`0` frames rendered) | [genui_a2ui_surface.png](proofs/v2/genui_a2ui_surface.png), [example_genui_agent.png](proofs/v2/example_genui_agent.png) |
| **Cross-ISA `wasm32` Parity & OOM/1k Stress** | `100.0%` identical SHA-256 (`x86_64 -O0/-O3 == wasm32`), `0` WASM imports, O(1) coalescing segregated free-list (`1,000` buttons in `906 ms`, `236`-line DSL `1.634 ms`, `0 B` leak), `18,000`-`<div>` bomb rejected with `WASM_ERR_OOM (-12)` (`9/9` + `9/9`) | [wasm32_parity.json](proofs/cross_isa/wasm32_parity.json) |
| **Pure-Vector GPU Slug WebGL2 VUX-DSL IDE (`/ide/`) & `vux serve`** | Zero-DOM (`domUiElementCount=0`, `DEPTH_BITS=0`, `STENCIL_BITS=0`, `0` WASM imports, `0 B` 60-frame leak) Lengyel/Slug GPU WebGL2 IDE (`docs/portal/vux/vux-ide.js` + `studio/dsl_ide.html` + `studio/vux_wasm_shim.wasm` `5,075,022 B`): 6 presets, VS Code-grade editing/scrolling/selection/clipboard/undo/AltGr/Format, Bidirectional Preview↔Code Inspect, Headless Equation VM, OLED `128×64` & SDF Braille `80×24` target projections, Obsidian↔Porcelain + `0–100%` X-Ray curtain, CWE-22/CWE-59 confined `vux serve /ide/` + `/vux/*`; `28/28` real mouse/keyboard E2E + `29/29` desktop & `11/11` mobile portal routes PASS | [dsl_ide_e2e.json](proofs/dsl/dsl_ide_e2e.json), [ide_01_mission_dashboard.png](proofs/dsl/ide_01_mission_dashboard.png) |
| **Bare-Metal ARM Cortex-M0+ (`thumbv6m`)** | `15/15` ELF32 checks: `q16_class1a_core` **`25,895 B`** Flash, `with_font` excl. ROM **`32,632 B`**, Mode 1 ROM **`6,088 B`**, **`1,040 B`** SRAM, `0` `__aeabi_d*`, `0` alloc | [thumbv6m_elf_audit.json](proofs/cross_isa/thumbv6m_elf_audit.json) |

---

## Specifications & Documentation

- [VUX-SPEC-14: Round-2 SOTA Enhancements (`P4`–`P8`: 2026 GenUI, `vello_gpu` 4K + WGSL Slug, SPZ v4 + 1M LOD/4DGS, Android/iOS + Web A11y v2, MCU Scanline + Hot-Reload + `BoundsTree`)](docs/specs/14_VUX_ROUND2_SOTA_ENHANCEMENTS_SPEC.md)
- [VUX-SPEC-13: Competitive SOTA Gap-Closure & Ergonomic Parity Specification (`P0`–`P3`)](docs/specs/13_VUX_GAP_CLOSURE_AND_SOTA_PARITY_SPEC.md)
- [VUX-SPEC-12: Full Local + SaaS UI-Building Platform (`VUX-Studio`) Specification & P0–P7 Plan](docs/specs/12_VECTORUX_PLATFORM_LOCAL_SAAS_SPEC_AND_PLAN.md)
- [VUX-SPEC-11: Joint SOTA Standards & Semantic Multi-Domain Spec (`vux-semantic`, `vux-web`, `vux-viz3d`, `vux-present3d`)](docs/specs/11_JOINT_SOTA_STANDARDS_AND_SEMANTIC_SPEC.md)
- [VUX-SPEC-10: Practical UI Framework Ergonomics, Widgets & I/O Spec](docs/specs/10_PRACTICAL_UI_FRAMEWORK_ERGONOMICS_WIDGETS_IO_SPEC.md)
- [VUX-SPEC-09: v2.0 Production Re-Architecture & Verified GenUI Protocol](docs/specs/09_V2_PRODUCTION_REARCHITECTURE_AND_GENUI_SPEC.md)
- [VUX-SPEC-01..08 Normative Specs](docs/specs/)
- [Scientific Whitepaper](docs/whitepaper/VECTORUX_WHITEPAPER.md)
- [VS Code Extension (`extensions/vscode-vux-dsl`)](extensions/vscode-vux-dsl/README.md)
