# VectorUXFramework (`v0.2.0` — v2.0 Tiered Production Architecture)

[![GitHub Release](https://img.shields.io/github/v/release/Shadow-Software-Platform/vectorux-framework?color=0ea5e9&label=Release)](https://github.com/Shadow-Software-Platform/vectorux-framework/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/ci.yml?branch=main&label=CI)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/ci.yml)
[![CodeQL](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/codeql.yml?branch=main&label=CodeQL)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/codeql.yml)
[![Docs Portal](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/pages.yml?branch=main&label=Docs%20Portal)](https://shadow-software-platform.github.io/vectorux-framework/)
[![Release Pipeline](https://img.shields.io/github/actions/workflow/status/Shadow-Software-Platform/vectorux-framework/release.yml?label=Release%20Pipeline)](https://github.com/Shadow-Software-Platform/vectorux-framework/actions/workflows/release.yml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024%20%7C%20forbid%28unsafe__code%29-f97316.svg)](./Cargo.toml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-059669.svg)](./Cargo.toml)

**Author:** Raul Astudillo Markoch

**Deterministic `#![no_std]` Equation Kernel + Native Production UI Runtime (`winit`/`wgpu`/`vello_cpu`/`taffy`/`parley`/`accesskit`) + Verified 2026 GenUI Protocol (`A2UI v1.0`, `AG-UI`, `MCP Apps`) with Pre-Render Equation Verification Gate**

> **Visit the Pure-VectorUX Documentation Portal:**  
> **[https://shadow-software-platform.github.io/vectorux-framework/](https://shadow-software-platform.github.io/vectorux-framework/)**  
> 100% WebGL2 pure-vector portal (`0` HTML UI DOM, `0 B` Z-buffer, Lengyel/Slug GPU Bézier typography, 2DGS splat plates, live Atari 520STfm & Flipper Zero emulators, Interactive Training Course, Archify blueprints, and sealed scientific whitepaper).

> **The Vector Law:** *Every UI surface has a deterministic mathematical representation (exact layout geometry, perceptual OKLCH contrast, touch-target bounds, and accessibility semantics) that can be verified BEFORE a single pixel is committed to screen.*

---

## v2.0 Tiered Architecture (`VUX-SPEC-09`, ADR-19..22)

VectorUX v2.0 enforces a strict **3-tier boundary** (all workspace crates enforce `#![forbid(unsafe_code)]`):

| Tier | Crates | Dependencies | Role |
|---|---|---|---|
| **Tier 0 — Deterministic Kernel** | `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html`, `vux-dsl` | **Zero external runtime crates** (`#![no_std]` + `alloc` / `f64`) | Cross-ISA bit-exact math (`Q16`/`det_f64`), OKLCH/WCAG 2.1, SDFs, EWA 3DGS & 2DGS Gaussian splats (`Q16` + `det_f64`), BSP compression (`VUXB` v1.0 + `.vuxs`), 7 zero-Z display backends, reactive VUX-DSL v2 compiler/VM |
| **Tier 1 — Native Runtime & Codecs** | [`crates/vux-runtime`](crates/vux-runtime), [`crates/vux-splat`](crates/vux-splat) | `winit 0.30`, `wgpu 30`, `vello_cpu 0.4`, `taffy 0.16`, `parley 0.14`, `accesskit 0.25` (`vux-splat`: **0 external deps**) | Real CSS Flexbox & Grid, HarfRust/OpenType shaping, 4-pass `0 B` Z-buffer `wgpu 30` Gaussian Splat + UI compositor, clean-room `.ply`/`.spz` v1–v3/`KHR_gaussian_splatting` `.glb`/RFC 1951–1952 `gzip` codecs & 2DGS image fitter |
| **Tier 2 — Verified GenUI & DX** | [`crates/vux-genui`](crates/vux-genui), [`crates/vux-cli`](crates/vux-cli), [`extensions/vscode-vux-dsl`](extensions/vscode-vux-dsl) | `serde`, `serde_json`, `vux-runtime` | Google **A2UI v1.0** (`SplatView` + `INV-SPLAT-01..04`), CopilotKit **AG-UI** streaming + RFC 6902 JSON-Patch, **MCP Apps** (`ui://`) + Draft 2020-12 JSON Schema, **Pre-Render Equation Verification Gate**, `vux splat` CLI, zero-dep LSP 3.17 (`vux dsl lsp`) |
| **Target Shims** | `crates/vux-thumb-harness`, `crates/vux-wasm-shim` | `#![no_std]`, zero `unsafe {}` blocks | ARM Cortex-M0+ (`thumbv6m-none-eabi`) ELF audit; zero-import `wasm32-unknown-unknown` with reclaiming free-list allocator (`1,000` buttons, `0 B` frame leak) |
| **Experimental / Lab Targets** | `crates/vux-desktop`, `distro/`, `ue_editor/`, `flipper/`, `formal/` | Linux framebuffer / UE5 / Flipper / Lean 4 | Experimental showcase & hardware targets (security-hardened; not required for core desktop/GenUI production usage) |

---

## Quickstart & Peer-Reviewer Reproduction (Runs Out-of-the-Box with Cargo)

```powershell
# 1. Run full workspace test suite (cap parallel jobs on KAGE; relocate target off V: if needed)
$env:CARGO_BUILD_JOBS = "8"
cargo test --workspace --release

# 2. Gaussian Splat CLI benchmarks & 2DGS image fitting (clean-room, zero external codec crates)
cargo run --release -p vux-cli -- splat bench --splats 1024 --width 320 --height 240
cargo run --release -p vux-cli -- splat fit2d --synthetic --width 64 --height 64 --max-splats 1024 --iters 90 -o fit2d.vuxb

# 3. Launch native GPU examples (or pass --snapshot / --gpu-snapshot <file.png>)
cargo run -p vux-runtime --example counter_todo --release
cargo run -p vux-genui --example genui_agent_surface --release
cargo run -p vux-runtime --example live_dashboard_1000 --release

# 4. Regenerate & verify Gaussian Splat ADR receipts (ADR-13 & ADR-14) + full peer-review audit
cargo run --release -p vux-cli -- verify-adrs --out-dir proofs/adr --adr 13,14
python scripts/audit_workflows.py
python scripts/verify_gaussian_splats_peer_review.py
python docs/whitepaper/build_ieee_whitepaper.py --verify
cargo run --release -p vux-cli -- whitepaper verify
n1 whitepaper verify --json

# 5. Start the VUX-DSL Language Server (used by extensions/vscode-vux-dsl)
cargo run -p vux-cli --release -- dsl lsp

# 6. Run cross-ISA WASM bit-parity & 1,000-button zero-OOM stress test (Node.js)
node crates/vux-wasm-shim/verify_wasm32_parity.mjs
node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs
```

---

## Verified v2.0 & Gaussian Splat Empirical Proofs

| Verification Gate | Measured Outcome | Proof Artifact |
|---|---|---|
| **Gaussian Splat Kernel & 7 Backends (`ADR-13`)** | Tier 0 EWA/2DGS/`Q16` (`2.286 LSB <= 2.5`), Stiefel `VUXB` (`5.2e-16`), `.vuxs` 10k `170,393 B` (`12/12` KNN, `6.66×` vs linear), `7/7` display classes (`0 B` Z-buf), ARMv6-M core `25,896 B` / linked `q16_splat_summary` `11,440 B` Flash (`0` float/alloc) | [adr13_gaussian_splat_kernel.json](proofs/adr/adr13_gaussian_splat_kernel.json) |
| **Clean-Room Codecs, 2DGS & `wgpu 30` (`ADR-14`)** | Clean-room `.spz` v2 (`20.83×` vs `.ply` @ `1,024` noisy SH-3 splats), same-image `128×128` `2DGS` `19.81 dB` / `64,780 B` (`> 18.154 dB` BFOS, `20.85 dB` Bayes floor), `wgpu 30` RTX 4080 SUPER `66.19 dB` parity + `O(N)` 4-pass GPU LSD radix sort (`100k` splats / `16` fixed dispatches), 4-pass `0 B` Z-buf compositor, `4/4` `INV-SPLAT` | [adr14_gaussian_splat_runtime_codecs.json](proofs/adr/adr14_gaussian_splat_runtime_codecs.json) |
| **Tier 1 Multi-Script + GPU Runtime** | Real mixed-case Latin, RTL Arabic, Japanese, Color Emoji, Gaussian shadows, 0/N modal text bleed-through, Windows `wgpu` DX12/Vulkan hardware present | [runtime_multiscript_card.png](proofs/v2/runtime_multiscript_card.png), [example_counter_todo_gpu.png](proofs/v2/example_counter_todo_gpu.png) |
| **1,000-Widget Live CSS Grid** | `3,005` live nodes (1,000 cards + 1,000 OpenType labels + 1,000 progress bars): **`28.61 ms`** layout, **`16.27 ms`** SIMD render | [example_dashboard_1000.png](proofs/v2/example_dashboard_1000.png) |
| **Verified GenUI (A2UI + AG-UI + Gate)** | Streams partial SSE chunks + RFC 6902 JSON-Patch; rejects low-contrast / `14×14px` / overlapping / unsafe `SplatView` LLM UIs with machine-readable repair prompts and approves healed surfaces | [genui_a2ui_surface.png](proofs/v2/genui_a2ui_surface.png), [example_genui_agent.png](proofs/v2/example_genui_agent.png) |
| **Cross-ISA `wasm32` Parity & 1k Stress** | `100.0%` identical SHA-256 (`x86_64 -O0/-O3 == wasm32`), `0` WASM imports, `1,000` buttons across 20 frames with **`0 B`** memory leak | [wasm32_parity.json](proofs/cross_isa/wasm32_parity.json) |
| **Bare-Metal ARM Cortex-M0+ (`thumbv6m`)** | `q16_class1a_core` **`25,896 B`** Flash, **`1,040 B`** SRAM, `0` `__aeabi_d*`, `0` alloc | [thumbv6m_elf_audit.json](proofs/cross_isa/thumbv6m_elf_audit.json) |

---

## Specifications & Documentation

- [VUX-SPEC-09: v2.0 Production Re-Architecture & Verified GenUI Protocol](docs/specs/09_V2_PRODUCTION_REARCHITECTURE_AND_GENUI_SPEC.md)
- [VUX-SPEC-01..08 Normative Specs](docs/specs/)
- [Scientific Whitepaper](docs/whitepaper/VECTORUX_WHITEPAPER.md)
- [VS Code Extension (`extensions/vscode-vux-dsl`)](extensions/vscode-vux-dsl/README.md)
