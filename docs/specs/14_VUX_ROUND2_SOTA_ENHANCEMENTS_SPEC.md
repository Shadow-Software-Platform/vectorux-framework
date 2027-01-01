# VUX-SPEC-14: Round-2 Late-2026 SOTA Enhancements Specification (`P4`–`P8`)

**Document ID:** `VUX-SPEC-14`  
**Status:** Normative (BMAD Phase 1–4 Complete; Ready for Adversarial Review Gate)  
**Target Repository:** `Shadow-Software-Platform/vectorux-framework` (`v0.3.0`, pushed post-`VUX-SPEC-13` commit `3e73408ff834f9ddf6ddfc79e35a4b99c0e57fad`)  
**Number One Arbitration:** `seq #2867` (`APPROVE_WITH_CONDITIONS`, `0` conflicts; standing directives `DIR-01`–`DIR-07` and `G-03` enforced)  
**Author:** Raul Astudillo Markoch

---

## Section 0 — Architectural Baseline, Empirical Dependency Verification & Non-Negotiable Invariants

### 0.1 Verified Post-`VUX-SPEC-13` Baseline (`3e73408`)

`VUX (VectorUXFramework)` `v0.3.0` (`625/625` passing `--release` tests across `109` suites, `0` clippy warnings, `0` `unsafe` constructs) already ships and proves:
- **P0:** Opt-in budgeted (`<= 256` nodes) `0`-rendered-pixel browser DOM ARIA projection + live-region `textContent` + wired IME (`vux-a11y.js`, `vux-wasm-shim` TLV opcodes `0x0009` `TLV_IN_IME_COMMIT`, `0x000A` `TLV_IN_A11Y_ACTION`, `0x8005` `TLV_OUT_A11Y_TREE_JSON`, `0` WASM host imports).
- **P1:** Full portal SEO (`canonical`, `og:*`, JSON-LD, `sitemap.xml` `197` URLs, `robots.txt`, `<noscript>` `0` px) + `VUX (VectorUXFramework)` brand disambiguation + 5-keyword crates.io compliance.
- **P2:** Tier-1 `SpringStepperQ30` + `K-P-4` reduced motion, `36` animated stroke-trim icons, `SlideToConfirm` (`36` `UiNodeKind`), `0.0 px` RBAC `PermissionPolicy`, `Optimistic<T>` rollback, inline-editable/filterable/multi-select `Table`, `21`-component A2UI + Draft 2020-12 schema, `.agents/skills/vux-genui/`.
- **P3:** Affine-vs-geometry invalidation (`bench_10k_interactive`: `20,000` entities, `0` warm Taffy solves, `cpu_p95 = 5.000 ms`, `gpu_p95 = 0.542 ms`, `hit_p95 = 82.6 us`), warm `100k` GPU splats (`202.52 FPS` on RTX 4080 SUPER Vulkan), single-canvas browser WebGPU (`100k` WGSL splats on NVIDIA Ada Lovelace + forced WebGL2 fallback), and VAF-style 3-way-merge `vux dsl codegen`.

### 0.2 Empirical Host & Dependency Compatibility Matrix (Verified `2026-12-31`)

Every external crate version, API safety signature, and target boundary below was empirically verified against `Cargo.lock`, live crates.io API, local Cargo registry `wgpu-30.0.2` source, `rustc 1.98.1`, and `scripts/audit_workflows.py` **prior** to specification:

