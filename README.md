# VectorUXFramework (`v0.2.0` — v2.0 Tiered Production Architecture)

**Deterministic `#![no_std]` Equation Kernel + Native Production UI Runtime (`winit`/`wgpu`/`vello_cpu`/`taffy`/`parley`/`accesskit`) + Verified 2026 GenUI Protocol (`A2UI v1.0`, `AG-UI`, `MCP Apps`) with Pre-Render Equation Verification Gate**

> **The Vector Law:** *Every UI surface has a deterministic mathematical representation (exact layout geometry, perceptual OKLCH contrast, touch-target bounds, and accessibility semantics) that can be verified BEFORE a single pixel is committed to screen.*

---

## v2.0 Tiered Architecture (`VUX-SPEC-09`, ADR-19..22)

VectorUX v2.0 enforces a strict **3-tier boundary** (all workspace crates enforce `#![forbid(unsafe_code)]`):

| Tier | Crates | Dependencies | Role |
|---|---|---|---|
| **Tier 0 — Deterministic Kernel** | `vux-math`, `vux-font`, `vux-bsp`, `vux-render`, `vux-html`, `vux-dsl` | **Zero external runtime crates** (`#![no_std]` + `alloc` / `f64`) | Cross-ISA bit-exact math (`Q16`/`det_f64`), OKLCH/WCAG 2.1, SDFs, BSP compression (`VUXB` v1.0), 7 embedded/vector display backends, reactive VUX-DSL v2 compiler/runtime/VM |
| **Tier 1 — Native UI Runtime** | [`crates/vux-runtime`](crates/vux-runtime) | `winit 0.30`, `wgpu 30`, `vello_cpu 0.4`, `taffy 0.16`, `parley 0.14`, `accesskit 0.25` + `accesskit_winit 0.34` | Real CSS Flexbox & CSS Grid, HarfRust/OpenType multi-script shaping (Latin, RTL Arabic, CJK, Color Emoji, UAX #9/14), SIMD+MT vector rendering, native OS Accessibility (Windows UIA / macOS NSAccessibility / Linux AT-SPI2), live GPU presentation |
| **Tier 2 — Verified GenUI & DX** | [`crates/vux-genui`](crates/vux-genui), [`crates/vux-cli`](crates/vux-cli), [`extensions/vscode-vux-dsl`](extensions/vscode-vux-dsl) | `serde`, `serde_json`, `vux-runtime` | Google **A2UI v1.0**, CopilotKit **AG-UI** streaming + RFC 6902 JSON-Patch, **MCP Apps** (`ui://`) + Draft 2020-12 JSON Schema, **Pre-Render Equation Verification Gate** (blocks bad LLM UIs & emits self-healing repair JSON), zero-dep LSP 3.17 (`vux dsl lsp`), VS Code extension |
| **Target Shims** | `crates/vux-thumb-harness`, `crates/vux-wasm-shim` | `#![no_std]`, zero `unsafe {}` blocks | ARM Cortex-M0+ (`thumbv6m-none-eabi`) ELF audit; zero-import `wasm32-unknown-unknown` with reclaiming free-list allocator (`1,000` buttons, `0 B` frame leak) |
| **Experimental / Lab Targets** | `crates/vux-desktop`, `distro/`, `ue_editor/`, `flipper/`, `formal/` | Linux framebuffer / UE5 / Flipper / Lean 4 | Experimental showcase & hardware targets (security-hardened; not required for core desktop/GenUI production usage) |

---

## Quickstart (Runs Out-of-the-Box with Cargo)

```powershell
# 1. Run full workspace test suite (zero Python/Playwright prerequisite)
cargo test --workspace --release

# 2. Launch native GPU examples (or pass --snapshot / --gpu-snapshot <file.png>)
cargo run -p vux-runtime --example counter_todo --release
cargo run -p vux-genui --example genui_agent_surface --release
cargo run -p vux-runtime --example live_dashboard_1000 --release

# 3. Start the VUX-DSL Language Server (used by extensions/vscode-vux-dsl)
cargo run -p vux-cli --release -- dsl lsp

# 4. Run cross-ISA WASM bit-parity & 1,000-button zero-OOM stress test (Node.js)
node crates/vux-wasm-shim/verify_wasm32_parity.mjs
node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs
```

---

## Verified v2.0 Empirical Proofs

| Verification Gate | Measured Outcome | Proof Artifact |
|---|---|---|
| **Tier 1 Multi-Script + GPU Runtime** | Real mixed-case Latin, RTL Arabic, Japanese, Color Emoji, Gaussian shadows, 0/N modal text bleed-through, Windows `wgpu` DX12/Vulkan hardware present | [runtime_multiscript_card.png](proofs/v2/runtime_multiscript_card.png), [example_counter_todo_gpu.png](proofs/v2/example_counter_todo_gpu.png) |
| **1,000-Widget Live CSS Grid** | `3,005` live nodes (1,000 cards + 1,000 OpenType labels + 1,000 progress bars): **`28.61 ms`** layout, **`16.27 ms`** SIMD render | [example_dashboard_1000.png](proofs/v2/example_dashboard_1000.png) |
| **Verified GenUI (A2UI + AG-UI + Gate)** | Streams partial SSE chunks + RFC 6902 JSON-Patch; rejects low-contrast / `14×14px` / overlapping LLM UIs with machine-readable repair prompts and approves healed surfaces | [genui_a2ui_surface.png](proofs/v2/genui_a2ui_surface.png), [example_genui_agent.png](proofs/v2/example_genui_agent.png) |
| **Cross-ISA `wasm32` Parity & 1k Stress** | `100.0%` identical SHA-256 (`x86_64 -O0/-O3 == wasm32`), `0` WASM imports, `1,000` buttons across 20 frames with **`0 B`** memory leak | [wasm32_parity.json](proofs/cross_isa/wasm32_parity.json) |
| **Bare-Metal ARM Cortex-M0+ (`thumbv6m`)** | `q16_class1a_core` **`25,891 B`** Flash, **`1,040 B`** SRAM, `0` `__aeabi_d*`, `0` alloc | [thumbv6m_elf_audit.json](proofs/cross_isa/thumbv6m_elf_audit.json) |

---

## Specifications & Documentation

- [VUX-SPEC-09: v2.0 Production Re-Architecture & Verified GenUI Protocol](docs/specs/09_V2_PRODUCTION_REARCHITECTURE_AND_GENUI_SPEC.md)
- [VUX-SPEC-01..08 Normative Specs](docs/specs/)
- [Scientific Whitepaper](docs/whitepaper/VECTORUX_WHITEPAPER.md)
- [VS Code Extension (`extensions/vscode-vux-dsl`)](extensions/vscode-vux-dsl/README.md)