| Dependency / Tooling | Current Workspace (`Cargo.lock`) | Verified Target / Compatibility | Normative Constraint |
|---|---|---|---|
| **`wgpu`** | `30.0.2` (`vux-runtime`) | `30.0.2` (`wgpu::Device::create_pipeline_cache` is **`pub unsafe fn`** at `wgpu-30*/src/api/device.rs:726`!) | **NEVER call `create_pipeline_cache`** (`G-03` `#![forbid(unsafe_code)]`). Use 100% safe `SharedOffscreenGpu` pool + SHA-256 WGSL validation manifest cache (`R-14-02`). |
| **`vello_cpu` / `vello_gpu`** | `vello_cpu 0.4.0`, `vello_common 0.4.0`, `peniko 0.6.1`, `kurbo 0.13.1` | `vello_cpu 0.5.0` & **`vello_gpu 0.5.0`** both depend on `vello_common ^0.5.0` (`peniko ^0.6.1`) and `vello_gpu` depends on **`wgpu ^30.0.0`** (exact major match; `0` duplicate `wgpu` trees!). | Upgrade `vello_cpu 0.4 -> 0.5` + add opt-in `vello_gpu 0.5` (`features = ["wgpu", "blurred_rounded_rect"]`, `0 B` Z-buf) in Tier-1 `vux-runtime` only. |
| **`accesskit` / `accesskit_consumer`** | `accesskit 0.25.2`, `accesskit_winit 0.34.3` | **`accesskit_consumer 0.39.3`** depends strictly on `accesskit ^0.25.2` + `hashbrown ^0.17` (both already in `Cargo.lock`; `0` new transitive crates). | Use `accesskit_consumer 0.39` in Tier-1 `vux-runtime` ONLY; keep `vux-wasm-shim` (`DIR-02`) 100% zero-external-dep pure Rust. |
| **`arboard` & `parley/system` (Mobile Cross-Compile)** | `arboard 3.4.1` & `parley 0.14.0` (`features = ["system", "complex-scripts"]`) in `vux-runtime` | `arboard` is desktop-only; `parley/system` pulls `fontique` -> `yeslogic-fontconfig-sys` + `objc2-core-text` which can break host-only `aarch64-linux-android` / `aarch64-apple-ios` cross-checks. | Move `arboard` to `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` and move `parley/system` under a default desktop `system-fonts` feature in P7 (keeping `parley/complex-scripts` unconditional; `R-14-04`). |
| **`crates/vux-splat` (`DIR-02`)** | `0` external crates (`vux-math`, `vux-bsp` only; enforced by `audit_workflows.py` `ZERO_EXT_DEP_STD_CRATES`) | Clean-room pure-Rust RFC 8878 ZSTD decoder inside `crates/vux-splat/src/zstd_rfc8878.rs`. | **Zero third-party crates** and `#![forbid(unsafe_code)]` preserved in `vux-splat`. |
| **`crates/vux-render` (`DIR-02`/`DIR-03`)** | `#![no_std]`, `0` external crates, ARMv6-M `q16_class1a_core = 25,895 B` Flash (`<= 32,768 B`) | Pure `i32`/`Q16` scanline + fixed-array `DirtyRectTracker` (`0` float, `0` alloc). | Zero `__aeabi_d*`/`__aeabi_f*` symbols, zero `alloc` imports, `q16_class1a_core <= 32,768 B` Flash strictly preserved. |
| **Rust Toolchain & Targets** | `rustc 1.98.1`; installed: `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `wasm32-unknown-unknown`, `x86_64-pc-windows-msvc` | Install `aarch64-linux-android` & `aarch64-apple-ios` via `rustup target add` in P7; CI jobs use existing 40-char SHA-pinned `actions/checkout` & `dtolnay/rust-toolchain`. | All `.github/workflows/*.yml` MUST pass `python scripts/audit_workflows.py`. |

### 0.3 Standing Directives Preserved Across All Phases (`P4`–`P8`)

1. **`DIR-01` (Pure Analytical Vectors):** Zero raster PNG UI assets, zero OS bitmap font baking, zero `DIR01_BANNED_TOKENS` (`fillText`, `strokeText`, `measureText`, `drawImage`, `putImageData`, `<text`, `tailwindcss`) in studio/portal outputs.
2. **`DIR-02` & `G-03` (Zero-Dep Kernel & Zero `unsafe`):** All 6 `TIER0_KERNEL_CRATES` + `vux-splat` remain strictly zero-external-dep; EVERY workspace crate enforces `#![forbid(unsafe_code)]` with zero `unsafe` lexer tokens.
3. **`DIR-03` (Bare-Metal ARMv6-M Budget):** `thumbv6m_elf_audit.py` passes `15/15` (`q16_class1a_core <= 32,768 B` Flash, `0` soft-float, `0` alloc).
4. **`DIR-04` (Honest Empirical Receipts):** Every benchmark, codec, shader, and protocol claim produces a deterministic, reproducible JSON receipt in `proofs/` with zero mocked passes or fabricated numbers.
5. **`DIR-05` & `DIR-07` (Zero-DOM Single-Canvas Certified Mode + Explicit Compat Mode):** Certified default portal/studio routes maintain `domUiElementCount === 0`, `canvas_count === 1`, `depthBits === 0`, `stencilBits === 0`; any accessibility DOM projection uses `DIR-07` CompatMode (`CERT-0001`) with `renderedDomUiPixels === 0` (except explicit opt-in AT spatial bounds mode when activated by screen reader).
6. **`DIR-06` (Living Whitepaper & Number One Seal):** Re-seal in exact drift-free order (`n1 reconcile` -> `vux whitepaper sync` -> `n1 whitepaper sync` -> `n1 bridge push` -> `vux whitepaper verify` + `n1 whitepaper verify --json` + `n1 verify --local-only --json`).

---

## Section 1 — Phase `P4`: Spec-Compliant 2026 GenUI Interop (`A2UI v1.0`, `AG-UI 1.0`, `MCP Apps SEP-1865` & Progressive Streaming)

### 1.1 Exact File & API Specification

#### 1.1.1 Official Externally-Tagged Google A2UI v1.0 Wire Codec (`crates/vux-genui/src/a2ui.rs`, `crates/vux-genui/src/mcp_apps.rs`)

Current `A2uiMessage` uses internally-tagged `#[serde(tag = "type")]` inside `A2uiEnvelope { version, messages }`. Official late-2026 **Google A2UI v1.0** (`a2ui.org/specification/v1.0-a2ui/`, `v1_0/json/common_types.json`, MIME `application/a2ui+json`) uses externally-tagged per-message wire objects (`{"version":"1.0","createSurface":{...}}`) plus `@path`, `@call`, `@catalogId`, `@checks`, `@accessibility`, and `@index` primitives.

1. **Dual-Wire Codec (`crates/vux-genui/src/a2ui.rs`) — 100% Backwards-Compatible:**
   ```rust
   pub const A2UI_OFFICIAL_MIME: &str = "application/a2ui+json";
   pub const A2UI_LEGACY_VUX_MIME: &str = "application/vnd.vectorux.a2ui+json";

   /// Official A2UI v1.0 externally-tagged single wire message:
   /// `{"version":"1.0","createSurface":{...}}`, `{"version":"1.0","updateComponents":{...}}`, etc.
   #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct A2uiV1WireMessage {
       pub version: String, // MUST be "1.0"
       #[serde(flatten)]
       pub op: A2uiV1WireOp,
   }

   #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub enum A2uiV1WireOp {
       CreateSurface {
           surface_id: String,
           #[serde(rename = "@catalogId", alias = "catalogId", default = "default_catalog_id")]
           catalog_id: String,
           root_id: String,
           #[serde(default)]
           theme: A2uiTheme,
       },
       UpdateComponents {
           surface_id: String,
           components: Vec<A2uiComponent>,
       },
       UpdateDataModel {
           surface_id: String,
           #[serde(default)]
           path: String,
           value: Value,
       },
       DeleteSurface {
           surface_id: String,
       },
       CallRendererFunction {
           surface_id: String,
           call_id: String,
           function: String,
           #[serde(default)]
           args: Value,
       },
       CallAgentFunction {
           surface_id: String,
           call_id: String,
           function: String,
           #[serde(default)]
           args: Value,
       },
   }

   /// Parses EITHER official externally-tagged A2UI v1.0 wire JSON (single object or array/JSONL)
   /// OR legacy internally-tagged `A2uiEnvelope` into canonical `Vec<A2uiMessage>`.
   pub fn parse_a2ui_wire_or_envelope(raw: &str) -> Result<Vec<A2uiMessage>, A2uiError>;
   /// Serializes a canonical `A2uiMessage` into official externally-tagged A2UI v1.0 wire JSON.
   pub fn to_a2ui_v1_wire(msg: &A2uiMessage) -> A2uiV1WireMessage;
   ```
2. **Official A2UI v1.0 Binding & Semantic Primitives (`crates/vux-genui/src/a2ui.rs`):**
   - Extend `A2uiTextValue` to parse official `{"@path": "/metrics/cpu"}` (alongside legacy `{"path": "/metrics/cpu"}`), `{"@call": {"function": "formatNumber"|"upper"|"lower"|"concat"|"coalesce", "args": [...]}}` (deterministic pure-Rust allowlisted built-in evaluators — zero arbitrary code execution, bounded recursion `<= 8`), and `{"@index": true}` (template list index).
   - Add optional backward-compatible fields on `A2uiComponent`:
     - `#[serde(rename = "@checks", default)] pub checks: Vec<A2uiCheckRule>` (`Required`, `MinLength(usize)`, `MaxLength(usize)`, `Range { min: f64, max: f64 }`, `NonEmpty`, evaluated deterministically against `data_model` before gate commit!).
     - `#[serde(rename = "@accessibility", default)] pub accessibility: Option<A2uiAccessibilityOverride>` (`label`, `description`, `live`: `off|polite|assertive`, `role_hint`, mapped directly onto `UiNode.a11y` and verified by `GenUiVerificationGate`).
     - `#[serde(rename = "@catalogId", default)] pub catalog_id: Option<String>` (must match surface's declared catalog or standard `vectorux.standard.v1` / `a2ui.standard.v1`; unknown catalog IDs rejected deterministically!).
   - Add `A2aCapabilityHandshake` (`supported_versions: ["1.0"]`, `supported_mime_types: ["application/a2ui+json", "application/vnd.vectorux.a2ui+json"]`, `catalog_ids`, `pre_render_equation_gate: true`).
3. **Update `export_a2ui_json_schema()` & `McpAppUiCapabilities` (`crates/vux-genui/src/mcp_apps.rs`):**
   - Advertise BOTH `"application/a2ui+json"` and `"application/vnd.vectorux.a2ui+json"` in `McpAppUiCapabilities::default()`.
   - Any new optional fields added to `McpAppUiCapabilities` (or `McpAppUiResource` / `McpToolUiMeta`) MUST carry `#[serde(default)]` to preserve 100% backwards compatibility with existing `vux-genui` and `vux-studio-core` serialization tests.
   - Export `export_a2ui_v1_wire_json_schema() -> Value` matching official externally-tagged A2UI v1.0 wire messages alongside `export_a2ui_json_schema()`.

#### 1.1.2 CopilotKit AG-UI 1.0 Full Event & HITL Interrupt/Resume Protocol (`crates/vux-genui/src/agui.rs`)

Extend `enum AguiEvent` and `AguiStreamSession` (strictly backwards-compatible; preserving `M3` lesson `lesson-01M9DR7W7J71V5K9ZHJR7S94DN` encapsulation & stale-surface isolation):
1. **New/Extended `AguiEvent` Variants:**
   - `RunFinished { thread_id: String, run_id: String, #[serde(default)] outcome: Option<AguiRunOutcome>, #[serde(default)] interrupt: Option<AguiInterruptPayload>, #[serde(default)] result: Option<Value> }` where `AguiRunOutcome` is `Success | Interrupt | Cancelled` and `AguiInterruptPayload { interrupt_id: String, reason: String, payload: Value, required_action: Option<String> }`.
   - `StepStarted { step_name: String }` and `StepFinished { step_name: String }`.
   - `ToolCallResult { message_id: String, tool_call_id: String, content: String, #[serde(default)] role: Option<String> }` (bounded to `MAX_TOOL_RESULT_BYTES = 65_536`).
   - `ActivitySnapshot { message_id: String, activity_type: String, content: Value, #[serde(default)] replace: bool }` and `ActivityDelta { message_id: String, activity_type: String, patch: Vec<JsonPatchOp> }`.
   - `ReasoningStart { message_id: String }`, `ReasoningMessageContent { message_id: String, delta: String }`, `ReasoningEnd { message_id: String }`.
   - `MessagesSnapshot { messages: Vec<AguiChatMessage> }` (bounded `<= 1_024` messages).
2. **HITL Interrupt -> Resume State Machine (`AguiStreamSession`):**
   - When `RUN_FINISHED` arrives with `outcome == Some(AguiRunOutcome::Interrupt)` (and `interrupt: Some(p)`), session transitions to `AguiRunState::Interrupted(p)` and emits a deterministic `AguiResumeRequest` contract (`resume_run(&mut self, interrupt_id: &str, response: Value) -> Result<AguiResumeEnvelope, AguiError>`), refusing mismatched `interrupt_id` or double-resume.
   - Maintain bounded `activities: BTreeMap<String, Value>`, `reasoning_traces: BTreeMap<String, String>`, `active_steps: Vec<String>`, `tool_results: BTreeMap<String, String>`, and `messages: Vec<AguiChatMessage>` inside `AguiStreamSession` with strict `MAX_JSON_VALUE_BYTES` & `MAX_JSON_VALUE_NODES` caps.

#### 1.1.3 Live MCP Apps (`SEP-1865`) JSON-RPC Guest/Host Bridge (`crates/vux-genui/src/mcp_apps.rs`, `crates/vux-studio-core/src/genui_inspector.rs`)

Add deterministic, transport-agnostic JSON-RPC 2.0 `McpAppsBridge` (`#![forbid(unsafe_code)]`, zero network sockets — consumes/emits JSON-RPC `Value` frames ready for `PostMessageTransport`, stdio, or WS):
1. **Protocol Methods & Notifications Implemented:**
   - `ui/initialize` -> returns `McpUiInitializeResult { protocol_version: "2026-01-26", host_capabilities, display_modes: ["inline", "fullscreen", "pip"], theme_tokens, pre_render_equation_gate: true }`.
   - `ui/notifications/tool-input` (full tool input binding to A2UI data model).
   - `ui/notifications/tool-input-partial` (progressive partial-argument streaming into data model + re-gating without crashing on incomplete JSON!).
   - `ui/notifications/tool-result` (authoritative tool output merge).
   - `ui/size-changed` (viewport resize invalidating prior `VerifiedSurfaceReceipt` and re-running `GenUiVerificationGate` at new `(w, h)`!).
   - `ui/update-model-context` (guest UI pushes user selection/edit context back to host LLM).
   - **App-Provided Tools (`ui/tools/list`, `ui/tools/call`):** Guest VUX surface automatically exposes deterministic semantic introspection tools (`vux.surface.inspect_tree`, `vux.surface.audit_equations`, `vux.surface.query_a11y`, `vux.surface.invoke_action`) so host LLMs inspect mathematical layout/a11y state directly!
   - **Display Modes & View State Persistence:** `McpDisplayMode::{Inline, Fullscreen, Pip}` and `McpViewStateSnapshot { surface_id, revision, display_mode, scroll_offsets, data_model_sha256, state_json }` with deterministic round-trip save/restore.
   - **CSP Security Bounds:** `McpSandboxCsp { connect_domains: Vec<String>, resource_domains: Vec<String> }` defaulting to empty allowlists (zero external network fetches unless explicitly allowlisted; blocks `javascript:`, `data:`, non-HTTPS origins).
   - **Backwards Compatibility:** Any new fields added to `McpAppUiCapabilities`, `McpToolUiMeta`, or `McpAppUiResource` MUST carry `#[serde(default)]` so existing `vux-genui` and `vux-studio-core` JSON round-trip and snapshot tests remain 100% green.

#### 1.1.4 Token-Level Progressive GenUI Streaming (`crates/vux-genui/src/streaming.rs`)

New module `crates/vux-genui/src/streaming.rs` (`#![forbid(unsafe_code)]`, zero new crates):
1. **`SpecStreamDecoder` (Vercel `json-render` / Hashbrown Skillet pattern):**
   - Feeds arbitrary UTF-8 byte/token chunks (`push_chunk(&mut self, chunk: &str) -> Result<Vec<SpecStreamPatch>, A2uiError>`).
   - Supports JSONL RFC 6902 patch lines (`{"op":"add","path":"/components/...","value":...}`) AND incremental partial-string completion (`auto_close_partial_json`) so partially streamed text/cards render safely mid-generation while passing `GenUiVerificationGate` at every emitted checkpoint!
2. **`CompactVuxGenUiCodec` (Thesys OpenUI Lang pattern backed by VUX-DSL):**
   - Token-compact line-oriented wire syntax lowering directly to `A2uiMessage`s (e.g., `surface main root=r`, `col r gap=12 pad=16`, `text t1 "Status" -> r`, `btn b1 "Deploy" action=deploy -> r`), achieving `>= 45%` token/byte reduction vs equivalent JSON A2UI payloads while lowering through the **exact same `GenUiVerificationGate`**!

### 1.2 Gherkin Acceptance Criteria (P4)

```gherkin
Feature: P4 Spec-Compliant 2026 GenUI Interop (A2UI v1.0, AG-UI 1.0, MCP Apps SEP-1865, Streaming)

  Scenario: Official externally-tagged A2UI v1.0 wire messages with @path, @call, @checks, @accessibility pass Pre-Render Gate
    Given an externally-tagged A2UI v1.0 payload {"version":"1.0","createSurface":{...}} using @catalogId, @path, @call, @checks, and @accessibility
    When parse_a2ui_wire_or_envelope and GenUiVerificationGate::verify_and_seal execute
    Then it lowers cleanly to VerifiedUiSurface with evaluated @call text, validated @checks, and AccessKit live/description overrides
    And unknown @catalogId or failing @checks rule is deterministically rejected pre-render

  Scenario: AG-UI 1.0 HITL interrupt -> resume and extended lifecycle events execute transactionally
    Given an AguiStreamSession receiving STEP_STARTED, REASONING_*, ACTIVITY_SNAPSHOT, ACTIVITY_DELTA, TOOL_CALL_RESULT, and RUN_FINISHED(outcome=interrupt)
    Then session state enters AguiRunState::Interrupted with preserved activity and reasoning state
    When resume_run is called with mismatched interrupt_id
    Then it fails cleanly without mutating state
    When resume_run is called with the matching interrupt_id and approval payload
    Then a valid AguiResumeEnvelope is emitted and state transitions to Active

  Scenario: MCP Apps SEP-1865 JSON-RPC bridge handles ui/initialize, tool-input-partial, size-changed & App-Provided Tools
    Given an McpAppsBridge bound to a verified A2UI surface
    When ui/initialize, ui/notifications/tool-input-partial, ui/size-changed, and ui/tools/call("vux.surface.audit_equations") are dispatched
    Then each JSON-RPC response conforms to SEP-1865, resize re-verifies the surface at the new viewport, and disallowed CSP origins are rejected

  Scenario: SpecStream & CompactVuxGenUiCodec stream progressively and slash payload size
    Given a multi-widget surface encoded in CompactVuxGenUiCodec and fed in 7-byte UTF-8 chunks via SpecStreamDecoder
    Then CompactVuxGenUiCodec byte length is <= 55% of equivalent canonical JSON A2UI
    And incremental partial chunks produce valid gated intermediate snapshots without panicking on split UTF-8 or incomplete JSON
```

### 1.3 P4 Verification Commands & Receipt
- `cargo test -p vux-genui -p vux-studio-core --release`
- **Receipt:** `proofs/v2/p4_genui_2026_interop.json`

---

## Section 2 — Phase `P5`: Tier-1 GPU Vector/Text Leap (`vello_gpu 0.5`, Public-Domain WGSL Slug, Analytical Vector Feathering & Safe GPU Pool Cache)

### 2.1 Exact File & API Specification

#### 2.1.1 Upgrade `vello_cpu 0.4 -> 0.5` + Opt-In `vello_gpu 0.5` Sparse Strips (`crates/vux-runtime/Cargo.toml`, `crates/vux-runtime/src/renderer.rs`, `crates/vux-runtime/src/gpu_vector.rs`)

1. **`crates/vux-runtime/Cargo.toml`:**
   - Add Ring-0 dependency `vux-font = { version = "0.3.0", path = "../vux-font", features = ["std"] }` (acyclic Tier-0 leaf crate, `0` external crates, default features include `font-tier1-full` + `font-mode2`) so `crates/vux-runtime/src/slug_wgsl.rs` consumes `vux-font` Mode 2 quadratic Bézier contours directly.
   - Upgrade `vello_cpu = { version = "0.5.0", features = ["std", "png", "text", "u8_pipeline", "multithreading"] }`.
   - Add optional `vello_gpu = { version = "0.5.0", default-features = false, features = ["std", "wgpu", "blurred_rounded_rect"], optional = true }` under feature `gpu-sparse-strips = ["dep:vello_gpu", "dep:wgpu"]` (included in `native-window`).
   - Verified zero duplicate `wgpu`/`peniko` versions (`vello_gpu 0.5.0` -> `wgpu ^30.0.0`, `vello_common ^0.5.0` -> `peniko ^0.6.1`).
2. **`crates/vux-runtime/src/gpu_vector.rs` (`VelloGpuSparseStripsBackend`):**
   - Renders `UiTree` + `ComputedLayout` directly into a GPU `wgpu::Texture` (`Rgba8Unorm`, **`depth_stencil: None`, `z_buffer_bytes == 0`**) via `vello_gpu 0.5`'s Sparse Strips renderer — eliminating the CPU pixel-buffer rasterization + full-frame `queue.write_texture` RGBA upload bottleneck at 4K (`3840×2160`).
   - Retains `VelloVectorRenderer` (`vello_cpu 0.5`) as deterministic CPU oracle & fallback; verifies GPU-vs-CPU parity PSNR (`>= 38 dB` on 2D UI scenes) and `RenderMode::Wireframe` support (`DIR-05`).
   - Benchmarks 4K (`3840×2160`) 60-frame warm UI throughput (`p95 < 4.0 ms` on RTX 4080 SUPER, `z_buffer_bytes == 0`).

#### 2.1.2 Public-Domain Eric Lengyel Slug WGSL Renderer (`crates/vux-runtime/src/slug_wgsl.rs` + `docs/portal/vux/vux-webgpu-probe.js`)

Implements Eric Lengyel's **Slug** analytical GPU quadratic Bézier algorithm (U.S. Patent 10,373,352 disclaimed to the public domain via USPTO Form SB/43 `2026-03-17`; shaders dual-licensed `MIT OR Apache-2.0` with explicit credit in header):
1. **Curve & Band Packer (`pack_slug_glyph_buffers`):**
   - Consumes analytical quadratic Bézier contours directly from `vux-font` Mode 2 (and `kurbo::BezPath` quadratic conversion) — **zero raster font bitmaps/atlases (`DIR-01`)**.
   - Packs shared-endpoint control points into `Rgba16Float` curve texture/storage buffer and builds horizontal + vertical `Rg16Uint` band lists sorted in **descending max-coord order** with `1/1024 em` band-overlap epsilon for early-exit ray termination.
2. **Pure WGSL Shaders (`SLUG_WGSL`):**
   - **Vertex shader:** Computes inverse-Jacobian **dynamic vertex dilation** so glyphs at grazing 3D perspective angles or sub-pixel scales NEVER clip at quad edges!
   - **Fragment shader:** Evaluates exact quadratic winding roots across horizontal & vertical bands (`fwidth` anti-aliasing, `depth_stencil: None`, `0 B` Z-buffer).
3. **Dual Target Parity:**
   - **Native `wgpu 30` (`crates/vux-runtime/src/slug_wgsl.rs`):** `SlugWgpuRenderer::render_offscreen(...)` verified against CPU analytical SDF oracle (`PSNR >= 40 dB` across 12 px, 24 px, 72 px, and 45°-tilted 3D perspective text!).
   - **Browser WebGPU (`docs/portal/vux/vux-webgpu-probe.js`):** Renders an analytical WGSL Slug HUD overlay banner on the single `#vux-canvas` alongside the `100,000` WGSL splats (`canvas_count === 1`, `depthBits === 0`, `0` raster textures, `0` DOM elements)!

#### 2.1.3 Analytical GPU Vector Feathering (`crates/vux-runtime/src/vector_feather.rs`)

Implements Rive-style **analytical path-level edge feathering** (`VectorFeatherSpec { feather_px: f32, spread_px: f32, inner: bool, color: [f32; 4] }`):
- Computes closed-form `0.5 * (1.0 + erf(signed_dist / (feather_sigma * sqrt(2))))` (via rational Abramowitz-Stegun `erf` approximation in WGSL & `det_f64` CPU oracle, max error `< 1.5e-7`) for analytical rounded rects, circles, superellipses, and quadratic Bézier contours in a **single fragment pass** — zero multi-pass pixel Gaussian blur intermediate textures, `0 B` hardware Z-buffer!
- Wired onto `PaintSpec` (`#[serde(default)] pub feather_px: f32`) and exposed in `VelloVectorRenderer` + native `wgpu 30` WGSL pass.

#### 2.1.4 Safe `#![forbid(unsafe_code)]` Persistent GPU Pool & WGSL Validation Manifest Cache (`crates/vux-runtime/src/gpu_cache.rs`)

Per empirical audit (`§0.2`), `wgpu::Device::create_pipeline_cache` is `pub unsafe fn` in `wgpu 30.0.2` and forbidden under `G-03`. Instead, `crates/vux-runtime/src/gpu_cache.rs` provides a **100% safe** two-layer cold-start accelerator:
1. **`SharedOffscreenGpu` (`OnceLock<Mutex<...>>`):** Reuses initialized `wgpu::Device`, `wgpu::Queue`, `WgpuAdapterInfo`, and compiled `SplatGpuCompositor` pipelines across invocations within a process/daemon/benchmark session — slashing repeated `100k` splat init from `781.12 ms` to **`< 5.0 ms`** (`> 99%` reduction!).
2. **`ShaderManifestCache` (Disk-Persisted SHA-256 Registry):** Persists adapter fingerprint + WGSL module SHA-256 hashes + validated binding layout metadata (`target/vux_gpu_cache/manifest.json` or user cache dir) to skip redundant CPU shader pre-validation and record deterministic cold-vs-warm init telemetry honestly.

### 2.2 Gherkin Acceptance Criteria (P5)

```gherkin
Feature: P5 Tier-1 GPU Vector/Text Leap (vello_gpu 0.5, WGSL Slug, Vector Feathering, Safe GPU Pool)

  Scenario: vello_gpu 0.5 Sparse Strips renders 4K UI with 0 B Z-buffer under 4.0 ms p95
    Given a 3840x2160 dense UI rendered via VelloGpuSparseStripsBackend
    When 60 warm frames execute on RTX 4080 SUPER
    Then z_buffer_bytes == 0, warm p95 < 4.0 ms, and GPU-vs-CPU parity PSNR >= 38 dB

  Scenario: Public-domain Lengyel Slug WGSL renders analytical text on native wgpu 30 and browser WebGPU
    Given analytical quadratic Bezier glyphs packed into RGBA16F curves + RG16U early-exit bands
    When SlugWgpuRenderer renders at 12px, 48px, and 45-deg perspective tilt
    Then dynamic inverse-Jacobian vertex dilation prevents edge clipping, z_buffer_bytes == 0, and non-blank analytical parity passes
    And /splats/?gpu=webgpu renders both 100k WGSL splats and WGSL Slug HUD on the single #vux-canvas (canvas=1, depth=0, 0 errors)

  Scenario: Analytical GPU Vector Feathering matches closed-form erf oracle without blur textures
    Given rounded rect and Bezier contour shapes with feather_px in {0.0, 4.0, 16.0}
    When VectorFeatherPass executes in WGSL and CPU det_f64 oracle
    Then max pixel channel delta <= 2/255, blur intermediate textures == 0, and z_buffer_bytes == 0

  Scenario: Safe SharedOffscreenGpu pool slashes repeated 100k splat init latency with 0 unsafe
    Given two consecutive SplatGpuCompositor offscreen benchmark sessions using SharedOffscreenGpu
    Then second session init_ms < 10.0 ms (vs ~781 ms cold) and grep confirms 0 unsafe tokens crate-wide
```

### 2.3 P5 Verification Commands & Receipts
- `cargo test -p vux-runtime --test p5_gpu_vector_slug_feather_verification --release`
- `cargo run --release -p vux-runtime --example bench_4k_vello_gpu -- -o proofs/perf/p5_gpu_vector_slug_feather.json`
- `python scripts/build_docs_site.py --doc-dir target/doc --out _site` + `python scripts/verify_docs_site.py --site _site --webgpu-receipt proofs/perf/browser_webgpu_probe_e2e.json` + remove `_site/`
- **Receipts:** `proofs/perf/p5_gpu_vector_slug_feather.json`, updated `proofs/perf/browser_webgpu_probe_e2e.json`.

---

## Section 3 — Phase `P6`: Next-Gen 3DGS/2DGS Engine (`.spz` v4 ZSTD, Hierarchical LOD Splat Trees, Analytic 3D Ray-Picking, Multi-Cloud & 4DGS)

### 3.1 Exact File & API Specification

#### 3.1.1 Clean-Room Zero-Dep Pure-Rust RFC 8878 ZSTD Decoder + `.spz` v4 Codec (`crates/vux-splat/src/zstd_rfc8878.rs`, `crates/vux-splat/src/spz.rs`)

Preserves `DIR-02` (**0 external crates** in `crates/vux-splat`, `#![forbid(unsafe_code)]`):
1. **`crates/vux-splat/src/zstd_rfc8878.rs`:**
   - Full clean-room RFC 8878 decoder supporting:
     - Standard ZSTD frames (`magic = 0xFD2FB528`), single-segment & windowed `Window_Size` (capped strictly by `max_output_bytes` / `DecodeBudget` to defeat zip/zstd bombs!).
     - **Skippable frames (`0x184D2A50..=0x184D2A5F`, explicitly exposing `0x184D2A53` extension payload hooks for SPZ v4 metadata!)**.
     - All 3 block types: `Raw_Block`, `RLE_Block`, and `Compressed_Block` (Raw/RLE/Huffman/Treeless literals + Predefined/RLE/FSE/Repeat sequence decoding tables + LZ77 match copy with repeat offsets `[1, 4, 8]`).
     - Clean-room **XXH64** content checksum verification when `Content_Checksum_Flag == 1`.
     - Companion clean-room **RFC 8878 ZSTD encoder** (valid Raw/RLE/LZ77+FSE ZSTD frames) so `write_spz_v4` produces real standard `.spz` v4 streams verifiable by external `zstd` tools (e.g., Python `zstandard` / system `zstd` if present, AND self-verified byte-for-byte!).
2. **`crates/vux-splat/src/spz.rs` (`.spz` v4 Multi-Stream + `SPZ_ADOBE_coordinate_system`):**
   - Upgrades `parse_spz` to decode **`.spz` v4** (32-byte plaintext header + `N` independent ZSTD frames for positions, alphas, colors, scales, rotations, SH + skippable `0x184D2A53` extension frames!) while keeping v1–v3 gzip 100% backwards-compatible.
   - Implements **`SPZ_ADOBE_coordinate_system`** (all 16 named coordinate frames: `LDB`, `RDB`, `LUB`, `RUB`, `LDF`, `RDF`, `LUF`, `RUF`, plus Z-up variants) with exact **Wigner D-matrix SH rotation** (`L=1, 2, 3` real spherical harmonic transformation matrices in `det_f64`) converting any frame losslessly to canonical VectorUX `RUB`!
   - Adds `write_spz_v4(cloud: &SplatCloud, coord: SpzCoordinateSystem) -> Result<Vec<u8>, SplatCodecError>`.

#### 3.1.2 Hierarchical LOD Splat Tree & Fixed-Budget Progressive Streaming (`crates/vux-splat/src/lod.rs`)

New zero-dep module `crates/vux-splat/src/lod.rs`:
- Builds an octree/BVH **Hierarchical LOD Splat Tree (`SplatLodTree`)** with deterministic spatial clustering & covariance-preserving parent splat merging (`mu_parent`, `Sigma_parent = weighted_cov + outer_diff`, opacity union `1 - prod(1 - a_i)`).
- Serializes/deserializes deterministic **`lod-meta.json` + chunked `.vuxs` / SOG-compatible leaf/interior chunks** (`SplatLodManifest`, `encode_lod_bundle`, `decode_lod_chunk`).
- Implements **`select_lod_cut(tree, camera, budget_splats)`** guaranteeing strictly `selected_splats <= budget_splats` (e.g., `<= 250,000` active splats from a `1,000,000+`-splat scene) via screen-space projected solid-angle error priority queue, enabling instant time-to-first-frame progressive refinement.

#### 3.1.3 Analytic 3D Ray-Ellipsoid Picking (`crates/vux-splat/src/picking.rs`)

New zero-dep module `crates/vux-splat/src/picking.rs`:
- Builds a compact SAH/midpoint AABB BVH over `3σ` Gaussian bounding ellipsoids.
- `pick_splat_ray(bvh, splats, ray_origin, ray_dir, k_sigma, min_opacity) -> Option<SplatPickHit>`:
  - Transforms ray into each candidate splat's local rotated/scaled ellipsoid frame (`det_f64`), solves exact quadratic `a t^2 + b t + c = 0`, evaluates peak Gaussian density along the ray chord (`exp(-0.5 * d_min^2)`), and returns front-most hit (`splat_index`, `cluster_id`, `t_hit`, `world_pos`, `peak_alpha`).
  - Exposes `pick_splats_in_frustum` for marquee/box selection.

#### 3.1.4 Multi-Cloud Unified Radix Sorting & 4DGS Delta-Frame Playback (`crates/vux-runtime/src/splat_gpu.rs`)

- **Multi-Cloud Scene (`SplatCloudInstance`):** Accepts `Vec<SplatCloudInstance>` (each with independent world `Transform3D` + visibility + `cloud_id`), rebases all instances in `det_f64` relative to `camera.eye`, packs into a single unified GPU storage buffer, and executes the existing `16`-dispatch `O(N)` LSD GPU radix sort across ALL instances simultaneously (`0 B` hardware Z-buffer — exact inter-cloud alpha blending with zero popping!).
- **4DGS Delta-Frame Playback (`Splat4dSequence`, `SplatDeltaFrame`):** Deterministic keyframe + quantized delta-frame track (`d_pos`, `d_rot`, `d_scale`, `d_opacity` per active splat index, interpolated via `ClockPort` / `VirtualClock` time `t_s`, obeying `K-P-4` `MotionProfile::Still` freeze-at-t0!).

### 3.2 Gherkin Acceptance Criteria (P6)

```gherkin
Feature: P6 Next-Gen 3DGS/2DGS (SPZ v4 ZSTD, LOD Splat Trees, 3D Ray-Picking, Multi-Cloud & 4DGS)

  Scenario: Clean-room RFC 8878 ZSTD decoder parses SPZ v4 multi-stream + Wigner D-matrix SH rotation
    Given a SplatCloud with SH degree 3 serialized via write_spz_v4 in RDF and Z-up coordinate systems
    When parse_spz decodes the ZSTD multi-stream with skippable 0x184D2A53 extension frame
    Then round-trip positions, scales, rotations, and Wigner-rotated SH colors match within quantization tolerances
    And a crafted ZSTD bomb exceeding DecodeBudget::max_alloc_bytes is rejected deterministically with 0 OOM panic
    And crates/vux-splat Cargo.toml still has 0 external dependencies

  Scenario: Hierarchical LOD Splat Tree enforces fixed splat budget on 1,000,000-splat scene
    Given a 1,000,000-splat deterministic cloud built into SplatLodTree with budget_splats = 100,000
    When select_lod_cut executes across 5 camera zoom distances
    Then selected_splats <= 100,000 on every pose and warm wgpu 30 throughput stays >= 120 FPS with z_buffer_bytes == 0

  Scenario: Analytic 3D ray-ellipsoid picking, multi-cloud unified sort & 4DGS playback pass deterministically
    Given two overlapping rotated SplatCloudInstances and a 4DGS delta sequence
    When pick_splat_ray casts through the front ellipsoid and SplatGpuCompositor renders multi-cloud + 4DGS frames
    Then pick_splat_ray returns the exact front splat index with sub-millimeter world_pos accuracy
    And multi-cloud unified sort uses 16 fixed radix dispatches, z_buffer_bytes == 0, and MotionProfile::Still freezes 4DGS at t=0
```

### 3.3 P6 Verification Commands & Receipt
- `cargo test -p vux-splat -p vux-runtime --release`
- `cargo run --release -p vux-cli -- splat bench --splats 100000 --width 640 --height 480 --warm-frames 60 -o proofs/perf/splat_100k_warm_throughput.json`
- **Receipt:** `proofs/perf/p6_splat_v4_lod_picking_4dgs.json`

---

## Section 4 — Phase `P7`: Native Android & iOS Mobile Runtime + Browser Web A11y v2 (`TreeDelta` & Zero-URL-Flag Lazy Discovery)

### 4.1 Exact File & API Specification

#### 4.1.1 Native Android & iOS Mobile Runtime Support (`crates/vux-runtime/Cargo.toml`, `crates/vux-runtime/src/mobile.rs`, `crates/vux-cli/src/build_cmd.rs`, `.github/workflows/ci.yml`)

1. **Cross-Compilation Dependency Hygiene (`crates/vux-runtime/Cargo.toml`):**
   - Move `arboard` strictly under `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]`.
   - Split `parley/system` under a default desktop feature `system-fonts = ["parley/system"]` (included in `default = ["native-window", "system-fonts"]`, while keeping `parley = { version = "0.14.0", default-features = false, features = ["std", "complex-scripts"] }` unconditional) so `fontique` -> `yeslogic-fontconfig-sys` / `objc2-core-text` never blocks host-only `--no-default-features` mobile cross-compilation on `aarch64-linux-android` or `aarch64-apple-ios`.
   - Add feature `mobile-runtime` enabling `crates/vux-runtime/src/mobile.rs` (also compiled unconditionally as pure-Rust state/layout/gesture/safe-area core so headless tests run on x86_64 Windows/Linux!).
   - Gate `NativeClipboard` (`arboard`) to desktop targets and provide `MobileClipboardBridge` implementing `ClipboardPort` on Android/iOS.
2. **Mobile Runtime Core (`crates/vux-runtime/src/mobile.rs`):**
   - `SafeAreaInsets { top: f32, right: f32, bottom: f32, left: f32 }` (notches, Dynamic Island, Android gesture bar) applied to root viewport container padding without breaking layout determinism.
   - `SoftKeyboardState { visible: bool, height_px: f32, focused_input_id: Option<UiNodeId> }` with automatic scroll-into-view calculation ensuring the active `Input`/`Textarea` stays strictly above the soft keyboard rect!
   - `TouchGestureRecognizer` (deterministic finite-state machine over `TouchPhase::{Started, Moved, Ended, Cancelled}`): emits `TouchGesture::{Tap, DoubleTap, LongPress, Pan { dx, dy }, Pinch { scale, center }}` + kinetic scroll momentum routed through `MotionController` (`K-P-4` aware!).
   - `MobileLifecycleEvent::{Resumed, Suspended, LowMemory, InsetsChanged(SafeAreaInsets), KeyboardChanged(SoftKeyboardState), BackPressed}` wired into `VuxApp` / `MountedApp`.
3. **CLI Packaging & Cross-Compile Tooling (`crates/vux-cli/src/build_cmd.rs` + `main.rs`):**
   - Add `vux build --platform <android|ios> --app <app.vuxdsl|dir> --out-dir <dir> [--bundle-id <id>] [--check] [--json]`:
     - Emits complete deterministic mobile scaffold (`AndroidManifest.xml`, `build.gradle.kts`, `Cargo.toml` `cdylib` Android glue for `android`; `Info.plist`, `Project.yml`/Xcode Swift bridge, staticlib `Cargo.toml` for `ios`), validated via `vux-studio-core::sanitize` (`R-09` identifier/XML escaping, zero traversal).
   - Install `aarch64-linux-android` & `aarch64-apple-ios` via `rustup target add` locally and add a SHA-pinned CI job `cross-isa-mobile-check` in `.github/workflows/ci.yml` running:
     - `cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-linux-android`
     - `cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-apple-ios`

#### 4.1.2 Browser Web A11y v2 (`crates/vux-runtime/src/a11y_delta.rs`, `crates/vux-wasm-shim/src/workbench_abi.rs`, `docs/portal/vux/vux-a11y.js`, `docs/portal/vux/vux-portal.js`)

Closes ALL 4 remaining canvas web accessibility gaps identified in Round-2 SOTA (`#61`/`#62`):
1. **Rust `accesskit_consumer 0.39` `TreeDelta` Differ (`crates/vux-runtime/src/a11y_delta.rs`):**
   - Consumes `accesskit::TreeUpdate` streams via `accesskit_consumer::Tree` (using `accesskit_consumer = "0.39.3"` matching `accesskit 0.25.2`) and emits compact `A11yTreeDelta { added, updated, removed, focus_id, live_announcement }` packets including virtualized `Table` metadata (`row_count`, `col_count`, `pos_in_set`, `set_size`) and `autocomplete` hints (`email`, `username`, `current-password`, `name`, `organization`, `search`)!
2. **Zero-Import WASM32 Outbound `TLV_OUT_A11Y_DELTA_JSON: u16 = 0x8006` (`crates/vux-wasm-shim/src/workbench_abi.rs`):**
   - Extends the existing outbound TLV namespace (`0x8001..0x8005`, alongside `0x8005` `TLV_OUT_A11Y_TREE_JSON` and inbound `0x0009` `TLV_IN_IME_COMMIT` / `0x000A` `TLV_IN_A11Y_ACTION`) with `pub const TLV_OUT_A11Y_DELTA_JSON: u16 = 0x8006`.
   - Emits incremental add/update/remove deltas with spatial bounds `(x, y, w, h)` and `aria-rowcount`/`aria-posinset`/`aria-setsize` fields in pure `#![no_std]` Rust (`0` WASM host imports, `0` `unsafe {}`).
3. **Zero-URL-Flag Lazy Discovery & Spatial Bounds (`docs/portal/vux/vux-a11y.js`):**
   - **Lazy Discovery Trigger (Flutter Web / `egui-web-accesskit` pattern):**
     - Certified default page keeps `domUiElementCount === 0` (`DIR-05`).
     - Supports **keyboard/AT activation without `?compat=1`**: pressing `Alt+Shift+A` OR receiving a screen-reader activation event on the single `#vux-canvas` (whose `aria-label` is `"VectorUX Pure-Vector Canvas — press Alt+Shift+A to enable screen reader accessibility"`) dynamically promotes the session to `CompatMode` (`CERT-0001`) on demand! (`?compat=1` / `?a11y=1` continue to activate immediately at boot.)
   - **Opt-In Spatial AT Bounds (`?a11y_bounds=1` or VoiceOver/TalkBack touch activation inside CompatMode):** Positions projected transparent (`opacity: 0`, `pointer-events: none` except AT click/focus) elements at exact logical `(x, y, w, h)` coordinates with `O(1)` scroll/zoom transform sync so mobile Touch-to-Explore and screen magnifiers track widgets accurately while Certified default remains strictly `0` DOM nodes / `0` rendered pixels!
   - **Virtual Table & Autofill Projection:** Projects `role="grid"` / `aria-rowcount` / `aria-colcount` / `aria-rowindex` / `aria-posinset` / `aria-setsize` for virtualized `10,000`-row `Table`s (staying strictly `<= 256` mounted DOM nodes!) plus `<input autocomplete="...">` for password managers & browser autofill.

### 4.2 Gherkin Acceptance Criteria (P7)

```gherkin
Feature: P7 Native Android/iOS Mobile Runtime & Browser Web A11y v2

  Scenario: Core & Tier-1 crates cross-compile cleanly to aarch64-linux-android and aarch64-apple-ios
    Given rustup targets aarch64-linux-android and aarch64-apple-ios are installed
    When cargo check runs across vux-math..vux-runtime --no-default-features for both mobile targets
    Then both exit 0 with 0 errors and 0 unsafe constructs
    And vux build --platform android|ios generates sanitized AndroidManifest.xml / Info.plist scaffolds

  Scenario: Mobile SafeAreaInsets, SoftKeyboard auto-scroll & TouchGestureRecognizer execute deterministically
    Given a mobile viewport (390x844) with Dynamic Island top inset 59px and soft keyboard height 300px
    When an Input near y=650 receives focus and TouchGestureRecognizer processes Tap, LongPress, Pan, and Pinch sequences
    Then root padding respects SafeAreaInsets, the focused Input auto-scrolls clear of the 300px keyboard, and all 4 gestures fire deterministically

  Scenario: Browser Web A11y v2 activates lazily via keyboard/AT without ?compat=1 and projects virtual table ARIA
    Given a portal page loaded in Certified default mode (domUiElementCount === 0, no ?compat=1)
    When Alt+Shift+A activates lazy accessibility projection
    Then CompatMode (CERT-0001) activates dynamically with <= 256 nodes, 0 visible pixels, live TreeDelta updates, and virtual table aria-rowcount="10000" + autocomplete attributes
```

### 4.3 P7 Verification Commands & Receipts
- `cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-linux-android`
- `cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-apple-ios`
- `cargo test -p vux-runtime --test p7_mobile_and_a11y_delta_verification --release`
- `cargo test -p vux-cli --test p7_mobile_build_cli --release`
- `python scripts/build_docs_site.py --doc-dir target/doc --out _site` + `python scripts/verify_docs_site.py --site _site` + remove `_site/`
- **Receipts:** `proofs/mobile/p7_mobile_cross_compile_and_runtime.json`, `proofs/a11y/browser_a11y_v2_e2e.json`.

---

## Section 5 — Phase `P8`: Tier-0 MCU RGB565 Scanline & Dirty-Rect Streaming, Live VUX-DSL Hot-Reload, Fine-Grained `Memo`/`Store`, Hierarchical `Action`s & `BoundsTree`

### 5.1 Exact File & API Specification

#### 5.1.1 Tier-0 `#![no_std]` MCU Scanline Streaming & Dirty-Rect Partial Flush (`crates/vux-render/src/scanline.rs`, `crates/vux-render/src/dirty_rect.rs`)

Strictly `#![no_std]`, zero `alloc`, zero floating-point (`i32` / `Q16` only), zero external deps (`DIR-02`/`DIR-03`):
1. **`crates/vux-render/src/scanline.rs` (`Rgb565ScanlineRenderer`):**
   - Renders analytical `Q16` primitives one horizontal scanline at a time into a caller-owned `[u16; W]` buffer (**`W × 2 B` SRAM**: `640 B` for a `320×240` color SPI LCD instead of `153,600 B` full framebuffer — **`240×` SRAM reduction!**).
   - Exposes zero-dep trait `pub trait ScanlineFlushSink { fn flush_scanline(&mut self, y: u16, x_start: u16, rgb565_pixels: &[u16]) -> Result<(), VuxError>; }` compatible with `embedded-hal` SPI/DMA adapters without pulling `embedded-hal` into Ring-0 `vux-render`.
   - `render_band_rgb565_q16(primitives, width, height, clip_rect, line_buf, sink)` supports full frame or dirty-rect clipped band streaming.
2. **`crates/vux-render/src/dirty_rect.rs` (`DirtyRectTracker<const MAX_RECTS: usize>`):**
   - Fixed-capacity stack-allocated (`0` heap alloc) dirty-region tracker diffing consecutive `Q16` primitive slices (`id`, `aabb`, `style_hash`) and coalescing overlapping rectangles into `<= MAX_RECTS` disjoint flush tiles (default `MAX_RECTS = 16`).
   - Verified on `thumbv6m-none-eabi` (`audit_thumbv6m_elf.py` `15/15` PASS, `q16_class1a_core <= 32,768 B`, `0` `__aeabi_d*`/`__aeabi_f*`, `0` alloc).

#### 5.1.2 Live Zero-Recompile VUX-DSL Hot-Reload (`crates/vux-runtime/src/hot_reload.rs`)

- **`DslHotReloadSession`:** Watches or accepts live `.vuxdsl` source updates (`reload_source(&mut self, new_source: &str) -> HotReloadOutcome`) in `< 16 ms` without recompiling Rust:
  - Recompiles via `vux_dsl::compile_dsl`, maps to `UiTree::from_dsl_world`, and merges cleanly into the live `UiTree` via `reconcile_trees` (preserving focus, scroll offsets, text cursor/undo, and `AppState`!).
  - **Last-Known-Good Rollback:** If `new_source` has syntax/compile errors, keeps the live `UiTree` untouched and returns `HotReloadOutcome::DiagnosticsHeld { diagnostics }` with zero crash or flicker!
  - Wired into `vux run <app.vuxdsl> --watch` (`crates/vux-cli/src/run_cmd.rs`) polling file mtime/SHA-256 deterministically.

#### 5.1.3 Fine-Grained Reactive `Memo<T>` / `Store<T>` Subtree Invalidation (`crates/vux-runtime/src/reactive.rs`)

- Builds on existing `Signal<T>` (`crates/vux-runtime/src/app.rs`) with explicit dependency tracking:
  - `ReactiveGraph` + `SignalId` + `Memo<T>`: `Memo::new(deps, compute_fn)` caches computed output and **re-evaluates ONLY when one of its declared `Signal` dependency versions changes** (zero redundant recomputation on unrelated signal writes!).
  - `Store<T>` with keyed field subscriptions (`FieldSignal<K, V>`) + `SubtreeMemoCache` keyed by `(UiNodeId, dep_version_hash)` so single-node text/value edits invalidate ONLY the dirty subtree in `TaffyLayoutEngine` rather than walking unrelated branches!

#### 5.1.4 Typed Hierarchical Focus-Bubbling `Action` Dispatch (`crates/vux-runtime/src/keymap.rs`, `crates/vux-runtime/src/scene.rs`)

- Extends `keymap.rs` (GPUI-inspired, `#![forbid(unsafe_code)]`) with:
  - `pub trait UiAction: Send + Sync + 'static { fn action_id(&self) -> &'static str; }` + `ActionRegistry` + `ActionBinding { chord: KeyChord, context: String, action_id: String }`.
  - **`UiTree::dispatch_action_bubble(focused_id, chord, bindings) -> Option<ActionDispatchResult>`:** Walks the focus ancestor chain from `focused_id -> parent -> ... -> root`, checking node-scoped `context` tags (`UiNode::action_contexts: Vec<String>`) and bubbling until a handler consumes the action (`Propagation::Stop`) or reaches root!

#### 5.1.5 `BoundsTree` R-Tree 2D Draw-Call Batcher (`crates/vux-runtime/src/bounds_tree.rs`)

- Deterministic 2D R-tree / spatial ordering structure (`BoundsTree`) grouping non-overlapping sibling draw primitives (fills, borders, text runs, icons) into **minimum painter-order batches** while strictly preserving exact overlap order for any intersecting bounding boxes (`0` visual regressions, `0 B` Z-buffer, verified against brute-force pairwise overlap oracle!).
- Reports batch reduction ratio (`raw_draws -> merged_batches`) in `proofs/v2/p8_mcu_scanline_hotreload_reactive_actions.json`.

### 5.2 Gherkin Acceptance Criteria (P8)

```gherkin
Feature: P8 MCU RGB565 Scanline/Dirty-Rect, Live DSL Hot-Reload, Memo/Store, Hierarchical Actions & BoundsTree

  Scenario: Tier-0 RGB565 scanline renderer & DirtyRectTracker run in <= 640 B line SRAM with 0 float/alloc
    Given a 320x240 Q16 scene with 1 moved primitive
    When DirtyRectTracker diffs frames and Rgb565ScanlineRenderer flushes the dirty band
    Then peak line buffer SRAM == 640 B (240x smaller than 153,600 B full frame) and flushed pixels < 15% of viewport
    And thumbv6m_elf_audit.py passes 15/15 with q16_class1a_core <= 32,768 B Flash and 0 soft-float/alloc symbols

  Scenario: Live zero-recompile VUX-DSL hot-reload updates running tree in < 16 ms and holds last-good on error
    Given a running DslHotReloadSession with scroll_y = 120.0 and active focus
    When a valid v2 .vuxdsl edit is applied
    Then reload_source succeeds in < 16 ms preserving scroll_y and focus
    When a broken v3 .vuxdsl with syntax errors is applied
    Then the live v2 UiTree remains intact and DiagnosticsHeld returns exact error diagnostics

  Scenario: Memo/Store, hierarchical focus-bubbling Action dispatch & BoundsTree batching pass deterministically
    Given a Memo<T> subscribed to Signal A and an unrelated Signal B
    When Signal B mutates 50 times
    Then Memo<T> recompute_count delta == 0; mutating Signal A increments recompute_count by exactly 1
    When a KeyChord is dispatched on a focused leaf inside nested action contexts
    Then dispatch_action_bubble resolves the innermost matching context and stops on Propagation::Stop
    And BoundsTree merges non-overlapping draws into fewer batches with 0 order inversions vs pairwise overlap oracle
```

### 5.3 P8 Verification Commands & Receipt
- `cargo test -p vux-render -p vux-runtime -p vux-cli --release`
- `python crates/vux-thumb-harness/audit_thumbv6m_elf.py`
- **Receipt:** `proofs/v2/p8_mcu_scanline_hotreload_reactive_actions.json`

---

## Section 6 — Master Sequential Execution Order, Verification & Drift-Free Sealing Protocol

Phases `P4` -> `P5` -> `P6` -> `P7` -> `P8` execute strictly sequentially; each phase MUST pass its dedicated tests, `cargo clippy --workspace --all-targets -- -D warnings`, `python scripts/audit_workflows.py`, and independent `@verifier` review before starting the next phase.

### Final Full Sealing Gate (Exact Drift-Free Order Verified in `VUX-SPEC-13` `#54`/`#55`)

```powershell
$env:CARGO_BUILD_JOBS = "8"
# 1. Code, Clippy, Workspace Tests & Cross-ISA Audits
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
python scripts/audit_workflows.py
node crates/vux-wasm-shim/verify_wasm32_parity.mjs
node crates/vux-wasm-shim/verify_wasm32_stress_1000.mjs
python crates/vux-thumb-harness/audit_thumbv6m_elf.py
cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-linux-android
cargo check -p vux-math -p vux-font -p vux-bsp -p vux-render -p vux-dsl -p vux-splat -p vux-semantic -p vux-runtime --no-default-features --target aarch64-apple-ios

# 2. Studio & Portal Playwright E2E (delete _site/ immediately after!)
python studio/verify_unified_workbench_e2e.py
python studio/verify_dsl_ide_e2e.py
python scripts/build_docs_site.py --doc-dir target/doc --out _site
python scripts/verify_docs_site.py --site _site --receipt proofs/portal/seo_and_brand_audit.json --webgpu-receipt proofs/perf/browser_webgpu_probe_e2e.json
Remove-Item -Recurse -Force _site

# 3. Exact Drift-Free Living Whitepaper & Number One Seal Order
#    (NEVER run `n1 reconcile` AFTER `n1 whitepaper sync`, or fs.modified bumps seq & drifts SOR_GOVERNANCE!)
n1 reconcile
cargo run --release -p vux-cli -- whitepaper sync
n1 whitepaper sync
n1 bridge push
cargo run --release -p vux-cli -- whitepaper verify
n1 whitepaper verify --json
n1 verify --local-only --json
```

---

## Section 7 — Adversarial Red-Team Risk Matrix

| Risk ID | Failure Mode | Grounded Mitigation Enforced by This Spec |
|---|---|---|
| **R-14-01** | Upgrading `vello_cpu 0.4 -> 0.5` + adding `vello_gpu 0.5` causes duplicate `wgpu` or `peniko` versions / compile errors | Empirically verified on crates.io `2026-12-31`: `vello_gpu 0.5.0` -> `wgpu ^30.0.0`, `vello_common ^0.5.0` -> `peniko ^0.6.1`, matching `Cargo.lock` (`wgpu 30.0.2`, `peniko 0.6.1`) with zero duplicate trees. |
| **R-14-02** | Calling `wgpu::Device::create_pipeline_cache` breaks `G-03` `#![forbid(unsafe_code)]` | Empirically confirmed `create_pipeline_cache` is `pub unsafe fn` in `wgpu 30.0.2`; P5 strictly forbids calling it and uses 100% safe `SharedOffscreenGpu` pool + SHA-256 `ShaderManifestCache`. |
| **R-14-03** | Adding third-party `zstd`/`ruzstd` crate to `crates/vux-splat` violates `DIR-02` & fails `scripts/audit_workflows.py` | P6 mandates a clean-room zero-dep `#![forbid(unsafe_code)]` RFC 8878 ZSTD decoder inside `crates/vux-splat/src/zstd_rfc8878.rs` with strict `DecodeBudget` bomb limits. |
| **R-14-04** | `arboard` desktop clipboard or `parley/system` (`fontique` -> `yeslogic-fontconfig-sys` / `objc2-core-text`) breaks host-only `aarch64-linux-android` & `aarch64-apple-ios` cross-checks | P7 moves `arboard` under `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` with `MobileClipboardBridge`, and moves `parley/system` into a default desktop `system-fonts` feature (keeping `parley/complex-scripts` unconditional under `--no-default-features`). |
| **R-14-05** | Adding `vux-render` scanline/dirty-rect code inflates `thumbv6m` `q16_class1a_core` Flash `> 32,768 B` or pulls soft-float | P8 uses pure `i32`/`Q16` arithmetic, fixed stack arrays (`const MAX_RECTS`), zero `alloc`, zero `f32`/`f64`, and gates on `audit_thumbv6m_elf.py` `15/15` PASS. |
| **R-14-06** | Supporting official externally-tagged A2UI v1.0 wire format breaks existing internally-tagged `vux-genui` tests | P4 implements `parse_a2ui_wire_or_envelope` accepting BOTH official externally-tagged A2UI v1.0 AND legacy `A2uiEnvelope` with zero regressions to existing `625` tests. |
| **R-14-07** | SpecStream / `@call` evaluation enables arbitrary code execution or unbounded JSON recursion DoS | `@call` uses a strict allowlist of 5 pure string/number formatters (`recursion <= 8`); `SpecStreamDecoder` enforces `MAX_JSON_VALUE_DEPTH = 64` & `MAX_JSON_VALUE_BYTES = 4 MiB`. |
| **R-14-08** | Lazy Web A11y v2 discovery button injects visible DOM elements into Certified default portal routes (`DIR-05` violation) | Certified default mounts `0` extra DOM nodes (`domUiElementCount === 0`); lazy activation triggers via `Alt+Shift+A` / AT activation on `#vux-canvas` itself, keeping Certified mode 100% pure single-canvas. |
| **R-14-09** | Unpinned GitHub Actions in new mobile CI job fail `scripts/audit_workflows.py` | Any new job in `.github/workflows/ci.yml` reuses exact 40-char SHA-pinned `actions/checkout` (`persist-credentials: false`) and `dtolnay/rust-toolchain`, verified by `audit_workflows.py`. |
| **R-14-10** | Running `n1 reconcile` after `n1 whitepaper sync` drifts `SOR_GOVERNANCE` watermark | Section 6 enforces exact ordering (`n1 reconcile` -> `vux whitepaper sync` -> `n1 whitepaper sync` -> `n1 bridge push` -> verify both whitepapers). |
