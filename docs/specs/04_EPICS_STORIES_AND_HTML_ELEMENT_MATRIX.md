# VectorUXFramework — BMAD Phase 4: Epics, Atomic Stories (Gherkin) & Complete 138-Spec HTML-to-VectorUX Equation Matrix

**Document ID:** `VUX-SPEC-04`  
**Document Status:** BMAD Phase 4 Finalized Deliverable (Post-Red-Team Remediated — All 8 Defects `DEF-P4-01` – `DEF-P4-08` Resolved & Programmatically Verified)  
**Authoring Party:** BMAD Core Architecture & Domain Analysis Party (PM, BA, Systems Architect, UX/UI Lead, Computational Geometry SME)  
**Upstream Finalized Normative Specifications:**
- `VUX-SPEC-01`: `docs/specs/01_DOMAIN_ANALYSIS_AND_SOTA.md` (Phase 1 Finalized, `14/14` empirical verification gates PASS)
- `VUX-SPEC-02`: `docs/specs/02_PRD.md` (Phase 2 Finalized, `12/12` red-team defects `DEF-P2-01`–`DEF-P2-12` resolved)
- `VUX-SPEC-03`: `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md` (Phase 3 Finalized, `DEF-P3-01`–`DEF-P3-08` + synchronized Wave 2 IR addendum `DEF-P4-04`/`DEF-P4-08` frozen)
- **Normative HTML Inventory Fixture:** `docs/specs/whatwg_html_elements.json` (`2026-11-27`, SHA-256 `165b6ad2422223da32d6f302a4c9f1d1f96e572fa0ab14212c69c99119c0f7e5`: 116 elements + 22 `<input>` type states = **138 HTML specs**, plus 7 normative 2025/2026 interactive APIs, 26 SVG 2.0 Core elements, and 28 MathML Core elements = **199 total normative specifications**)

**Governance & Cross-Spec Reconciliation Invariants:**
1. **1-to-1 Acyclic Wave Mapping & Disjoint File Ownership:** Every Epic (`E1`–`E8`) and every Atomic Story (`41` stories total: `E1-S1`..`E8-S3`, including `E6-S0` target-shim bootstrap) maps cleanly onto an acyclic Phase 5 wave DAG (`Wave 0` $\to$ `Wave 1` $\to$ `Wave 2` $\to$ `Wave 3` $\to$ `Wave 4A` $\to$ `Wave 4B`) with 100% file ownership coverage (including root + 8 member `Cargo.toml`s, `vux-thumb-harness`, `vux-wasm-shim`, and pre-stubbed module routers) and zero parallel write races.
2. **Zero-Theatrics Executable Gherkin:** Every story contains concrete quantitative thresholds, deterministic PRNG seeds (`seed = 20261127`), real target audits (`x86_64-pc-windows-msvc`, linked `thumbv6m-none-eabi` via `rust-lld` + `link.x`, `wasm32-unknown-unknown` `cdylib` in Node.js v24.16.0, headless Chromium/Edge WebGL2 via Playwright), AND explicit falsifiable negative/boundary control scenarios.
3. **Cross-Spec Reconciliation (`VUX-SPEC-01`/`02` $\leftrightarrow$ `VUX-SPEC-03` §1.2):**
   - *HTML Module Partition:* Phase 1/2 logical domains (`W1`=12+`is=""`, `W2`=41, `W3`=31+`contenteditable`, `W4`=18+22 `<input>`+`popover`/`commandfor`/`switch`/`draggable`, `W5`=14+`HTMLMediaElement`) map bijectively into the 5 balanced Rust submodules of `VUX-SPEC-03` §3.4.2: `w1_document_meta.rs` (12 + `is=""`), `w2_sections_text.rs` (62 + `contenteditable`), `w3_tables_media_embed.rs` (22 + `HTMLMediaElement`), `w4_forms_inputs.rs` (15 + 22 `<input>` + `switch`), and `w5_interactive_foreign.rs` (5 + 26 SVG + 28 MathML + `popover`/`commandfor`/`draggable`) — summing identically to **116 + 22 = 138 HTML specs** (`0` omissions, `0` duplicates).
   - *CLI & `VUXB` Supersessions:* Adopts canonical `02_PRD.md` FR-10 CLI grammar verbatim (`vux compile`, `vux render`, `vux bsp encode|decode|query|project`, `vux vectorize`, `vux verify` + ergonomic aliases) and finalized `VUX-SPEC-03` §4.2 fixed 64-byte `VUXB` v1.0 header superseding the draft 32-byte header.
4. **Canonical `VuxElementKind` Discriminator (`VUX-SPEC-03` §3.4.1):** Frozen in `vux-html::scene_ir` uniting `Html(HtmlTag)` (116), `Input(InputType)` (22), `Svg(SvgCoreTag)` (26), and `Math(MathCoreTag)` (28).

---

## 0. Phase 4 Red-Team Remediation Ledger (`DEF-P4-01` – `DEF-P4-08`)

| Defect ID | Severity | Resolution Frozen in Finalized `VUX-SPEC-04` (and Synchronized `VUX-SPEC-03`) |
|---|---|---|
| **DEF-P4-01** | `CRITICAL` | Re-anchored strictly to finalized `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md` (zero draft SAD references): fixed `MathCoreTag::Msubsup`; removed normal-destroying subnormal flush (`det_f64` preserves IEEE-754 down to `5e-324` + Dekker `pow_f64` + half-angle `acos_f64` + 1152-bit Payne-Hanek); enforced `feature="f64"` zero-float Class 1A isolation (`RenderInputQ16`, `NoStdBackend::render_q16`, `OwnedRenderInputQ16`, `VuxDiagnosticQ16`, `RenderBspSliceQ30`, `check_nyquist_legibility_px(u16, u16)`); added `E6-S0` owning `vux-thumb-harness` (linked via `rust-lld` + `-Tcrates/vux-thumb-harness/link.x` + `--gc-sections`) & `vux-wasm-shim` (`cdylib`); verified pure-Rust RFC 8949/8746 CBOR via RFC Appendix A byte vectors + self-contained stdlib Python verifier & `codec_io.rs` + real host C `zlib`/`lz4`/`brotli` (zero third-party Python CBOR package); restored `bsp decode`/`bsp project`, `png_encoder.rs`, `DecodeBudget`, `Option<PointQueryHit>`, `bw==0/32/64`, `ChildControl`, flat SoA `GlyphRunSpan`, `clear_rect -> Result`, `<= 24 KB` modular Class 1A / `<= 32 KB` full Tier-1 Mode 1 ROM, and `deterministic_payload_sha256`. |
| **DEF-P4-02** | `CRITICAL` | Remediated all 5 matrix physics/math defects: (1) thin 3D UI slabs/pills (`<input type="search">`, `<code>`, `<mark>`, buttons, panels) use exact `ExtrudedRoundedRect` ($f_{\text{extrude}}(f_{\text{rbox},2\text{D}}, p_z; h_z, r_b)$ with $r_{xy} \le \min(b_x, b_y), r_b \le \min(h_z, r_{xy})$); (2) `<dfn>`/`<abbr>` use $\min_k f_{\text{sphere}}$ (never $\sum_k$) and all scalar SDF unions use CSG $\min(f_1, f_2)$; (3) unified global right-handed **`+Y UP`** coordinate polarity across §3.0, `<br>` ($y_{\text{pen}} \leftarrow y_{\text{pen}} - \Delta y_{\text{line}}$), `<sub>`/`<sup>`/`<msub>`/`<msup>`, and dynamic `<rt>` anchor (`base_aabb.max_y + 0.12s`); (4) mandated $\zeta \ge 1.0$ or non-negative clamps (`max(0, .)`, `max(1e-4, .)`) on all radii/scales/heights + bounded periodic oscillator / `settle_ticks = u32::MAX` cyclic guard on indeterminate `<progress>`; (5) added explicit `0/0` guards on `f_cap`, `<linearGradient>`, `<radialGradient>`, `rem_euclid` + $W_t, H_t > 0$ on `<pattern>`, and exact `Superellipse3D`/`sdf_superquadric_f64` ($\varepsilon=1$) on `<ellipse>`. |
| **DEF-P4-03** | `CRITICAL` | Eliminated Wave 3A/3B race & Wave 4 retroactive ledger mutation: added `E6-S0` (`vux-thumb-harness`, `vux-wasm-shim`, pre-stubbed `vux-cli/src/verify/mod.rs`), workspace `Cargo.toml` + pre-stubbed `w1..w5` ownership in `E1-S1`/`E4-S1`, full `E3`/`E4`/`E5-S1..S5`/`E6-S5` upstream deps on `E7`, and moved `E6-S6` (final fuzz + static Rust/JS banlist + single final immutable `proofs/junit.xml` & `proofs/ledger_manifest.json` seal) to **Wave 4B** strictly after `E7-S3` and `E8-S3`. |
| **DEF-P4-04** | `CRITICAL` | Synchronized finalized `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md` §3.1.4/§3.4.1/§3.5.1 freezing `VuxElementKind`, `GradientStop`, `ContourSeg2D`, `PaintStyle` (`Solid`/`LinearGradient`/`RadialGradient`/`Pattern`), `clip_id`/`mask_id` on `MaterialStyle`, `ExtrudedRoundedRect` & `ClosedContour2D` on `PrimitiveGeom`, and transport slices on `SceneIr` & `RenderInput<'a>`. |
| **DEF-P4-05** | `HIGH` | Replaced every tautological/vacuous Gherkin clause across all 14 flagged stories (`E2-S2`, `E3-S5`, `E4-S4..S8`, `E5-S5`, `E6-S1`, `E6-S6`, `E7-S1..S3`, `E8-S1..S3`) with explicit negative controls, boundary error checks, injected-violation exit-2 audits, multi-cluster visual/bbox verification, non-empty SVG path validation, and `>= 40`-claim whitepaper binding + mutation exit-2 proof. |
| **DEF-P4-06** | `HIGH` | Split `E5-S1` (and synchronized `VUX-SPEC-03` §3.5.1) into (a) degenerate/semantic-only (`0x0`, `1x1`, `10000x1`, `1x10000` $\to$ empty optical payload, zero div-by-zero) AND (b) admissible extreme aspect ratios (**`10000x2`** and **`2x10000`** $\to$ full optical render with exact `checked_mul` byte counts). |
| **DEF-P4-07** | `HIGH` | Upgraded `audit_138_matrix.py` to audit directly against finalized `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md` and `docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md`, asserting `199/199` bijection, `VuxElementKind` + `PaintStyle` + `ExtrudedRoundedRect` + `ClosedContour2D` + `VuxImageAsset` existence, `0` stale tokens, disjoint parallel file ownership, and structured Gherkin with negative controls across all 41 stories. |
| **DEF-P4-08** | `MEDIUM` | Froze `VuxImagePolygon`, `VuxImageAsset` (`.vux-img`), `VuxVideoKeyframe`, and `VuxVideoAsset` (`.vux-vid`) in `VUX-SPEC-03` §3.4.1 (`scene_ir.rs`), pinned exact 2D UV formulas + degenerate `poly` (`< 3` vertices / odd coords) guard on `<area>`, and added Playwright `getBoundingClientRect()` hidden-input zero-intrusion assertion in `E7-S3`. |

---

## 1. Phase 5 Acyclic Parallel Execution Wave Plan & Epic Summary

### 1.1 Strictly Acyclic Wave Execution Topology (Zero Parallel Write Races)

```mermaid
flowchart LR
    W0["Wave 0: E1 Workspace Cargo.tomls + vux-math (no_std, zero-f64 Class 1A)"]
    W1A["Wave 1A: E2 vux-font (u16 BMP Mode 1 / Mode 2)"]
    W1B["Wave 1B: E3 vux-bsp (Q30 Tier 2 / VUXB v1.0 / Stiefel)"]
    W2A0["Wave 2A-Core: E4-S1..S3 (Shared Core + pre-stubbed w1..w5)"]
    W2A1["Wave 2A-Par: E4-S4..S8 (w1 || w2 || w3 || w4 || w5)"]
    W2B["Wave 2B: E5 vux-render (7 Backends, 0 B Z-buffer)"]
    W30["Wave 3A-0: E6-S0 (vux-thumb-harness + vux-wasm-shim + verify/mod.rs)"]
    W31["Wave 3A-1: E6-S1..S2 (vux-cli + V-01..14 + html138 + Cross-ISA)"]
    W32["Wave 3A-2: E6-S3 || E6-S4 || E6-S5 (ADR-01..08 + Playwright)"]
    W4A1["Wave 4A-1: E7-S1..S3 (Studio Prototype + Visual Gate + Playwright)"]
    W4A2["Wave 4A-2: E8-S1..S3 (Whitepaper + Native SVG Figs + Bindings)"]
    W4B["Wave 4B: E6-S6 (300k Fuzz + Rust/JS Banlist + Final Ledger Seal)"]

    W0 --> W1A
    W0 --> W1B
    W1A --> W2A0
    W1B --> W2A0
    W2A0 --> W2A1
    W1A --> W2B
    W1B --> W2B
    W2A1 --> W30
    W2B --> W30
    W30 --> W31
    W31 --> W32
    W32 --> W4A1
    W32 --> W4A2
    W4A1 --> W4B
    W4A2 --> W4B
```

### 1.2 Master Epic Register (`E1`–`E8`, 41 Atomic Stories)

| Epic ID | Target Crate / Deliverable | Phase 5 Wave | Stories | Traceability (`FR` / `NFR` / `H` / `V` / `ADR`) | Mandatory Phase 5 Exit Gate |
|---|---|---|---:|---|---|
| **E1** | Workspace `Cargo.toml`s + `crates/vux-math/` | Wave 0 (Foundation) | 6 | `FR-01`, `FR-02`; `NFR-01`, `NFR-05`, `NFR-06`; `H1`, `H5`, `H6`; `V-01`–`V-07`, `V-11`–`V-14`; `ADR-01`–`ADR-03` | `thumbv6m --no-default-features` (`0` `f64`/`alloc`), `det_f64` $\le 1$–$2\text{ ULP}$ (zero normal flush), `V-01`–`V-07`/`V-11`–`V-13` 100% PASS |
| **E2** | `crates/vux-font/` | Wave 1A (Parallel) | 4 | `FR-03`; `NFR-03`–`NFR-06`; `H2`, `H5`, `H6`; `V-08`; `ADR-06` | `>= 449` `u16` BMP glyphs, `font-core-ascii-ui <= 12 KB` (`<= 10 KB` target), modular Class 1A `<= 24 KB`, full Mode 1 `<= 32 KB`, `0` bold collisions across `>= 201,601` pairs |
| **E3** | `crates/vux-bsp/` | Wave 1B (Parallel) | 5 | `FR-07`, `FR-08`; `NFR-01`–`NFR-04`, `NFR-06`; `H3`, `H4`; `V-09`, `V-10`; `ADR-04`, `ADR-05`, `ADR-07` | Zero-`f64` `RenderBspSliceQ30` on `thumbv6m`, `0`-ULP `VUXB` v1.0 + `DecodeBudget`, `O(h)` `<= 5%` bytes, Stiefel `<= 1e-14`, `0` Z-inversions across `>= 36` poses |
| **E4** | `crates/vux-html/` (`w1`..`w5`) | Wave 2A (Core $\to$ 5-Way Par) | 8 | `FR-04`–`FR-06`; `NFR-02`, `NFR-03`, `NFR-05`, `NFR-06`; `H2`, `H6`; `V-14`; `ADR-02`, `ADR-08` | `138/138` HTML + `7/7` API + `26/26` SVG + `28/28` MathML (`199/199`) PASS, `ChildControl`, iterative depth-10k safe, `0` OS widgets / `0` runtime rasters |
| **E5** | `crates/vux-render/` (7 Backends) | Wave 2B (Parallel w/ E4) | 5 | `FR-09`; `NFR-01`–`NFR-04`, `NFR-07`; `H2`, `H5`, `H6`; `V-06`, `V-14`; `ADR-01`, `ADR-03`, `ADR-05` | All 7 backends (`0 B` Z-buffer), `NoStdBackend::render_q16` (`0` FP & `0` 64-bit DDA inner ops), `braille_tty <= 8192 B`, `10000x2`/`2x10000` admissible, `plotter_hpgl` `0` occluded strokes |
| **E6** | `vux-thumb-harness` + `vux-wasm-shim` + `vux-cli` + `proofs/` | Wave 3A (`S0..S5`) + Wave 4B (`S6` Final Seal) | 7 | `FR-10`; `NFR-01`–`NFR-08`; `H1`–`H6`; `V-01`–`V-14`; `ADR-01`–`ADR-08` | Linked `rust-lld` ELF32 + `vux-wasm-shim` Node v24 + Playwright WebGL2 + C `zlib`/`lz4`/`brotli` + `300k` fuzz + negative auditor checks + final `proofs/ledger_manifest.json` |
| **E7** | `studio/vectorux_3d_prototype.html` | Wave 4A-1 (Visual Gate) | 3 | `FR-11`; `NFR-02`, `NFR-05`, `NFR-06`; `H2`, `H5`, `H6`; `ADR-01`, `ADR-06` | Pre-Implementation Visual Review Gate approved, 4 live workspaces, Playwright bbox & multi-cluster pixel audit + hidden `<input type="file">` bbox `<= 1px` + `0` banlist hits |
| **E8** | `docs/whitepaper/VECTORUX_WHITEPAPER.md` | Wave 4A-2 (Parallel w/ E7) | 3 | `FR-12`; `NFR-07`, `NFR-08`; `H1`–`H6`; `ADR-01`–`ADR-08` | Non-empty native analytical SVG plots via `vux-render`, `>= 40` programmatically bound claims (`0` drift) + negative 1-digit mutation test exit `2` |

---

## 2. Epics `E1`–`E8` — Atomic Stories & Executable Gherkin Acceptance Criteria

---

### Epic E1: Workspace Manifests & `vux-math` Universal Equation Kernel (`Q16/Q30/i64` + `det_f64`)

**Wave:** Wave 0 (Sequential Foundation) | **Crate:** Root `Cargo.toml` + `crates/vux-math/` | **Hard Constraints:** `#![no_std]`, `#![forbid(unsafe_code)]`, `0` external crates, `feature = "f64"` strictly OFF under `--no-default-features`, `0` OS CRT `libm` calls.

#### Story E1-S1: Workspace Manifests, Canonical Zero-`f64` Types & Portable Q16.16/Q2.30/`i64` Kernel
- **Owned Files:** `Cargo.toml`, all 8 member `crates/*/Cargo.toml`, `crates/vux-math/src/lib.rs`, `crates/vux-math/src/q16.rs`, `crates/vux-math/src/scene_prim_q16.rs`
- **Dependencies:** None (Wave 0 Bootstrap)
- **Traceability:** `FR-02`, `NFR-01`, `NFR-02`, `NFR-06`, `H1`, `V-01`, `V-02`, `ADR-03`, `DEF-P3-01`, `DEF-P3-06`
- **Verification Gate:** `cargo test -p vux-math q16` + `cargo check -p vux-math --target thumbv6m-none-eabi --no-default-features`

```gherkin
Feature: Zero-f64 Class 1A Workspace Bootstrap & Portable Q16.16 / Q2.30 / Q32.32 Kernel

  Scenario: Portable RNE shifts, division, saturating dot/norm/BSP, and extreme integer boundaries (V-01, DEF-P3-06)
    Given signed inputs covering RNE ties (+2.5, -3.5 in Q16), i32::MIN, i32::MAX, i64::MIN, i64::MAX, shift == 0, shift >= 64, and zero denominators
    When round_rne_shift, q16_add, q16_sub, q16_mul, q16_div, dot64_q32, norm_q16, capsule_h_q30, and bsp_eval_q46 execute under -O0 and -O3
    Then exact ties round to even (+2.5 -> +2, -3.5 -> -4), shift == 0 returns x, shift >= 64 returns 0, q16_div(_, 0) saturates safely, and capsule_h_q30(_, 0) returns Q30(0)
    And i32::MIN inputs to dot64_q32, norm_q16, and bsp_eval_q46 complete with zero panic or signed wraparound
    And q16_from_f64_checked (under feature f64) rejects NaN/+Inf/-Inf with Err(VuxError::NonFiniteInput) and |v| > 128.0 with Err(VuxError::OutOfDomainQ16)

  Scenario: Unshifted i64 Q32.32 norm, 30-step u64 capsule div, depth-16 SO(3) chain & Q46 BSP parity (V-01, V-02, H1)
    Given 10,000 stratified D_Q vectors, full-span diagonal capsule (-128,-128,-128)->(128,128,128), 500 depth-16 SO(3) chains (seed = 20261127) at R_max = 128.0, and 37,329 plane queries outside |s_v| < 2^-14
    When norm_q16, capsule_h_q30, mat3_q30_vec, and bsp_eval_q46 execute with zero u128 arithmetic
    Then norm_q16 matches f64 within < 2^-17 (zero 181.02 saturation cliff) and capsule_h_q30 intermediate remainders stay < 2^51 < 2^64
    And maximum depth-16 rigid Euclidean drift is <= 4.3894e-4 (< 1.0e-3) and Q2.30 BSP sign agreement is 100.0% (0/37,329 flips)

  Scenario: Class 1A zero-f64 compilation gate and AluCycleCounter weights (DEF-P3-01, DEF-P2-06)
    Given vux-math compiled for thumbv6m-none-eabi with --no-default-features (feature f64 OFF)
    When cargo check runs and AluCycleCounter computes weighted_armv6m_cycles()
    Then VuxDiagnosticQ16, ViewportQ16, RenderPrimitiveQ16 (size <= 128 B), and CameraQ30 compile with zero f64 types and zero alloc
    And weighted_armv6m_cycles() equals alu_32 + 2*mem_op + 3*branch + 45*mul_64 + 200*div_64 + 250*isqrt_64
```

#### Story E1-S2: Self-Contained Pure-Rust `#![no_std]` Deterministic `f64` Transcendentals (Zero Normal Flush)
- **Owned Files:** `crates/vux-math/src/det_f64.rs`
- **Dependencies:** `E1-S1`
- **Traceability:** `FR-02`, `NFR-01`, `NFR-06`, `H1`, `DEF-P3-04`
- **Verification Gate:** `cargo test -p vux-math det_f64` + 60-digit Python `decimal.Decimal` oracle

```gherkin
Feature: Pure-Rust Zero-CRT Binary64 Transcendentals Preserving Normals & Subnormals

  Scenario: Exact IEEE preservation, Dekker pow_f64, half-angle acos_f64, 54-bit sqrt_f64 & 1152-bit Payne-Hanek (DEF-P3-04)
    Given 100,000 stratified test inputs per function plus mandatory traps: normal (0.5e-150)^2 = 2.5e-301, subnormal 5e-324, pow_f64(2.0 + 2^-51, 1000), pow_f64(1.1, 7000), acos_f64(1.0 - 1e-14), and sin_cos_f64 at |x| = 1e9 > 2^19 * pi/2
    When all 15 det_f64 functions execute with zero FMA contraction and zero subnormal flushing
    Then sqrt_f64(5e-324) returns exact 2.2227587494850775e-162 (<= 0.5 ULP across all inputs)
    And (0.5e-150)^2 is preserved non-zero, acos_f64(1.0 - 1e-14) is <= 1.0 ULP, 1152-bit Payne-Hanek trig at |x|=1e9 is <= 1.0 ULP, and FMA-free Dekker pow_f64 is <= 2.0 ULP vs 60-digit Python Decimal

  Scenario: Negative special-value IEEE contracts and zero std libm linkage
    Given special inputs NaN, +/-Inf, +/-0.0, sqrt_f64(-1.0), ln_f64(-1.0), and acos_f64(1.5)
    When evaluated by det_f64 and audited statically across crates/vux-math/src
    Then require_finite rejects NaN and +/-Inf with Err(VuxError::NonFiniteInput), out-of-domain inputs return NaN per IEEE-754 table (VUX-SPEC-03 §3.1.3), and 0 OS CRT libm calls exist in core crates
```

#### Story E1-S3: Parametric 3D Curves, Wang's Formula, View-Space Positive-Weight Clip & Q16/Q32 De Casteljau
- **Owned Files:** `crates/vux-math/src/curves.rs`
- **Dependencies:** `E1-S1`, `E1-S2`
- **Traceability:** `FR-01`, `NFR-04`, `NFR-06`, `H1`, `H5`, `V-04`, `V-05`, `V-06`, `V-14`, `ADR-02`
- **Verification Gate:** `cargo test -p vux-math curves`

```gherkin
Feature: Universal 3D Parametric Curves, Bounded Chordal Subdivision & Safety Caps

  Scenario: Clamped NURBS partition of unity, superellipse bounded half-octant & Catmull-Rom guard (V-04, V-05)
    Given clamped NURBS knots U=[0,0,0,1,1,1] + non-uniform multi-span cubic + malformed interior multiplicity > p, superellipses eps in {0.2, 0.5, 1.0, 2.0, 3.0}, and coincident Catmull-Rom P0=P1=P2=(1,1,0)
    When eval_nurbs_clamped, superellipse evaluation, and catmull_rom_centripetal execute
    Then sum_i N_{i,p}(u) == 1.0 within <= 2.22e-16, malformed knots return Err(VuxError::InvalidKnotVector), max |dy/du|/(b/a) <= 1.000001 on eps in (0,2], and coincident Catmull-Rom returns finite Bezier control points with 0 NaNs

  Scenario: Positive-weight frustum subdivision and Wang depth cap across Class 1A vs Class 1B-3 (V-06, V-14)
    Given 3D cubic z_ctrl = [1.0, -0.5, 1.0, 1.0] (z_near = 0.25) and pathological cubic [(0,0),(0,1e10),(10,-1e10),(10,0)] (D_req = 19 > D_max = 16)
    When view-space De Casteljau clipping, f64 Wang chunking, and zero-f64 flatten_cubic_q16 execute
    Then every clipped sub-segment satisfies min_i z_i >= 0.25 (strictly positive weights), f64 chunking achieves Hausdorff <= 0.5*delta_D, and flatten_cubic_q16 halts at D_max = 16 emitting VuxDiagnosticQ16(DepthCapExceeded)
```

#### Story E1-S4: Exact 2D/3D SDFs (Incl. `ExtrudedRoundedRect` & `PaintStyle`), Winding, CSG & OT Morphing
- **Owned Files:** `crates/vux-math/src/sdf.rs`, `crates/vux-math/src/scene_prim.rs`
- **Dependencies:** `E1-S1`, `E1-S2`, `E1-S3`
- **Traceability:** `FR-01`, `NFR-01`, `NFR-04`, `NFR-06`, `H1`, `H5`, `V-01`, `V-03`, `V-05`, `V-07`, `ADR-02`, `DEF-P4-02`, `DEF-P4-04`
- **Verification Gate:** `cargo test -p vux-math sdf scene_prim`

```gherkin
Feature: Exact 2D/3D SDFs, ExtrudedRoundedRect Thin-Slab Fix, Half-Open Winding, CSG & OT Morph

  Scenario: Core Q16 vs f64 SDF parity and ExtrudedRoundedRect eliminates 33.9% thin-pill collapse (V-01, DEF-P4-02)
    Given 10,000 random D_Q queries, 1,000 near-axis capsules, and thin rounded pill half_extents_xy=[0.10, 0.02], corner_radius=0.02, half_depth_z=0.005, bevel_radius=0.002
    When Q16/f64 core SDFs and sdf_extruded_rounded_rect_f64 evaluate at interior point (0.0, 0.015, 0.0) and boundary (0.0, 0.02, 0.0)
    Then |f_Q16 - f_f64| <= 3*Delta_Q (4.58e-5) across 100% of D_Q queries
    And sdf_extruded_rounded_rect_f64 returns strictly negative (-0.005) at (0, 0.015, 0) and exact 0.0 (<= 1e-15) at (0, 0.02, 0), and rejects invalid radius > min(bx,by) or bevel_radius > min(hz, r_xy) deterministically

  Scenario: Origin-shifted QuadBezier SDF, half-open winding, superquadric, guarded smin, medial-axis & OT morph (V-03, V-05, V-07)
    Given 10^9-far cusp trap, 10^6-shifted curve, 2,000 5-regime fuzz curves, V-tip & nextafter(9.437,0) winding cases, superquadric at axis (0,0,1) & p=3e10 (eps=0.2), smin_quad(+Inf,+Inf,0.5), Q16 smin(+16384,-16384), ||grad||=0 medial axis, degenerate capsule a==b, and disjoint balls |x+2|-1 -> |x-2|-1 at alpha=0.5
    When evaluated by sdf.rs functions and quantize_primitive_to_q16
    Then Bezier SDF rel error <= 1e-14 (0.0 on cusp/shift), V-tip winding == 0, nextafter winding == +1, superquadric grad on axis == [0,0,1] with 0 overflow at 3e10, degenerate a==b capsule returns ||p-a||-r with 0 NaN, regularized_normal returns exact fallback, and ot_centroid_morph_sdf recovers exact |x|-1
    And MaterialStyle (PaintStyle + clip_id/mask_id) and PrimitiveGeom (ExtrudedRoundedRect + ClosedContour2D) all implement Copy
```

#### Story E1-S5: Closed-Form 3-Branch Spring-Damper Kinematics, Cyclic Q30 Guard & Stagnation-Guarded RK4
- **Owned Files:** `crates/vux-math/src/kinematics.rs`, `crates/vux-math/src/fields.rs`
- **Dependencies:** `E1-S1`, `E1-S2`, `E1-S3`
- **Traceability:** `FR-02`, `NFR-01`, `NFR-02`, `NFR-06`, `V-11`, `V-12`, `DEF-P4-02`
- **Verification Gate:** `cargo test -p vux-math kinematics fields`

```gherkin
Feature: Analytical Spring-Damper ODE, Non-Overflowing Cyclic Q30 Stepper & Stagnation-Guarded RK4

  Scenario: 3-branch dimensionless/expm1 ODE, C^inf Lyapunov T_settle & cyclic Q30 guard (V-11, DEF-P4-02)
    Given springs spanning zeta = nextafter(1.0, 0..2), rest (0,0), stiff spring, zeta=1+1e-8 at t=224.7, (omega0=1e160, zeta=1, t=1e-160), (zeta=1e9, v0=10, t in {1e-12, 1e-9}), and undamped cyclic zeta=0
    When spring_settle_time, spring_eval_f64, and SpringStepperQ30::from_params / step execute
    Then T_settle is continuous across zeta=1 to >= 12 digits, equals 0 at rest, bounds BOTH ||u||<=eps_pos and ||v||<=eps_vel, and all 3 branches match 60-digit Decimal within <= 1e-13 rel error
    And SpringStepperQ30 snaps to exact (0,0) for finite settle_ticks while mapping zeta == 0 cleanly to cyclic settle_ticks == u32::MAX with zero overflow

  Scenario: All-stage stagnation-guarded RK4 and fixed Q16 finite-difference step h = 2^-6 (V-12)
    Given Plummer well p0=[0.5,0,0], h=1.0 (stage-2 origin hit), Lamb-Oseen vortex convergence sweep, and sin(1000) Q16 finite-difference check
    When rk4_step_guarded and Q16/f64 curl/divergence execute
    Then stage-2 Plummer stagnation halts cleanly with 0 NaNs, vortex convergence order p lies in [3.95, 4.05], and Q16 FD uses strictly fixed h = 2^-6 achieving error <= 2e-4 at x = 1000
```

#### Story E1-S6: Dual-Operator OKLCH Color, Clamped WCAG 2.1, Pure-Rust Hash & Radix-2 FFT/WAV DSP
- **Owned Files:** `crates/vux-math/src/color.rs`, `crates/vux-math/src/hash.rs`, `crates/vux-math/src/dsp.rs`
- **Dependencies:** `E1-S1`, `E1-S2`
- **Traceability:** `FR-02`, `FR-06`, `NFR-05`, `NFR-06`, `V-13`, `DEF-P2-04`, `DEF-P2-08`
- **Verification Gate:** `cargo test -p vux-math color hash dsp`

```gherkin
Feature: Dual-Operator OKLCH Color, Clamped WCAG 2.1 Contrast, Pure-Rust Hash & Audio DSP

  Scenario: Operator A cylinder, Operator B full-sRGB gamut solver & [0,1]^3-clamped WCAG contrast (V-13, DEF-P2-04)
    Given 65,160 (L,H) Operator A grid points, bijection inputs u in {-1e6..+1e6}, all sRGB primaries (#FF0000/#00FF00/#0000FF/#000000/#FFFFFF), and out-of-gamut OKLCH C=0.45
    When oklch_data_cylinder, algebraic_bijection, oklch_srgb_max_chroma, oklch_lc_slice_sdf, and wcag_contrast_ratio execute
    Then 100% of Operator A linear sRGB lies in [0.00130, 0.71043] with partial_H C_env == 0, algebraic_bijection(1e6) < 1.0 (round-trip <= 1e-10)
    And Operator B round-trips 100% of sRGB primaries exactly, and wcag_relative_luminance is strictly in [0,1] with wcag_contrast_ratio in [1,21]

  Scenario: Pure-Rust SHA-256, IEEE CRC32, WAV PCM-16 parser & Radix-2 FFT negative controls (DEF-P2-08)
    Given NIST FIPS 180-4 SHA-256 vectors, CRC32 "123456789" -> 0xCBF43926, a valid 440+1760 Hz PCM-16 WAV, PLUS corrupt/truncated WAV bytes and non-power-of-2 FFT slices
    When sha256, crc32_ieee, parse_wav_pcm16_mono, and fft_radix2_f64 execute (hash.rs compiling with zero f64 on thumbv6m)
    Then valid checksums and 440/1760 Hz FFT peaks match exact references (Parseval drift <= 1e-12)
    And truncated/invalid WAV returns Err(VuxError::InvalidFormat) and non-power-of-2 FFT length returns Err(VuxError::InvalidDimension) with 0 panics
```

---

### Epic E2: `vux-font` Zero-Bitmap Dual-Mode Analytical Typography (`>= 449` `u16` BMP Glyphs, Modular ROM Packs)

**Wave:** Wave 1A (Parallel with `E3`) | **Crate:** `crates/vux-font/` | **Hard Constraints:** `#![no_std]` zero-`f64` Mode 1, `#![forbid(unsafe_code)]`, `0` external deps, `u16` BMP codepoints + sparse `GlyphBandsPacked` (banning `i32` Q16 ROM tables).

#### Story E2-S1: Compact `u16`-Indexed `i8` Mode 1 Static ROM Packs (`>= 449` Glyphs, Modular Class 1A Flash Budgets)
- **Owned Files:** `crates/vux-font/src/lib.rs`, `rom_core.rs`, `rom_latin1.rs`, `rom_rtl.rs`, `rom_cjk.rs`
- **Dependencies:** `E1`
- **Traceability:** `FR-03`, `NFR-03`, `NFR-07`, `H2`, `ADR-06`, `DEF-P2-02`, `DEF-P3-07`
- **Verification Gate:** `cargo test -p vux-font --all-features` + `cargo check -p vux-font --target thumbv6m-none-eabi --no-default-features`

```gherkin
Feature: Compact u16 BMP + Sparse-Band Mode 1 Analytical Font ROM Packs

  Scenario: Full Tier-1 glyph pack covers >= 449 unique analytical glyphs across all mandated scripts (DEF-P2-02)
    Given vux-font compiled with feature font-tier1-full
    When the ROM inventory auditor enumerates all static glyph entries
    Then coverage includes >= 95 printable ASCII, 96 Latin-1 Supplement (U+00A0..U+00FF), >= 48 Math/Greek/UI/Box, 27 Hebrew (U+05D0..U+05EA), >= 56 Arabic isolated/contextual, 46 Hiragana, 46 Katakana, >= 34 Kanji/Ruby/combining marks, and .notdef (total >= 449)
    And zero degenerate coincident curves (P0 == P1 == P2) and zero i32 Q16 ROM tables exist

  Scenario: Modular Class 1A ROM budgets obey finalized VUX-SPEC-03 §3.2.1 thresholds (DEF-P3-07)
    Given static ROM byte sums for font-core-ascii-ui, each modular profile (core + 1 script pack), and full font-tier1-full
    When audited under thumbv6m-none-eabi --no-default-features (feature f64 OFF)
    Then font-core-ascii-ui (144 glyphs) occupies <= 12,288 B (target <= 10,240 B)
    And every modular Class 1A profile (core + latin1, core + rtl, core + cjk) occupies <= 24,576 B (24 KB)
    And full Mode 1 Tier-1 (>= 449 glyphs) occupies <= 32,768 B (32 KB), and astral codepoints > 0xFFFF return .notdef in O(1)
```

#### Story E2-S2: Class 1B/2/3 Mode 2 Multi-Master Closed Quadratic Bézier Outlines & Lengyel/Slug Banding
- **Owned Files:** `crates/vux-font/src/mode2_mm.rs`
- **Dependencies:** `E1`, `E2-S1`
- **Traceability:** `FR-03`, `NFR-04`, `H5`, `ADR-06`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-font --features font-mode2`

```gherkin
Feature: Mode 2 Multi-Master Closed-Contour Outlines & Lengyel/Slug GPU Banding

  Scenario: Multi-Master interpolation preserves closed sharp corners and Slug parity across |sdf| > 1e-9 (DEF-P4-05)
    Given all >= 449 Mode 2 glyphs (i16 Q6.10 Light w=200 & Bold w=800 masters, u32 contour offsets) evaluated on 'E','L','M','T','V' + Latin-1/Hebrew/Arabic/CJK at w in {100, 200, 400, 700, 900}
    When eval_glyph_mode2_sdf_f64 and pack_slug_bands_f32 execute over a 64x64 grid
    Then every contour is strictly closed (end == start) with exact half-open winding and 100% Slug-vs-f64 classification agreement at all samples satisfying |sdf| > 1e-9

  Scenario: Negative boundary checks on out-of-range weight, unmapped glyph_idx, and NaN coordinates (DEF-P4-05)
    Given invalid inputs: weight = 0, weight = 1200, unmapped glyph_idx = u16::MAX, and query point (NaN, 0.0)
    When eval_glyph_mode2_sdf_f64 and pack_slug_bands_f32 execute
    Then weights clamp deterministically to [100, 900], unmapped glyph_idx falls back safely to .notdef (glyph_idx == 0), and NaN returns Err(VuxError::NonFiniteInput)
```

#### Story E2-S3: Collision-Safe $K=8$ Bandwise Analytical Kerning & Fixed 3D Pullback Lipschitz Scale
- **Owned Files:** `crates/vux-font/src/kerning.rs`
- **Dependencies:** `E1`, `E2-S1`
- **Traceability:** `FR-03`, `NFR-04`, `NFR-06`, `V-08`, `ADR-06`
- **Verification Gate:** `cargo test -p vux-font kerning --release`

```gherkin
Feature: Collision-Safe Bandwise Analytical Kerning & 3D Typographic Pullback

  Scenario: Exhaustive |G|^2 Tier-1 kerning sweep proves zero bold collisions and zero empty-band bias (V-08, ADR-06)
    Given all >= 449 Tier-1 glyphs forming >= 201,601 ordered pairs at w in {100, 400, 900} and tau >= 0
    When kern_pair_f64 (LSE stabilized) and zero-f64 kern_pair_q16 (exact g_min) evaluate every pair
    Then zero-overlap pairs ('.' + "'") return exact s * tau (0 ln(0) NaN), empty-band salience drift is <= 1e-14, and 100% of pairs satisfy g_min + K/s >= d_coll (0 collisions, 0 NaNs)

  Scenario: Fixed 3D pullback scale enforces ||grad f_world|| <= 1.0 and planar d=0 / invalid-slant guards (V-08)
    Given (size=10, slant=0, depth=1), planar (depth=0), and invalid slant >= pi/2 or size <= 0
    When typo_pullback_scale executes
    Then (s=10, d=1) returns exact 1.0, planar d=0 returns s * sigma_min(S_psi) with 0 singular 4x4 inversion, and size <= 0 or |slant| >= pi/3 returns Err(VuxError::SingularTransform)
```

#### Story E2-S4: UAX #9 BiDi, UAX #29 Graphemes, Zero-`f64` Nyquist Validator & Flat SoA `shape_text_run`
- **Owned Files:** `crates/vux-font/src/text_layout.rs`
- **Dependencies:** `E2-S1`, `E2-S3`
- **Traceability:** `FR-03`, `NFR-05`, `NFR-06`, `H2`, `DEF-P2-09`, `DEF-P3-01`, `DEF-P3-06`
- **Verification Gate:** `cargo test -p vux-font text_layout`

```gherkin
Feature: Deterministic BiDi Shaping, Flat SoA Glyph Spans, Zero-f64 Nyquist & Unicode Torture Defenses

  Scenario: Mixed LTR/RTL BiDi runs append into flat SoA Vec<PositionedGlyph> deterministically (DEF-P3-06)
    Given strings mixing English, Hebrew, Arabic, Japanese Kana/Kanji, explicit BiDi isolates, and combining marks
    When shape_text_run appends into out_glyphs: &mut Vec<PositionedGlyph> returning (start, len)
    Then visual RTL runs decrement pen_x with mirrored kerning order (g_{i+1}, g_i) and combining marks have advance_u8 == 0 anchored onto their base grapheme

  Scenario: Unicode torture inputs and zero-f64 integer Nyquist thresholds (DEF-P2-09, DEF-P3-01)
    Given "", "\u{0301}\u{0308}", "A" + 100 combining acute marks, 140 nested RLI/LRI isolates, "\u{1F600}\u{200D}\u{10FFFF}", and integer pixel dimensions (5,7), (4,6), (2,4)
    When shape_text_run and check_nyquist_legibility_px(u16, u16) execute
    Then Zalgo stacks clamp to MAX_COMBINING_MARKS = 8 (ZalgoCombiningClamped), BiDi clamps to MAX_BIDI_DEPTH = 125 (BidiDepthClamped), astral codepoints emit .notdef (glyph_idx == 0) with 0 panics
    And check_nyquist_legibility_px returns (true, None) for (5,7), (false, None) for (4,6), and (false, Some(NyquistBrailleFallback)) for (2,4) with zero f64
```

---

### Epic E3: `vux-bsp` Two-Tier Coupled BSP Engine ($N$-D BFOS + `VUXB` v1.0 + Stiefel + Zero-`f64` Q30 & `f64` 3D Render BSP)

**Wave:** Wave 1B (Parallel with `E2`) | **Crate:** `crates/vux-bsp/` | **Hard Constraints:** `#![no_std]` zero-`f64` `render_bsp_q30` on `thumbv6m`, `#![forbid(unsafe_code)]`, `0` external deps, `0 B` Z-buffer.

#### Story E3-S1: Tier 1 $N$-D Data BSP Builder, Scale-Invariant Welford, Quant Guards & Exact BFOS DP
- **Owned Files:** `crates/vux-bsp/src/lib.rs`, `crates/vux-bsp/src/data_bsp.rs`
- **Dependencies:** `E1`
- **Traceability:** `FR-07`, `NFR-06`, `H4`, `V-10`, `ADR-04`, `DEF-P2-09`
- **Verification Gate:** `cargo test -p vux-bsp data_bsp`

```gherkin
Feature: Tier 1 N-D Hierarchical Data BSP & Closed-Loop BFOS Optimal Pruning

  Scenario: Bottom-up direct-test BFOS DP matches exhaustive brute-force across negative-Delta-R subtrees (V-10)
    Given a benchmark tree with 677 valid pruned subtrees including nodes where local residual coding yields Delta_R <= 0 with Delta_D > 0
    When BFOS pruning evaluates J_leaf(v) <= J_split(v) bottom-up in O(|T_0|) time
    Then the pruned tree matches the global brute-force optimum identically with zero division by Delta_R

  Scenario: Quantization guards, alpha-balance height bound & degenerate dataset controls (V-10, DEF-P2-09)
    Given 8-bit normal (1/sqrt(2),1/sqrt(2),0), 10^(+/-150) magnitudes, N=0, M=0, M=1, NaN element, and constant tensor (M=1000, N=64)
    When Tier 1 Data BSP builds over flat row-major &[f64] with alpha_balance = 0.2
    Then unit-sphere clamp & closed-loop empty-leaf guard produce 0 NaNs, N=0 returns Err(InvalidDimension), NaN returns Err(NonFiniteInput), M=0 emits K=0, M=1 and constant tensors collapse to K=1, Welford stats stay finite at 10^(+/-150), and h(T*) <= min(K-1, floor(log_{1/(1-alpha)} M)) <= 64
```

#### Story E3-S2: Hardened `VUXB` v1.0 Binary Wire Codec (64-B Header, 0-ULP Sortable-Int/XOR, `bw==0/32/64`, Shannon Fallback)
- **Owned Files:** `crates/vux-bsp/src/vuxb.rs` *(Phase A: Encoder & Format Validation — sequential prior to `E3-S3`)*
- **Dependencies:** `E1`, `E3-S1`
- **Traceability:** `FR-07`, `NFR-01`, `NFR-06`, `H4`, `ADR-04`, `ADR-07`, `DEF-P2-03`, `DEF-P3-03`
- **Verification Gate:** `cargo test -p vux-bsp vuxb_codec`

```gherkin
Feature: Hardened Canonical VUXB v1.0 Binary Serialization & True 0-ULP Lossless Round-Trip

  Scenario: True 0-ULP bit-exact lossless round-trip across f32, f64, -0.0 vs +0.0, and bw in {0, 32, 64} (DEF-P3-03)
    Given Class A1/A2/A3 flat datasets (f32 and f64) PLUS adversarial edge cases: mixed -0.0 and +0.0 leaf records, subnormals, and full-width delta (x=2.0f32, mu=f32::from_bits(0xBFFFFFFF) forcing bw=32; f64 counterpart forcing bw=64; identical values forcing bw=0)
    When encode_vuxb writes the 64-byte header, Section 1, leaf blocks (with optional LEAF_HAS_ROW_IDS), and CRC32+SHA-256 footer, and decode_all reconstructs with DecodeBudget::default()
    Then 100.0% of values satisfy x_dec.to_bits() == x_src.to_bits() (-0.0 never coerced to +0.0, zero shift-overflow panic at bw in {0, 32, 64})

  Scenario: Honest Shannon-floor 0x04 fallback on Class B1/B2 noise and Class B3 collapse (DEF-P2-03)
    Given Class B1 N(0,I_64) (M=10,000), Class B2 Unif([-1,1]^64) (M=10,000), and Class B3 constant tensor (M=1,000, N=64)
    When encode_vuxb executes in lossless mode
    Then Class B1/B2 emit node_tag == 0x04 with FLAG_INCOMPRESSIBLE_FALLBACK and file size <= 1.05x raw binary
    And Class B3 emits K=1 with LEAF_ZERO_VARIANCE and file size <= max(2048 B, 0.01 * raw_bytes)
```

#### Story E3-S3: `VuxbView` Direct $O(h)$ Compressed Queries, `DecodeBudget`, Streaming & $10^5$-Mutation OOM/Fuzz Hardening
- **Owned Files:** `crates/vux-bsp/src/vuxb.rs` *(Phase B: Query Engine & Fuzz Guards — strictly sequential after `E3-S2`)*
- **Dependencies:** `E3-S2`
- **Traceability:** `FR-07`, `NFR-02`, `NFR-06`, `H4`, `ADR-07`, `DEF-P3-01`, `DEF-P3-03`
- **Verification Gate:** `cargo test -p vux-bsp vuxb_query`

```gherkin
Feature: Hardened O(h) VuxbView Compressed Queries & OOM/Fuzz Bomb Defense

  Scenario: Direct compressed queries skip unvisited subtrees and handle empty M==0 cleanly (H4, DEF-P3-03)
    Given compressed Class A1/A2/A3 VUXB payloads (M=20,000, N in {16,32}) AND a valid empty M == 0 VUXB file
    When VuxbView::query_point, for_each_leaf_record, query_range (k<=4, <1%), query_knn (k=10), and query_aggregate execute under feature f64
    Then M == 0 query_point returns Ok(None) cleanly; Class A queries achieve 100% recall/precision vs brute force with median bytes_touched/total <= 5.0% in <= 0.5 ms
    And PointQueryHit carries u64 leaf_byte_len (zero truncation on large 0x04 fallback payloads)

  Scenario: Explicit OOM bombs & 100,000 adversarial VUXB mutations rejected cleanly with DecodeBudget (DEF-P3-03)
    Given a crafted 68-byte header with dims = 1_000_000_000, a crafted 200-byte LEAF_ZERO_VARIANCE file declaring point_count = u32::MAX (34 GB expansion), reserved leaf_flags bits 4..7 set, trailing unconsumed leaf bytes (pos != rem.len()), bw > 8*P, and 100,000 deterministic mutations (seed = 20261127)
    When VuxbView::parse and decode/query APIs execute with DecodeBudget { max_records: 1_000_000, max_alloc_bytes: 16_777_216 }
    Then the 68-byte dims bomb fails immediately with Err(CorruptStream) (exact Section 1 tree_offset check), the 200-byte 34-GB bomb fails with Err(ResourceLimitExceeded), reserved bits & trailing bytes fail with Err(CorruptStream), and all 100,000 mutations produce 0 panics, 0 infinite loops, and 0 OOM
```

#### Story E3-S4: Rank-Revealing Stiefel Geodesic Bridge ($V_3(\mathbb{R}^N)$) & Pinned PCA Trustworthiness $T(15)$
- **Owned Files:** `crates/vux-bsp/src/stiefel.rs`
- **Dependencies:** `E1`, `E3-S1`
- **Traceability:** `FR-08`, `NFR-04`, `NFR-06`, `H4`, `V-09`, `ADR-04`, `DEF-P2-09`, `DEF-P2-12`
- **Verification Gate:** `cargo test -p vux-bsp stiefel`

```gherkin
Feature: Rank-Revealing Stiefel Manifold Geodesic Evolution & Low-N Canonical Embedding

  Scenario: Exact O(N) Stiefel geodesic matches full SO(N) exp across N >= 3 and r in {0..3} (V-09)
    Given N in {3, 4, 5, 6, 16, 32}, tangent ranks r in {0, 1, 2, 3}, noisy perturbations, and tiny tangent ||Delta|| = 1e-13 over t = 1e13
    When StiefelFrame::evolve_geodesic computes Kahan-Parlett twice-orthogonalized Delta_perp, thin SVD, and Padé(13) expm
    Then ||Y(t)^T Y(t) - I_3||_F <= 1e-14 and ||Y_fast(t) - Y_full_SON(t)||_F <= 1e-13 across all (N, r)

  Scenario: Low-N canonical zero-padding, negative dimension rejection & pinned top-3 PCA T(15) (DEF-P2-09, DEF-P2-12)
    Given N = 0, N = 1, N = 2, NaN tangent entries, and Class A1/A2 manifolds (M = 20,000, N = 32)
    When StiefelFrame::from_pca, project_3d, and trustworthiness_tk (k=15, seed=20261127, max_n=2000) execute
    Then N = 0 returns Err(InvalidDimension), NaN tangent returns Err(NonFiniteInput), N = 1/2 zero-pad to (x,0,0)/(x,y,0), and Class A1/A2 achieve T(15) >= 0.80
```

#### Story E3-S5: Tier 2 Z-Buffer-Free 3D Render BSP (Zero-`f64` `RenderBspSliceQ30` + `f64` Two-Level & Stiefel Rebuild)
- **Owned Files:** `crates/vux-bsp/src/render_bsp_q30.rs`, `crates/vux-bsp/src/render_bsp.rs`
- **Dependencies:** `E1`, `E3-S4`
- **Traceability:** `FR-08`, `NFR-02`, `NFR-03`, `NFR-04`, `H3`, `V-10`, `ADR-05`, `DEF-P3-01`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-bsp render_bsp` + `cargo check -p vux-bsp --target thumbv6m-none-eabi --no-default-features`

```gherkin
Feature: Tier 2 Z-Buffer-Free 3D Render BSP (Zero-f64 Class 1A Q30 + Host f64 Two-Level & Stiefel)

  Scenario: Exact visibility across >= 36 poses incl. coplanar s_v(e)==0, plus zero-f64 Class 1A build (V-10, H3, DEF-P3-01)
    Given 4 canonical UI scenes across >= 36 orbital poses including exact coplanar s_v(eye) == 0, AND vux-bsp compiled for thumbv6m-none-eabi --no-default-features
    When RenderBspSlice::traverse_f64 and RenderBspSliceQ30::traverse_q16 execute iteratively ([StackEntry; 64] <= 512 B SRAM, 0 B Z-buffer)
    Then 0 macro-primitive (>= 1.0 px^2) depth inversions occur vs independent f64 ray-cast oracle, coplanar finite-thickness slabs emit deterministically, rho <= 2.5, max_depth <= 64, and render_bsp_q30 compiles on thumbv6m with 0 f64 types

  Scenario: Two-Level dynamic <= 2.0 ms, live Stiefel K=512 rebuild <= 4.0 ms & corrupt-BSP negative guards (DEF-P2-11, DEF-P4-05)
    Given a 2,000-prim UI + 64 DynamicSlabs, K=512 moving Stiefel superquadrics over 100 frames, PLUS corrupt RenderBspSlice/RenderBspSliceQ30 inputs (OOB child/coplanar index, cyclic node graph A->B->A, empty slice, NaN eyepoint)
    When build_static, traverse_two_level, build_stiefel_leaves, and traverse_* execute
    Then static build <= 50 ms, dynamic update <= 2.0 ms, live Stiefel K=512 rebuild <= 4.0 ms (p95)
    And corrupt OOB indices, cycles (bounded by visited <= 2*nodes.len()+1), empty slices, and NaN eyepoints terminate cleanly with 0 panics and 0 infinite loops
```

---

### Epic E4: `vux-html` Complete 138-Spec HTML-to-VectorUX 3D Compiler (`w1`..`w5` + 26 SVG Core + 28 MathML Core)

**Wave:** Wave 2A (`E4-S1` Core + pre-stubbed `w1..w5` $\to$ `E4-S2` || `E4-S3` $\to$ 5-Way Parallel `E4-S4`..`E4-S8`) | **Crate:** `crates/vux-html/` | **Hard Constraints:** `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, `0` external deps, `0` `HashMap`, strictly iterative traversal, `Result<ChildControl, VuxError>` router.

#### Story E4-S1: Iterative HTML5 Parser, `VUX-CSS-3D` Cascade, Declarative `<script>` Runner, Frozen `SceneIr` & Pre-Stubbed `w1..w5`
- **Owned Files:** `crates/vux-html/src/parser.rs`, `scene_ir.rs`, `lib.rs` *(creates compile-clean stub files `w1..w5` returning `Ok(ChildControl::Descend)` prior to Wave 2A-Par so zero merge/compile conflicts occur!)*
- **Dependencies:** `E1`, `E2`, `E3`
- **Traceability:** `FR-04`, `NFR-06`, `H2`, `V-14`, `DEF-P3-06`, `DEF-P4-03`, `DEF-P4-04`, `DEF-P4-08`
- **Verification Gate:** `cargo test -p vux-html parser scene_ir`

```gherkin
Feature: Iterative HTML5 Parser, VUX-CSS-3D Cascade, Frozen SceneIr & Pre-Stubbed Parallel Router

  Scenario: Depth-10,000 DOM torture, misnested tags, NUL bytes & infinite CSS numbers never overflow or panic (DEF-P2-09)
    Given adversarial HTML documents containing 10,000 nested <div> tags, misnested <b><i></b></i>, embedded NUL '\0', invalid UTF-8 sequences, and width="1e309"
    When parse_html and compile_html execute iteratively using explicit heap Vec stacks
    Then zero Rust stack overflow or panic occurs, dimensions clamp finitely, and unsupported CSS properties emit VuxWarningCode::UnsupportedCssProperty

  Scenario: Frozen SceneIr/VuxElementKind/VuxImageAsset/VuxVideoAsset and ChildControl router compile with pre-stubbed w1..w5 (DEF-P4-03, DEF-P4-04, DEF-P4-08)
    Given lib.rs routing all 116 HtmlTag variants to compile_w1..compile_w5 returning Result<ChildControl, VuxError> and SceneIr carrying flat SoA positioned_glyphs/glyph_runs, gradient_stops, contour_segs, pattern_prims, and clip_contours
    When cargo test -p vux-html runs at Wave 2A-Core completion
    Then compilation succeeds cleanly with zero warnings, SkipChildren halts descent into marked subtrees, and declarative <script> ticks produce 100% identical SHA-256 across repeated runs
```

#### Story E4-S2: 3D Volumetric Flow/Flex/Grid Layout, $O(\log R)$ Fenwick Virtualized Table & `VuxAriaTree`
- **Owned Files:** `crates/vux-html/src/layout3d.rs`, `crates/vux-html/src/aria.rs`
- **Dependencies:** `E4-S1`
- **Traceability:** `FR-04`, `NFR-02`, `NFR-05`, `NFR-06`, `DEF-P2-08`, `DEF-P2-09`
- **Verification Gate:** `cargo test -p vux-html layout3d aria`

```gherkin
Feature: 3D Volumetric Layout Solver, Fenwick Table Virtualizer & Safe VuxAriaTree Projection

  Scenario: FenwickTree virtualizes 100,000 variable-height rows in O(log R) and clamps colspan/rowspan bombs (DEF-P2-09)
    Given a <table> with R = 100,000 variable-height rows plus an adversarial cell declaring colspan="999999999" and rowspan="999999999"
    When FenwickTree::lower_bound_row and layout3d execute
    Then visible row lookup completes in < 50 us (O(log R)) and pathological spans clamp to MAX_TABLE_SPAN = 1,000 (colspan) / 65,534 (rowspan) with 0 OOM

  Scenario: Schema-validated VuxAriaTree enforces [0,1]^3-clamped WCAG contrast and modal focus trapping (NFR-05)
    Given a 3D document with landmarks, forms, an active modal <dialog>, and an out-of-gamut CSS OKLCH color (C = 0.45)
    When build_aria_tree projects VuxAriaNode JSON under #![forbid(unsafe_code)]
    Then every contrast ratio lies in [1.0, 21.0] (never negative/NaN), and Tab focus order traps strictly inside the open modal <dialog>
```

#### Story E4-S3: Watermark-Compacted Command-Ring `<canvas>` & Offline BFOS Raster Vectorizer (`.vux-img`)
- **Owned Files:** `crates/vux-html/src/canvas_ring.rs`, `crates/vux-html/src/vectorizer.rs`
- **Dependencies:** `E1`, `E3`, `E4-S1`
- **Traceability:** `FR-06`, `NFR-03`, `NFR-04`, `ADR-08`, `DEF-P2-07`, `DEF-P3-06`, `DEF-P4-08`
- **Verification Gate:** `cargo test -p vux-html canvas_ring vectorizer`

```gherkin
Feature: Watermark-Compacted VuxEquationCanvas & Offline BFOS Raster Vectorizer

  Scenario: VuxEquationCanvas handles 3 stress workloads + NaN clear_rect rejection (ADR-08, DEF-P2-07, DEF-P3-06)
    Given a VuxEquationCanvas (C_MAX = 65,536) tested on (i) 10,000 clearRect frames x 500 paths, (ii) > 100,000 opaque overdraw paths, (iii) > 100,000 non-overlapping alpha=0.5 strokes, PLUS negative calls clear_rect(NaN, 0, 10, 10) and reject_pixel_mutation()
    When canvas_ring executes all 3 workloads and negative calls
    Then (i) clearRect completes in <= 10 us with Delta_RAM == 0 B, (ii) opaque culling preserves foreground within <= 0.5 px, (iii) Stage-2 watermark trims to <= 49,152 emitting CanvasRingEviction with amortized draw <= 5 us
    And clear_rect(NaN, ...) returns Err(VuxError::NonFiniteInput) and pixel mutation emits PixelMutationRejected

  Scenario: Offline BFOS Oblique-BSP/Quadtree vectorizer produces frozen VuxImageAsset (.vux-img) (ADR-08, DEF-P4-08)
    Given UI wireframe, diagonal CAD schematic, chart diagram, stochastic photo control, PLUS invalid 0x0 or mismatched RGBA buffer length
    When vectorize_raster executes
    Then valid UI/CAD/chart outputs populate VuxImageAsset with <= 0.5 src-px localization & <= 0.5 viewport-px analytical roughness at 100x zoom, photo logs honest PSNR, and invalid RGBA dimensions return Err(VuxError::InvalidDimension)
```

#### Story E4-S4: Team 1 (`w1_document_meta.rs`) — 12 Document/Meta/Style/Script/Template/Slot/Custom Elements + `is=""`
- **Owned Files:** `crates/vux-html/src/w1_document_meta.rs` *(Exclusive Team 1 File)*
- **Dependencies:** `E4-S1`, `E4-S2`
- **Traceability:** `FR-04`, `H2`, Table 3.1 (`T-HTML-W1-001`..`T-HTML-W1-012`, `T-API-01`), `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-html w1_document_meta`

```gherkin
Feature: W1 Document Root, Metadata, Styling, Templates, Slots & Custom Elements

  Scenario: All 12 W1 elements and is="" customized built-ins enforce exact geometry & ChildControl semantics
    Given HTML fixtures exercising all 12 W1 tags (T-HTML-W1-001..012) plus <button is="vux-toggle"> (T-API-01)
    When compile_w1 executes with script_enabled = true and script_enabled = false
    Then <head>/<title>/<base>/<link>/<meta>/<style>/<script>/<template> emit 0 RenderPrimitives and return Ok(ChildControl::SkipChildren), while <title> sets root VuxAriaNode.name
    And <noscript> returns SkipChildren when script_enabled == true and Descend (emitting child geometry) when script_enabled == false
    And <slot> projects light-DOM children via immutable equation-DAG sharing and <autonomous-custom-element> / is="" attach custom descriptors cleanly

  Scenario: Negative controls for cyclic <template>/<slot> and invalid non-hyphenated custom tag (DEF-P4-05)
    Given cyclic <template id="a"><slot name="a"/></template> recursive instantiation and a malformed custom tag lacking a hyphen registered via is=""
    When compile_w1 processes both adversarial documents
    Then cyclic template/slot instantiation halts cleanly with Err(VuxError::CyclicReference) (0 stack overflow) and invalid non-hyphenated custom names degrade safely to standard element fallback emitting a deterministic diagnostic
```

#### Story E4-S5: Team 2 (`w2_sections_text.rs`) — 62 Section/Flow/List/Inline/BiDi/Ruby Elements + `contenteditable`
- **Owned Files:** `crates/vux-html/src/w2_sections_text.rs` *(Exclusive Team 2 File)*
- **Dependencies:** `E2`, `E4-S1`, `E4-S2`
- **Traceability:** `FR-03`, `FR-04`, `NFR-05`, `H2`, Table 3.2 (`T-HTML-W2-001`..`T-HTML-W2-062`, `T-API-04`), `DEF-P4-02`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-html w2_sections_text`

```gherkin
Feature: W2 3D Landmarks, Lists, Dual-Mode Typography, BiDi, Ruby & contenteditable

  Scenario: All 62 W2 elements emit ExtrudedRoundedRect slabs, CSG min decorations, +Y UP layout & flat SoA glyph runs (DEF-P4-02)
    Given fixtures covering all 62 W2 elements (T-HTML-W2-001..062) including headings h1-h6, lists ol/ul/menu/dl, <hr>, <dfn>/<abbr>, <bdi>/<bdo> (Hebrew/Arabic), and <ruby>/<rt>/<rp> (Japanese)
    When compile_w2 executes using vux-font flat SoA positioned_glyphs + GlyphRunSpan
    Then thin panels/pills emit ExtrudedRoundedRect (0% height collapse), <dfn>/<abbr> dotted underlines evaluate min_k f_sphere (strictly negative at dot centers), <br> steps y_pen -= dy_line (+Y UP consistent with <sub>/<sup/>), and <rt> positions at base_aabb.max_y + 0.12*s with zero vertical overlap against tall accented bases
    And <hr> sets zero_thickness_cull = false so it emits reliably at coplanar eye s_v == 0, and <ol reversed start="-5"> numbers items -5, -6, -7 accurately

  Scenario: Negative contenteditable multi-byte UTF-8 / RTL / combining-mark grapheme boundary deletion (DEF-P4-05)
    Given a <div contenteditable> containing multi-byte UTF-8 Arabic + Latin + combining-mark clusters ("e\u{0301}שָׁلوֹם\u{1F600}")
    When backspace and forward-delete execute at every grapheme cluster boundary and at empty buffer offset 0
    Then deletion removes whole UAX #29 grapheme clusters cleanly with zero UTF-8 char-boundary panic, zero underflow at offset 0, and deterministic caret capsule repositioning
```

#### Story E4-S6: Team 3 (`w3_tables_media_embed.rs`) — 10 Table + 12 Media/Embed/Canvas/Portal Elements + Real PCM/FFT Audio
- **Owned Files:** `crates/vux-html/src/w3_tables_media_embed.rs` *(Exclusive Team 3 File)*
- **Dependencies:** `E1`, `E3`, `E4-S1`, `E4-S2`, `E4-S3`
- **Traceability:** `FR-04`, `FR-06`, `NFR-03`, `NFR-06`, `H2`, `ADR-05`, `ADR-08`, Table 3.3 (`T-HTML-W3-001`..`T-HTML-W3-022`, `T-API-07`), `DEF-P4-05`, `DEF-P4-08`
- **Verification Gate:** `cargo test -p vux-html w3_tables_media_embed`

```gherkin
Feature: W3 Tables, Frozen VuxImageAsset/VuxVideoAsset Media, PCM/FFT Audio, Canvas & Depth-8 Portals

  Scenario: All 10 table and 12 media/embed/canvas elements compile with zero runtime rasters and exact ChildControl
    Given fixtures covering T-HTML-W3-001..022 including VuxImageAsset <img>, VuxVideoAsset <video> + WebVTT <track>, real PCM WAV <audio>, <map>/<area>, <canvas>, and nested <iframe>/<object>/<embed>
    When compile_w3 executes
    Then tables bind to intrinsic/Fenwick layout, <audio> computes live spectrum splines via fft_radix2_f64 (advancing visual timeline deterministically on DAC-absent hosts), <area> evaluates exact 2D UV hit predicates, and <iframe> returns Ok(ChildControl::SkipChildren) after compiling child PortalAperture

  Scenario: Negative controls for broken <img>, corrupt WAV, inverted WebVTT, degenerate <area poly>, <object> fallback & cyclic/depth-9 portals (DEF-P4-05, DEF-P4-08)
    Given missing/corrupt <img> with alt="Schematic" and decorative alt="", corrupt/truncated & non-power-of-2 WAV on <audio>, malformed WebVTT cue (t_end < t_start), <area shape="poly" coords="10,20,30"> (odd/<3 vertices), unsupported <object> with fallback <p>, cyclic <iframe> (A->B->A), and 9-deep nested <iframe>
    When compile_w3 processes every adversarial fixture
    Then broken <img> renders crisp alt glyph frame (alt="" sets role="presentation"), corrupt WAV emits deterministic diagnostic with flat zero-amplitude scope, invalid WebVTT cue is skipped safely, degenerate <area poly> resolves as non-hittable without panic, unsupported <object> descends into fallback <p>, cyclic portal returns Err(CyclicReference), and depth 9 returns Err(MaxNestingExceeded { limit: 8 })
```

#### Story E4-S7: Team 4 (`w4_forms_inputs.rs`) — 15 Form Elements + All 22 `<input>` State Machines + `switch`
- **Owned Files:** `crates/vux-html/src/w4_forms_inputs.rs` *(Exclusive Team 4 File)*
- **Dependencies:** `E1`, `E2`, `E4-S1`, `E4-S2`
- **Traceability:** `FR-05`, `NFR-05`, `NFR-06`, `H2`, `DEF-P2-04`, `DEF-P4-02`, `DEF-P4-05`, Tables 3.4A–3.4B (`T-HTML-W4-001`..`015`, `T-HTML-W4-INP-01`..`22`, `T-API-05`)
- **Verification Gate:** `cargo test -p vux-html w4_forms_inputs`

```gherkin
Feature: W4 Zero-OS-Widget 3D Forms, All 22 <input> State Machines & Adversarial Validation

  Scenario: All 15 form tags, all 22 <input> states & switch compile with non-negative springs and exact hard-widget parity (DEF-P4-02)
    Given fixtures exercising T-HTML-W4-001..015, T-HTML-W4-INP-01..22, and <input type="checkbox" switch> across Class 0..3
    When compile_w4 executes
    Then <input type="search"> emits ExtrudedRoundedRect (0% height collapse), <input type="color"> covers 100% of 24-bit sRGB via Operator B ColorSlice2D (3 sliders + Bayer on Class 0/1A), temporal pickers pass ISO-8601 53-week & leap-year rules (2000, 2020, 2026, 2100), <selectedcontent> clones active <option> DOM descendants (returning SkipChildren on <select>), and radio/search/select springs stay strictly non-negative across all t >= 0

  Scenario: Comprehensive negative & boundary form controls produce 0 div-by-zero, 0 cleartext leaks & exact WHATWG rules (DEF-P4-05)
    Given unknown <input type="foo">, <input type="number" min="10" max="5" step="0" value="NaN">, <input type="range" min="5" max="5">, <input type="password" value="Secret123!">, invalid dates "2026-02-29" and "2100-02-29", invalid color "#ZZZ", <meter min="10" max="5">, <progress max="0">, and <fieldset disabled><legend><input type="text"></legend><input type="text"></fieldset>
    When compile_w4 compiles and validates every control
    Then type="foo" defaults cleanly to InputType::Text, step=0 / min==max / max=0 / min>=max never divide by zero or emit NaN, password VuxAriaNode.value contains 0 characters of "Secret123!", invalid dates/colors flag aria-invalid="true" falling back to canonical defaults, and inside <fieldset disabled> the control inside the first <legend> remains enabled while sibling controls are disabled
```

#### Story E4-S8: Team 5 (`w5_interactive_foreign.rs`) — 5 HTML + 26 SVG 2.0 Core + 28 MathML Core + Top-Layer APIs
- **Owned Files:** `crates/vux-html/src/w5_interactive_foreign.rs` *(Exclusive Team 5 File)*
- **Dependencies:** `E1`, `E2`, `E3`, `E4-S1`, `E4-S2`
- **Traceability:** `FR-05`, `NFR-05`, `NFR-06`, `H2`, `DEF-P4-02`, `DEF-P4-04`, `DEF-P4-05`, Table 3.5 & §4 (`T-HTML-W5-001`..`005`, `T-API-02/03/06`, `T-SVG-01`..`26`, `T-MATH-01`..`28`)
- **Verification Gate:** `cargo test -p vux-html w5_interactive_foreign`

```gherkin
Feature: W5 Disclosure/Dialog, Top-Layer Popover/Commandfor/Draggable & Foreign 26 SVG + 28 MathML Core

  Scenario: All 5 HTML tags, 26 SvgCoreTag, and 28 MathCoreTag compile using PaintStyle, ClosedContour2D & ChildControl (DEF-P4-04)
    Given fixtures covering details/summary/dialog/svg/math, popover/commandfor/draggable, all 26 SVG Core tags, and all 28 MathML Core tags (including MathCoreTag::Msubsup)
    When compile_w5 executes
    Then closed <details>/<dialog> and <svg>/<math> return Ok(ChildControl::SkipChildren), open modal <dialog> & popover emit Top-Layer DynamicSlabs (is_top_layer = true), SVG gradients/patterns/clips/paths populate SceneIr paint & contour tables via PaintStyle & ClosedContour2D with guarded denominators and rem_euclid tiling, and MathML stretchy operators scale analytically to child AABBs

  Scenario: Negative controls for missing/disabled commandfor targets, cyclic <use>, pixel <filter>, degenerate gradients & MathML arity (DEF-P4-05)
    Given <button commandfor="nonexistent" command="show-modal">, commandfor targeting a disabled <dialog>, cyclic SVG <use href="#a">, pixel <feGaussianBlur>, zero-length <linearGradient p0==p1>, degenerate <radialGradient A==0 / disc<0>, zero-tile <pattern width="0">, and malformed MathML (<mfrac> with 1 child, <mroot> missing index, <mtable columnspan="999999">)
    When compile_w5 processes every negative case
    Then missing/disabled commandfor targets safely no-op without mutating unrelated nodes, cyclic <use> returns Err(CyclicReference) (depth <= 16), <feGaussianBlur> emits UnsupportedPixelFilter + analytical feather/no-op, degenerate SVG gradients/patterns emit finite deterministic colors with 0 NaN, and malformed MathML arity / huge columnspan render safe fallback boxes clamped to MAX_TABLE_SPAN with 0 panics
```

---

### Epic E5: `vux-render` 7-Backend Vector Law Renderer (`braille_tty`, `mono_1bit`, `rgb_raster`+`png_encoder`, `svg_path`, `plotter_hpgl`, `canvas2d_js`, `webgl2_sdf`)

**Wave:** Wave 2B (Parallel with `E4`) | **Crate:** `crates/vux-render/` | **Hard Constraints:** `#![no_std]` zero-`f64` Class 0/1A (`NoStdBackend::render_q16`), `#![forbid(unsafe_code)]`, `0` external deps, `z_buffer_bytes == 0` across ALL 7 backends.

#### Story E5-S1: Separated `RenderInputQ16` / `RenderInput`, Degenerate & Extreme-Aspect Viewports & Class 0 `braille_tty`
- **Owned Files:** `crates/vux-render/src/lib.rs` *(pre-stubs remaining backend mods)*, `crates/vux-render/src/braille_tty.rs`
- **Dependencies:** `E1`, `E2`, `E3`
- **Traceability:** `FR-09`, `NFR-02`, `NFR-03`, `NFR-06`, `H2`, `H6`, `V-14`, `DEF-P3-01`, `DEF-P4-06`
- **Verification Gate:** `cargo test -p vux-render braille_tty` + `cargo check -p vux-render --target thumbv6m-none-eabi --no-default-features`

```gherkin
Feature: Zero-f64 NoStdBackend::render_q16, Degenerate vs Extreme-Aspect Viewports & Class 0 Braille TTY

  Scenario: Degenerate/semantic-only viewports vs admissible extreme-aspect viewports (DEF-P4-06)
    Given (a) degenerate/semantic-only viewports 0x0, 1x1, 10000x1, 1x10000 AND (b) admissible viewports 2x2, 10000x2, and 2x10000 (5000:1 aspect ratio)
    When NoStdBackend::render_q16 and DisplayBackend::render execute across all backends
    Then 0x0 returns Ok with 0 bytes and 1x1 / 10000x1 / 1x10000 return Ok with empty optical payload preserving semantic ARIA state (zero div-by-zero)
    And 2x2, 10000x2, and 2x10000 execute full optical rendering with exact checked_mul buffer lengths and zero stride/projection overflow

  Scenario: Class 0 braille_tty enforces <= 8,192 B UTF-8 cap and OwnedRenderInputQ16 bridge (V-14, H6, DEF-P3-01)
    Given an 80x24 canonical scene quantized via quantize_scene_to_q16(&input)?.as_ref() in monochrome and opt-in 24-bit ANSI SGR modes
    When braille_tty::render_q16 traverses RenderBspSliceQ30 back-to-front with z_buffer_bytes == 0
    Then monochrome UTF-8 output is <= 5,784 B in U+2800..U+28FF, opt-in ANSI SGR auto-degrades (24bit -> 8bit -> 4bit -> mono) strictly <= 8,192 B, encode+diff <= 5.0 ms, and undersized out_buf returns Err(BufferTooSmall)
```

#### Story E5-S2: Class 1A Pure-Integer `#![no_std]` `mono_1bit` Backend (Zero `f64`, Zero 64-Bit Inner DDA, Multi-Level Bayer)
- **Owned Files:** `crates/vux-render/src/mono_1bit.rs`
- **Dependencies:** `E1`, `E2`, `E3`, `E5-S1`
- **Traceability:** `FR-09`, `NFR-02`, `NFR-03`, `H1`, `H6`, `V-06`, `ADR-01`, `ADR-03`, `DEF-P2-06`, `DEF-P3-01`
- **Verification Gate:** `cargo test -p vux-render mono_1bit` + `cargo check -p vux-render --target thumbv6m-none-eabi --no-default-features`

```gherkin
Feature: Class 1A Pure-Integer Zero-f64 mono_1bit Backend & Multi-Level 4x4 Bayer Dithering

  Scenario: Pure-integer Q16/Q30 render achieves <= 2.0M weighted ARMv6-M cycles & 0 64-bit DDA inner ops (DEF-P2-06, DEF-P3-01)
    Given a 64-primitive RenderInputQ16 scene (incl. visible table window R_vis = 8) targeting 128x64 OLED VRAM (1,024 B)
    When mono_1bit::render_q16 executes using RenderBspSliceQ30::traverse_q16, flatten_cubic_q16 (L1 fast-path), and strictly i32 8-connected DDA/scanline
    Then AluCycleCounter reports raw ops <= 1,000,000, weighted ARMv6-M cycles <= 2,000,000, and inner_loop_64bit_ops == 0
    And z_buffer_bytes == 0, SRAM working set <= 16,384 B, and crate compiles on thumbv6m-none-eabi --no-default-features with 0 f64 types

  Scenario: Exact multi-level 4x4 Bayer dithering across b_L in {1, 2, 4} & undersized buffer rejection (V-06)
    Given luminance ramps including 0, midtones, and 65535 at b_L in {1, 2, 4} plus an out_buf of 512 B (< 1,024 B)
    When mono_1bit::render_q16 executes
    Then 0 -> 0, 65535 -> 2^(b_L)-1, all 2^(b_L) levels match Theorem 2.3 exact thresholds, PBM (P4) output is valid, and 512 B buffer returns Err(BufferTooSmall { required: 1024, provided: 512 })
```

#### Story E5-S3: Class 1B Golden Oracle `rgb_raster` + Pure-Rust `png_encoder.rs`
- **Owned Files:** `crates/vux-render/src/rgb_raster.rs`, `crates/vux-render/src/png_encoder.rs`
- **Dependencies:** `E1`, `E2`, `E3`, `E5-S1`
- **Traceability:** `FR-09`, `NFR-01`, `NFR-02`, `NFR-04`, `H5`, `H6`, `V-06`, `DEF-P3-08`, `DEF-P4-04`
- **Verification Gate:** `cargo test -p vux-render rgb_raster png_encoder --release`

```gherkin
Feature: Class 1B f64 Golden Oracle Renderer (Incl. PaintStyle/ClosedContour2D/ExtrudedRoundedRect) & Pure-Rust PNG

  Scenario: Theorem 1.1 screen-gradient AA, PaintStyle gradients/clips/patterns & 1000x zoom Hausdorff <= 0.5 px (V-06, H5, DEF-P4-04)
    Given analytical SDF primitives (including ExtrudedRoundedRect pills, ClosedContour2D polygons, LinearGradient/RadialGradient/Pattern PaintStyles, clip_id/mask_id) across z in {0.25..1000} and theta in {0, 45, 75} deg
    When rgb_raster executes camera-relative f64 evaluation + BTF Porter-Duff compositing (0 B Z-buffer)
    Then AA transition width stays 1.0 +/- 0.05 px across gradient slopes {0.05, 1, 3.864, 10}, contour Hausdorff <= 0.5 px at all (z, theta) with Delta_RAM == 0 B, and 1280x720 renders in p95 <= 33.3 ms

  Scenario: Pure-Rust png_encoder.rs matches Python PIL decode bit-for-bit with negative corrupt-input guards (DEF-P3-08)
    Given valid RGBA8 buffers plus invalid mismatched buffer length (len != w*h*4)
    When png_encoder::encode_rgba8 executes with zero external crates
    Then valid PNGs decode identically in Python PIL.Image.open with repeatable SHA-256, and mismatched dimensions return Err(VuxError::InvalidDimension)
```

#### Story E5-S4: Class 2 Continuous Vector Backends (`svg_path`, `plotter_hpgl` FTB Hidden-Line Clip & `canvas2d_js`)
- **Owned Files:** `crates/vux-render/src/svg_path.rs`, `plotter_hpgl.rs`, `canvas2d_js.rs`
- **Dependencies:** `E1`, `E2`, `E3`, `E5-S1`
- **Traceability:** `FR-09`, `NFR-02`, `NFR-04`, `NFR-06`, `H2`, `H6`, `ADR-02`, `DEF-P2-09`
- **Verification Gate:** `cargo test -p vux-render svg_path plotter_hpgl canvas2d_js`

```gherkin
Feature: Class 2 Continuous Vector Export (SVG 2.0, HPGL-2 FTB Clipping & Zero-Raster Canvas2D)

  Scenario: plotter_hpgl FTB BSP hidden-line clipping achieves 0 occluded ink overdraw in <= 20 ms (H6, §2.2)
    Given overlapping planar panels and a curved 3D SDF torus behind an opaque foreground slab
    When plotter_hpgl traverses RenderBspSlice front-to-back clipping background curves against planar occluders and <= 0.5*delta_D curved silhouettes
    Then emitted HPGL-2 (IN;SP;PU;PD;PA;) and 12-bit XY DAC streams have 0 stroke segments intruding into occluded regions beyond 0.5*delta_D, export <= 20 ms, z_buffer_bytes == 0

  Scenario: svg_path and canvas2d_js emit non-empty analytical curves passing zero-raster static banlist (DEF-P2-09)
    Given the 138-spec HTML scene rendered via svg_path and canvas2d_js
    When inspected by XML/SVG validator and the static JS zero-raster banlist
    Then svg_path emits valid SVG 2.0 with non-empty M/L/Q/C/Z paths, <linearGradient>/<radialGradient>/<clipPath> defs, and 0 <image> embeds
    And canvas2d_js emits strictly analytical path calls with 0 occurrences of fillText, strokeText, measureText, .font, drawImage, or putImageData
```

#### Story E5-S5: Class 3 GPU `webgl2_sdf` Backend (`f64 -> f32` Camera Rebasing + GLSL 300 es Slug & 3D SDF OIT)
- **Owned Files:** `crates/vux-render/src/webgl2_sdf.rs`
- **Dependencies:** `E1`, `E2`, `E3`, `E5-S1`
- **Traceability:** `FR-09`, `NFR-02`, `NFR-04`, `H5`, `H6`, `V-02`, `ADR-01`, `ADR-06`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-render webgl2_sdf` + live Playwright Chromium WebGL2 shader compile/render

```gherkin
Feature: Class 3 WebGL2 (GLSL 300 es) Rebased f64->f32 Lengyel/Slug & Portal 3D SDF OIT Backend

  Scenario: CPU f64->f32 camera-relative rebasing & real Chromium WebGL2 GLSL 300 es compilation (V-02, H5)
    Given a 3D glyph and ExtrudedRoundedRect slab at world x = 1024.0 viewed at z in {0.25, 1, 10, 100, 1000} and theta in {0, 45, 75} deg, plus 2,000 primitives packed for WebGL2
    When webgl2_sdf rebases in f64, packs flat f32 buffers, and executes GLSL 300 es shaders live inside headless Chromium/Edge via Playwright
    Then screen-space rebasing drift <= 2.3e-4 px at 1920x1080, 2,000-prim pack <= 2.0 ms, WebGL2 shader compile & program link succeed with 0 GL errors, contour Hausdorff <= 0.5 px across all (z, theta), and frame p99 <= 16.67 ms (>= 60 FPS)

  Scenario: Negative controls for invalid z_near <= 0, NaN camera & absent headless browser (DEF-P4-05)
    Given invalid Camera3D { z_near: 0.0 } or { eye: Vec3 { x: f64::NAN, .. } } AND a test harness probe with simulated missing browser binary
    When webgl2_sdf::render and the browser harness execute
    Then z_near <= 0 returns Err(VuxError::SingularTransform), NaN camera returns Err(VuxError::NonFiniteInput), and an absent browser records explicit status BLOCKED_MISSING_TARGET (never faking a green WebGL2 pass)
```

---

### Epic E6: Target Shims (`vux-thumb-harness`, `vux-wasm-shim`), `vux-cli` & Empirical ADR-01..ADR-08 + Cross-ISA + Playwright + Final Ledger

**Wave:** Wave 3A (`E6-S0` $\to$ `E6-S1` $\to$ `E6-S2` $\to$ parallel `E6-S3` || `E6-S4` || `E6-S5`) + **Wave 4B Terminal Seal (`E6-S6`, strictly after `E7-S3` and `E8-S3`!)** | **Hard Constraints:** Core `vux-cli` `#![forbid(unsafe_code)]`; shims `#![deny(unsafe_code)]` + attribute-only `#[allow(unsafe_code)]` on `#[unsafe(no_mangle)]` (`0` `unsafe {}` blocks); `0` third-party Rust crates.

#### Story E6-S0: Wave 3A-0 Target Shims (`vux-thumb-harness`, `vux-wasm-shim`) & Pre-Stubbed `verify/mod.rs`
- **Owned Files:** `crates/vux-thumb-harness/link.x`, `crates/vux-thumb-harness/src/main.rs`, `crates/vux-wasm-shim/src/lib.rs`, `crates/vux-cli/src/verify/mod.rs` *(pre-stubbed router declaring all verification modules including `whitepaper_bind`)*
- **Dependencies:** `E1`, `E2`, `E3`, `E4`, `E5`
- **Traceability:** `FR-10`, `NFR-01`, `NFR-03`, `ADR-01`, `ADR-03`, `DEF-P3-02`, `DEF-P4-03`
- **Verification Gate:** Linked `rust-lld` ARMv6-M build (`q16_engine` & `softfloat_f64_baseline`) + `wasm32-unknown-unknown` `cdylib` build in Node v24

```gherkin
Feature: Bare-Metal ARMv6-M Linked ELF32 Harness, WASM cdylib Shim & Conflict-Free Verify Router

  Scenario: vux-thumb-harness links cleanly via sysroot rust-lld under BOTH q16_engine and softfloat_f64_baseline (DEF-P3-02)
    Given crates/vux-thumb-harness with 12-line link.x (FLASH 64K / RAM 16K) and 0 unsafe {} blocks
    When cargo rustc -p vux-thumb-harness --target thumbv6m-none-eabi --release -- -C link-arg=-Tcrates/vux-thumb-harness/link.x -C link-arg=--gc-sections runs under --features q16_engine and --features softfloat_f64_baseline
    Then both linked ARMv6-M ELF32 binaries emit valid .text, .rodata, and .symtab sections with real compiler-builtins linked into softfloat_f64_baseline

  Scenario: vux-wasm-shim compiles to wasm32-unknown-unknown cdylib and instantiates in Node.js v24.16.0 (DEF-P3-02)
    Given crates/vux-wasm-shim compiled with --target wasm32-unknown-unknown --release (0 unsafe {} blocks)
    When Node.js v24.16.0 executes WebAssembly.instantiate on vux_wasm_shim.wasm
    Then exported deterministic parity functions execute cleanly returning non-zero SHA-256 digest buffers
```

#### Story E6-S1: Unified `vux` CLI Router (`02_PRD.md` FR-10), `codec_io.rs` & Linked ELF32 `elf_audit.rs`
- **Owned Files:** `crates/vux-cli/src/main.rs`, `crates/vux-cli/src/codec_io.rs`, `crates/vux-cli/src/elf_audit.rs`
- **Dependencies:** `E6-S0`
- **Traceability:** `FR-10`, `NFR-03`, `NFR-07`, `NFR-08`, `DEF-P3-02`, `DEF-P3-05`, `DEF-P3-08`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-cli codec_io elf_audit`

```gherkin
Feature: Reconciled vux CLI, Pure-Rust RFC 8949/8746 CBOR (Stdlib Verifier) & Linked ELF32 Auditor

  Scenario: All canonical 02_PRD.md FR-10 CLI subcommands and aliases execute with strict exit codes (DEF-P3-05)
    Given the compiled vux binary
    When invoked with vux compile, vux render, vux bsp encode, vux bsp decode, vux bsp query, vux bsp project, vux vectorize, and vux verify (plus aliases compile-html, bsp-compress, bsp-query, verify-adrs, verify-all)
    Then every valid invocation exits 0 emitting sorted-key JSON receipts, invalid arguments/files exit 1, and failed verification gates exit 2

  Scenario: Pure-Rust RFC 8949 & RFC 8746 CBOR passes RFC Appendix A vectors + pure-Python stdlib verifier (DEF-P3-08)
    Given canonical float arrays and RFC 8949 Appendix A golden byte vectors
    When codec_io.rs encodes JSON, RFC 8949 array-of-arrays CBOR, RFC 8746 typed-array CBOR, and JUnit XML (with zero hand-rolled DEFLATE/LZ4!)
    Then emitted bytes match RFC 8949 Appendix A verbatim and round-trip 100% identically through a self-contained pure-Python stdlib CBOR decoder (zero uninstalled third-party Python CBOR package!)

  Scenario: Linked ELF32 elf_audit.rs passes q16_engine AND rejects softfloat_f64_baseline negative control (DEF-P3-02, DEF-P4-05)
    Given the two linked ARMv6-M ELF32 binaries produced by E6-S0: q16_engine AND softfloat_f64_baseline (negative control)
    When elf_audit.rs parses both linked ELF32 files
    Then q16_engine reports 0 __rust_alloc and 0 __aeabi_d*/__aeabi_f* DEF symbols with .text+.rodata <= 32,768 B (PASS)
    And softfloat_f64_baseline is actively REJECTED by elf_audit.rs with non-zero detected __aeabi_d* DEF symbols and soft-float .text > 0 (proving the auditor cannot false-green!)
```

#### Story E6-S2: `V-01`–`V-14` Parity Suite, 199-Spec Conformance Suite & Real `x86_64` vs `wasm32` Parity
- **Owned Files:** `crates/vux-cli/src/verify/v01_v14.rs`, `html138.rs`, `cross_isa.rs`
- **Dependencies:** `E6-S1`
- **Traceability:** `FR-10`, `NFR-01`, `NFR-08`, `H1`, `H2`, `V-01`–`V-14`, `DEF-P3-02`
- **Verification Gate:** `vux verify --suite math,html138 --receipt-dir proofs/`

```gherkin
Feature: Formal V-01..V-14 Verification, 199/199 Conformance Suite & Real Cross-ISA SHA-256 Parity

  Scenario: All 14 mathematical gates V-01..V-14 and all 199 HTML/API/SVG/MathML tests pass deterministically
    Given VUX-SPEC-01 §9.2 counterexamples (V-01..V-14) and docs/specs/whatwg_html_elements.json (SHA-256 165b6ad2...0f7e5)
    When verify::v01_v14 and verify::html138 execute across all 5 display classes
    Then 14/14 V-gates PASS and 199/199 conformance IDs (138 T-HTML-* + 7 T-API-* + 26 T-SVG-* + 28 T-MATH-*) PASS with 0 runtime raster or OS-widget fallbacks

  Scenario: Real x86_64 (-O0/-O3) vs vux-wasm-shim (wasm32 in Node v24) bit-identical SHA-256 parity (DEF-P3-02)
    Given identical 100,000-vector math/det_f64/VUXB workloads (seed = 20261127)
    When executed on x86_64 (-O0), x86_64 (-O3), and vux_wasm_shim.wasm inside Node.js v24.16.0
    Then all three output SHA-256 digests match 100.0% bit-for-bit (or record BLOCKED_MISSING_TARGET if target/Node unavailable)
```

#### Story E6-S3: Empirical ADR Runners Part A — `ADR-01`, `ADR-02`, `ADR-03`
- **Owned Files:** `crates/vux-cli/src/verify/adr01_03.rs`
- **Dependencies:** `E6-S2`
- **Traceability:** `ADR-01`, `ADR-02`, `ADR-03`, `H1`, `H5`, `H6`, `DEF-P3-02`, `DEF-P2-05`, `DEF-P2-06`, `DEF-P2-10`
- **Verification Gate:** `vux verify --suite adr --adr 01,02,03 --receipt-dir proofs/adr/`

```gherkin
Feature: Reproducible Empirical ADR-01, ADR-02 & ADR-03 Proof Harnesses

  Scenario: ADR-01 verifies linked ARMv6-M ELF32 <= 32 KB, cross-ISA WASM parity & >= 3x throughput vs idiomatic V8 JS
    Given linked vux-thumb-harness (q16_engine), vux-wasm-shim (Node v24), and >= 1,000,000 warmed-up SDF/BSP ops (median + IQR over 10 runs vs idiomatic V8 JS)
    When verify::adr01_03 executes ADR-01
    Then proofs/adr/adr01_stack_parity.json records linked .text+.rodata <= 32,768 B, 0 alloc/FP DEF symbols, 100% x86_64/wasm32 SHA-256 parity, >= 3.0x Rust-vs-V8 speedup, and 2,000-prim pack <= 2.0 ms

  Scenario: ADR-02 proves Dual IR beats Mesh & Adaptive Quadtree Marching Squares with scale-relative bounds
    Given the 50-primitive canonical scene (including ExtrudedRoundedRect thin pills and superellipsoids at a in {1, 100}) across z in {0.25..1000}, theta in {0, 45, 75} deg
    When verify::adr01_03 executes ADR-02
    Then proofs/adr/adr02_dual_ir.json records Delta_RAM == 0 B & Hausdorff <= 0.5 px (Mesh >= 10x RAM or > 0.5 px), >= 5x fewer Class 2 segments & >= 10x faster extraction than Adaptive Quadtree Marching Squares, and boundary error <= 1e-12*max(1,scale) (exact) / <= 5*a_max*eps_reg (superellipsoids)

  Scenario: ADR-03 proves Q16/Q30 beats linked compiler-builtins soft-float & meets 2.0M ARMv6-M cycle budget
    Given linked vux-thumb-harness q16_engine vs softfloat_f64_baseline and 64-prim 128x64 OLED frame instrumentation
    When verify::adr01_03 executes ADR-03
    Then proofs/adr/adr03_q16_vs_softfloat.json records 100% Theorem 2.4 pass (Legacy Q16 fails), >= 2.0x smaller linked ELF32 .text+.rodata, >= 4.0x fewer weighted cycles, frame <= 2.0e6 weighted cycles & <= 1.0e6 raw ops, and inner_loop_64bit_ops == 0
```

#### Story E6-S4: Empirical ADR Runners Part B — `ADR-04`, `ADR-05`, `ADR-07`
- **Owned Files:** `crates/vux-cli/src/verify/adr04_05_07.rs`
- **Dependencies:** `E6-S2`
- **Traceability:** `ADR-04`, `ADR-05`, `ADR-07`, `H3`, `H4`, `DEF-P3-05`, `DEF-P3-08`, `DEF-P2-11`, `DEF-P2-12`
- **Verification Gate:** `vux verify --suite adr --adr 04,05,07 --receipt-dir proofs/adr/`

```gherkin
Feature: Reproducible Empirical ADR-04, ADR-05 & ADR-07 Proof Harnesses (Real Host C Codecs)

  Scenario: ADR-04 validates stratified Class A (f32/f64), Class B1/B2/B3 & pinned PCA T(15) against real C zlib/lz4/brotli (DEF-P3-08)
    Given reproducible datasets A1/A2/A3 (f32 & f64) and B1/B2/B3 (seed = 20261127) compared against real host C Python zlib/lz4/brotli
    When verify::adr04_05_07 executes ADR-04
    Then proofs/adr/adr04_bsp_families.json records Class A lossless >= 2.5x vs compact JSON / <= 1.35x C lz4/zlib, lossy >= 15% MSE gain vs KD on A1/A2 & <= 3% on A3, query <= 0.5 ms & <= 5% bytes, pinned top-3 PCA T(15) >= 0.80 (n=2000), Class B1/B2 <= 1.05x, and Class B3 K=1 <= max(2 KB, 0.01*raw)

  Scenario: ADR-05 validates Two-Tier BSP exactness, 60 FPS dynamic & K=512 Stiefel rebuilds & portal safety (DEF-P2-11)
    Given 4 canonical UIs, 2 Paterson-Yao scenes, 36 poses incl. s_v==0, K=512 Stiefel orbit over 100 frames, and cyclic/depth-9 portals
    When verify::adr04_05_07 executes ADR-05
    Then proofs/adr/adr05_two_tier_bsp.json records 0 inversions (confirming Direct N-D fails > 0), rho <= 2.5, h <= 64, static <= 50 ms, dynamic <= 2.0 ms (>= 5x faster than full rebuild), live Stiefel K=512 rebuild <= 4.0 ms, and clean cyclic/depth-9 rejection

  Scenario: ADR-07 validates true 0-ULP VUXB across f32 & f64 lossless/lossy vs JSON / RFC 8949 / RFC 8746 CBOR + 10^5 fuzz (DEF-P3-05)
    Given stratified Class A (f32 & f64), Class B1/B2/B3 datasets, and 100,000 VUXB fuzz mutations (incl. 68 B dims & 200 B 34-GB bombs)
    When verify::adr04_05_07 executes ADR-07
    Then proofs/adr/adr07_vuxb_codec.json records 0 ULP mismatches, f32 lossless >= 2.5x JSON & >= 1.3x RFC 8949 CBOR, f64 lossless >= 2.5x JSON & <= 1.05x raw binary (RFC 8949/8746 reported honestly), lossy (eps_rel <= 0.05) >= 3.0x vs BOTH RFC 8949 & RFC 8746 CBOR, Class B1/B2 <= 1.05x vs C zlib/lz4, Class B3 K=1 <= max(2 KB, 0.01*raw), queries <= 5% bytes in <= 0.5 ms, and 0 panics/OOM on 100,000 fuzz mutations
```

#### Story E6-S5: Empirical ADR Runners Part C (`ADR-06`, `ADR-08`) & Live Playwright Chromium WebGL2 Bridge
- **Owned Files:** `crates/vux-cli/src/verify/adr06_08.rs`, `crates/vux-cli/src/verify/playwright_bridge.rs`
- **Dependencies:** `E6-S2`, `E5-S5`
- **Traceability:** `ADR-06`, `ADR-08`, `H5`, `H6`, `DEF-P3-07`, `DEF-P2-07`, `DEF-P2-08`
- **Verification Gate:** `vux verify --suite adr --adr 06,08 --receipt-dir proofs/adr/`

```gherkin
Feature: Reproducible Empirical ADR-06, ADR-08 & Live Headless Chromium/Edge WebGL2 Bridge

  Scenario: ADR-06 validates >= 449 glyphs, linked Class 1A ELF32 ROM budgets (<=12/<=24/<=32 KB), |G|^2 kerning & live WebGL2 Slug (DEF-P3-07)
    Given all >= 449 Tier-1 glyphs in Class 1B f64 & live Playwright Chromium/Edge WebGL2 across z in {0.25..1000}, theta in {0, 45, 75} deg, w in {200..900} vs MSDF & Bitmap atlases
    When verify::adr06_08 executes ADR-06
    Then proofs/adr/adr06_font_modes.json records Hausdorff <= 0.5 px at all (z, theta) with Delta_RAM == 0 B, linked ELF32 .rodata font-core-ascii-ui <= 12 KB (target <= 10 KB), every modular Class 1A profile <= 24 KB, full Mode 1 <= 32 KB, and 0 bold collisions across >= 201,601 pairs

  Scenario: ADR-08 validates 3-workload VuxEquationCanvas ring & dual-metric offline BFOS vectorizer (DEF-P2-07)
    Given 10k clearRect frames, >100k opaque overdraw, >100k non-overlapping/alpha=0.5 strokes, plus 4 test raster images at 1x/10x/100x
    When verify::adr06_08 executes ADR-08
    Then proofs/adr/adr08_canvas_media.json records Delta_RAM == 0 & clearRect <= 10 us, Stage-2 watermark <= 0.75*C_MAX + CanvasRingEviction > 0 (amortized <= 5 us), and offline vectorizer <= 0.5 src-px localization & <= 0.5 viewport-px analytical roughness at 100x zoom
```

#### Story E6-S6 *(Wave 4B — Terminal Immutable Seal)*: $3\times 10^5$ Fuzz, Negative-Controlled Banlist & Final Proof Ledger Seal
- **Owned Files:** `crates/vux-cli/src/verify/fuzz_torture.rs`, `crates/vux-cli/src/verify/ledger.rs`, `proofs/junit.xml`, `proofs/ledger_manifest.json`
- **Dependencies:** `E6-S3`, `E6-S4`, `E6-S5`, **`E7-S3`**, **`E8-S3`** *(Strictly Wave 4B — executes ONLY after Studio Prototype and Whitepaper/Figures are finalized, eliminating all Wave 3/4 races!)*
- **Traceability:** `FR-10`, `NFR-05`, `NFR-06`, `NFR-07`, `NFR-08`, `DEF-P3-02`, `DEF-P3-08`, `DEF-P4-03`, `DEF-P4-05`
- **Verification Gate:** `vux verify --suite all --receipt-dir proofs/` (exit `0`)

```gherkin
Feature: Wave 4B Adversarial Torture, 300k Fuzz, Negative-Controlled Static Banlist & Single Final Ledger Seal

  Scenario: Complete NFR-06 torture matrix and 300,000 deterministic fuzz inputs pass with 0 panics/UB/OOM (DEF-P2-09)
    Given 100,000 mutations each for VUXB, vux-html, and vux-math/vux-font (seed = 20261127)
    When verify::fuzz_torture executes every torture case
    Then 0 panics, 0 UB, 0 OOM, and 0 unhandled NaN/Inf propagations occur, writing proofs/nfr06_security_fuzz.json

  Scenario: Static safety & zero-raster banlist proves BOTH clean workspace pass AND injected-violation rejection (DEF-P3-02, DEF-P4-05)
    Given all 6 core crates, 2 shims, canvas2d_js output, finalized studio/vectorux_3d_prototype.html, PLUS negative-control temp fixtures injecting ctx.fillText("x"), ctx.drawImage(...), and an unsafe {} block
    When verify::ledger runs the static Rust safety & JS zero-raster banlist auditor
    Then the real workspace passes with 0 external crates, #![forbid(unsafe_code)] on all 6 core crates, #![deny(unsafe_code)] + 0 unsafe {} blocks on the 2 shims, and 0 forbidden JS tokens
    And each negative-control injected fixture is actively rejected with exit code 2 (proving zero false-green linting!)

  Scenario: Single final deterministic ledger seal indexes all receipts, Studio proof & Whitepaper SVG figures (DEF-P3-08, DEF-P4-03)
    Given finalized receipts in proofs/ and proofs/adr/, proofs/e7_studio_playwright.json, proofs/e8_whitepaper_audit.json, and docs/whitepaper/figures/*.svg
    When verify::ledger seals proofs/junit.xml and proofs/ledger_manifest.json across two back-to-back runs
    Then deterministic_payload_sha256 excludes timestamp_utc & wall_clock_ms and matches 100.0% identically across both runs, and git status confirms 0 transient markdown files inside the repo
```

---

### Epic E7: Interactive Cinematic 3D Visual Prototype Artifact (`studio/vectorux_3d_prototype.html`)

**Wave:** Wave 4A-1 (Parallel with `E8-S1..S2`, strictly AFTER `E1`..`E5` and `E6-S5`; gated by Pre-Implementation Visual Review Gate before promotion to `studio/`) | **Deliverable:** Standalone zero-dependency HTML/WebGL2 visual prototype.

#### Story E7-S1: Pre-Implementation Standalone 4-Workspace Visual Prototype Artifact
- **Owned Files:** Artifact `vectorux_3d_prototype.html` $\to$ promoted to `studio/vectorux_3d_prototype.html` upon visual sign-off
- **Dependencies:** `E3`, `E4`, `E5-S1`..`E5-S5`, `E6-S5` *(Complete upstream edges — `DEF-P4-03` fixed!)*
- **Traceability:** `FR-11`, `NFR-02`, `NFR-04`, `H5`, `H6`, `DEF-P4-05`
- **Verification Gate:** Pre-Implementation Visual Review Gate + Playwright automated offline WebGL2 & Hausdorff telemetry audit

```gherkin
Feature: Standalone Zero-Dependency 4-Workspace Interactive VectorUX 3D Studio Prototype

  Scenario: All 4 workspaces render offline with live 0.25x-1000x zoom, 0-75 deg tilt & Hausdorff <= 0.5 px (DEF-P4-05)
    Given vectorux_3d_prototype.html opened in headless Chromium/Edge with all external network requests intercepted and aborted
    When Playwright activates all 4 workspaces (HTML-to-3D Sandbox, N-D VUXB Stiefel Explorer, 7-Backend Inspector, A11y & Proof Panel) and drives zoom = 1000x and tilt = 75 deg
    Then 0 failed network requests, 0 JS console errors, and 0 WebGL errors occur
    And live WebGL2 frame timing achieves p99 <= 16.67 ms (>= 60 FPS) with Studio analytical contour Hausdorff error <= 0.5 px at z = 1000x, theta = 75 deg

  Scenario: Negative controls for malformed HTML editor input and rapid viewport resize (DEF-P4-05)
    Given malformed HTML "<div style='width:1e309'><input type='foo'><svg><use href='#self' id='self'/></svg>" pasted into Workspace 1 and rapid viewport resize 1440x900 -> 320x240 -> 0x0 -> 1280x720
    When Playwright triggers live recompile and resize events
    Then Workspace 1 displays structured VuxDiagnostic badges cleanly with 0 uncaught exceptions and recovers full WebGL2 rendering upon returning to 1280x720
```

#### Story E7-S2: Offscreen Semantic ARIA Mirror, Focus Trap, Live IME/Clipboard Bridge & Sandboxed File Trigger
- **Owned Files:** Embedded in `vectorux_3d_prototype.html` / `studio/vectorux_3d_prototype.html`
- **Dependencies:** `E7-S1`
- **Traceability:** `FR-04`, `FR-05`, `FR-11`, `NFR-05`, `NFR-06`, `DEF-P2-08`, `DEF-P4-08`
- **Verification Gate:** Playwright keyboard/ARIA/IME/file-sandbox E2E automation suite

```gherkin
Feature: Studio Accessible Offscreen ARIA Mirror, Focus Trapping & Sandboxed File/IME Bridges

  Scenario: Keyboard Tab focus trapping, clamped WCAG AA/AAA toggle, IME composition & synchronized #vux-aria-mirror
    Given vectorux_3d_prototype.html running in headless Chromium/Edge via Playwright
    When Playwright dispatches Tab/Shift+Tab, opens a 3D modal <dialog>, dispatches compositionstart/compositionupdate/compositionend ("にほんご") into a 3D vector text field, and toggles AAA high-contrast theme
    Then keyboard focus stays strictly trapped inside the open modal <dialog>, #vux-aria-mirror reflects 1:1 VuxAriaTree roles/states/IME text, and clamped WCAG contrast readout displays >= 4.5:1 (AA) and >= 7.0:1 (AAA)
```

#### Story E7-S3: Multi-Cluster Pixel Proof, Literal BBox Spatial Alignment, Hidden File-Input Guard & Promotion to `studio/`
- **Owned Files:** `studio/vectorux_3d_prototype.html`, `proofs/e7_studio_playwright.json`
- **Dependencies:** `E7-S1`, `E7-S2`
- **Traceability:** `FR-11`, `NFR-05`, `NFR-06`, `DEF-P4-05`, `DEF-P4-08`
- **Verification Gate:** Playwright screenshot + literal pixel-coordinate & color-cluster audit + static JS banlist check

```gherkin
Feature: Non-Vacuous Visual Spatial Proof, Hidden File-Input BBox Audit & Static Zero-Raster Gate

  Scenario: Literal pixel-coordinate layout, multi-cluster WebGL2 pixel output & hidden file-input bbox pass (DEF-P4-05, DEF-P4-08)
    Given studio/vectorux_3d_prototype.html rendered in Playwright at 1280x720
    When Playwright inspects DOM bounding boxes and reads back rendered WebGL2 RGBA framebuffer pixels
    Then sidebar controls reside strictly in their designated horizontal half with 0 overlapping HUD rects, WebGL2 viewport pixels contain >= 4 distinct OKLCH luminance clusters (variance > 0, never a 1-color solid error quad!)
    And the exempted hidden <input type="file"> permission trigger satisfies rect.width <= 1 && rect.height <= 1 (or lies strictly outside the 3D canvas bounding box), and static JS banlist reports 0 forbidden tokens, writing proofs/e7_studio_playwright.json
```

---

### Epic E8: Publication-Grade Scientific Whitepaper (`docs/whitepaper/VECTORUX_WHITEPAPER.md`) Bound to `proofs/` Receipts

**Wave:** Wave 4A-2 (Parallel with `E7`, strictly AFTER `E6-S2..S5`; `E8-S3` feeds into Wave 4B `E6-S6` final seal) | **Deliverable:** `docs/whitepaper/VECTORUX_WHITEPAPER.md` + native analytical `docs/whitepaper/figures/*.svg`.

#### Story E8-S1: Formal Scientific Manuscript Authoring with Tagged Proof-Binding Placeholders
- **Owned Files:** `docs/whitepaper/VECTORUX_WHITEPAPER.md`
- **Dependencies:** `E6-S3`, `E6-S4`, `E6-S5`
- **Traceability:** `FR-12`, `NFR-08`, `H1`–`H6`, `ADR-01`–`ADR-08`, `DEF-P4-05`
- **Verification Gate:** Structural, citation & machine-tagged claim density audit (`>= 40` proof-bound claims)

```gherkin
Feature: Publication-Grade Scientific Whitepaper with Machine-Verifiable Proof Bindings

  Scenario: Manuscript embeds >= 40 machine-tagged quantitative claims and all 12 formal theorem citations (DEF-P4-05)
    Given finalized receipts in proofs/ and proofs/adr/adr01..adr08.json
    When docs/whitepaper/VECTORUX_WHITEPAPER.md is audited for structure and claim provenance
    Then it cites all formal theorems (1.1, 2.1-2.4, 3.2, 4.1-4.5, 5.1-5.2), documents honest Shannon-floor and photographic-vectorization boundaries, contains >= 25 primary literature citations matching VUX-SPEC-01 §10, and embeds >= 40 machine-parseable proof-bound metric citations linked to proofs/*.json with 0 untagged hand-edited ADR numbers
```

#### Story E8-S2: Native Analytical SVG Figure Generation via `vux-render::svg_path`
- **Owned Files:** `docs/whitepaper/figures/*.svg`
- **Dependencies:** `E5-S4`, `E6-S3`, `E6-S4`, `E6-S5`
- **Traceability:** `FR-12`, `NFR-04`, `H4`, `H5`, `H6`, `DEF-P4-05`
- **Verification Gate:** XML/SVG non-empty analytical path & coordinate parity check against `proofs/*.json`

```gherkin
Feature: Non-Empty Zero-Raster Analytical SVG Scientific Figures Rendered by VectorUX

  Scenario: All 5 whitepaper SVG figures contain verified non-empty vector curves matching proofs/*.json (DEF-P4-05)
    Given immutable JSON series in proofs/adr/adr01..adr08.json and proofs/v01_v14.json
    When vux-cli invokes vux-render::svg_path to generate 5 figures (Rate-Distortion, Hausdorff vs Zoom/Tilt, Q16-vs-f64 Error Envelope, ARMv6-M Flash/Cycles, Two-Tier BSP Latency)
    Then every .svg parses as valid XML containing 0 <image> elements, >= 10 non-degenerate <path>/<polyline> data elements with finite coordinates matching the underlying proofs/*.json series within <= 1e-4 relative tolerance, and deterministic repeatable SHA-256 digests
```

#### Story E8-S3: Programmatic Whitepaper-to-Proof-Ledger Binding Auditor (with Negative Mutation Control)
- **Owned Files:** `crates/vux-cli/src/verify/whitepaper_bind.rs`, `proofs/e8_whitepaper_audit.json` *(modifies strictly its own pre-stubbed file declared in `E6-S0`'s `verify/mod.rs` — zero Wave 4 conflict!)*
- **Dependencies:** `E8-S1`, `E8-S2`, `E7-S3`
- **Traceability:** `FR-12`, `NFR-07`, `NFR-08`, `DEF-P4-03`, `DEF-P4-05`
- **Verification Gate:** `cargo test -p vux-cli whitepaper_bind` + `vux verify --suite all --receipt-dir proofs/`

```gherkin
Feature: Programmatic Whitepaper Binding Verification with Mandatory Minimum Claim Floor & Mutation Test

  Scenario: Auditor verifies >= 40 bound claims & 100% ADR status match with 0 drift (DEF-P4-05)
    Given docs/whitepaper/VECTORUX_WHITEPAPER.md, docs/whitepaper/figures/*.svg, and proofs/**/*.json
    When verify::whitepaper_bind executes
    Then parsed_claim_count >= 40, matched_claim_count == parsed_claim_count (100.0% verbatim match to JSON receipts), all 8 ADR verdicts match proofs/adr/adr01..adr08.json, and proofs/e8_whitepaper_audit.json is written

  Scenario: Negative 1-digit mutation control proves whitepaper_bind cannot false-green (DEF-P4-05)
    Given an in-memory mutated copy of VECTORUX_WHITEPAPER.md where one bound numeric claim is perturbed by +0.01 (or one ADR verdict flipped)
    When verify::whitepaper_bind audits the mutated manuscript
    Then the auditor fails deterministically with mismatch_count == 1 and exit code 2
```

---

## 3. Complete 138-Spec HTML-to-VectorUX 3D Equation Matrix (`w1`..`w5`)

### 3.0 Unified Mathematical, Coordinate-System & Physics Legend (`DEF-P4-02` Remediated)

- **Global Right-Handed Coordinate Polarity (`+X RIGHT`, `+Y UP`, `+Z TOWARD VIEWER`):** Frozen uniformly across world space, `vux-font` em-space ($y \in [-0.20, +0.80]$), HTML flow line progression ($y_{\text{pen}}$ **decreases** by $\Delta y_{\text{line}}$ on each new line!), `<sub>`/`<sup>`/`<rt>`/`<msub>`/`<msup>`, and MathML baselines.
- **Z-Layer Convention:** Every visible element box solves into half-extents $\mathbf{b} = (b_x, b_y, h_z) = (w/2, h/2, t/2)$ centered at $\mathbf{c} = (x_c, y_c, z_c)$ with canonical layer progression $z_c = z_{\text{parent}} + \Delta z_{\text{elem}}$ (default planar step $\Delta z_0 = 0.01\text{ m}$; Top-Layer modal/popover slab $z_{\text{top}} = z_{\max} + 0.10 + 0.01 \cdot \text{layer\_order}$).
- **Canonical SDF & Curve Primitives (`VUX-SPEC-01` §4–§5 & Synchronized `VUX-SPEC-03` §3.1.4):**
  - *2D Rounded Rectangle:* $f_{\text{rbox},2\text{D}}(\mathbf{p}_{xy}; \mathbf{b}_{xy}, r_{xy}) = \lVert\max(\mathbf{q}_{xy}, \mathbf{0})\rVert_2 + \min(\max(q_x, q_y), 0) - r_{xy}$, where $\mathbf{q}_{xy} = |\mathbf{p}_{xy}| - (\mathbf{b}_{xy} - r_{xy}\mathbf{1})$ with mandatory guard $0 \le r_{xy} \le \min(b_x, b_y)$.
  - *Thin 3D Extruded Rounded UI Slab (`ExtrudedRoundedRect` — eliminates thin-pill collapse!):*
    $$f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b) \triangleq f_{\text{extrude}}\!\big(f_{\text{rbox},2\text{D}}(\mathbf{p}_{xy}; \mathbf{b}_{xy}, r_{xy}),\; p_z;\; h_z,\; r_b\big)$$
    with mandatory guards $0 \le r_{xy} \le \min(b_x, b_y)$ and $0 \le r_b \le \min(h_z, r_{xy})$, where $f_{\text{extrude}}(f_{2\text{D}}, p_z; h_z, r_b) = \min(\max(w_x, w_y), 0) + \lVert\max(\mathbf{w}, \mathbf{0})\rVert_2 - r_b$ and $\mathbf{w} = (f_{2\text{D}} + r_b, |p_z| - (h_z - r_b))$.
  - *Isotropic 3D Rounded Box (`RoundedBox`, volumetric cubes/blocks only):* $f_{\text{rbox}}(\mathbf{p}; \mathbf{b}, r) = \lVert\max(\mathbf{q}, \mathbf{0})\rVert_2 + \min(\max_i q_i, 0) - r$, where $\mathbf{q} = |\mathbf{p}| - (\mathbf{b} - r\mathbf{1})$ with strict guard $0 \le r \le \min(b_x, b_y, b_z)$.
  - *Guarded 3D Capsule (`Capsule`):* $f_{\text{cap}}(\mathbf{p}; \mathbf{a}, \mathbf{b}, r) = \lVert\mathbf{p} - \mathbf{a} - h(\mathbf{b}-\mathbf{a})\rVert_2 - r$, where $h = 0$ if $\lVert\mathbf{b}-\mathbf{a}\rVert_2^2 \le \varepsilon_0^2$ else $\operatorname{clamp}(\frac{(\mathbf{p}-\mathbf{a})\cdot(\mathbf{b}-\mathbf{a})}{\lVert\mathbf{b}-\mathbf{a}\rVert_2^2}, 0, 1)$ (zero `0/0` NaN when $\mathbf{a} = \mathbf{b}$!).
  - *Torus (`Torus`):* $f_{\text{torus}}(\mathbf{p}; R, r) = \lVert(\sqrt{p_x^2 + p_y^2} - R, p_z)\rVert_2 - r$ ($0 < r \le R$).
  - *Typography (`vux-font`):* $f_{\text{glyph}}(\mathbf{p}; s, w, \psi, d)$ via Mode 1 Minkowski capsule union $\min_m d(\mathbf{p}, \gamma_m) - r$ (all classes) or Mode 2 Multi-Master closed quadratic Bézier $\mathbf{B}_2(t)$ + strict half-open winding / Slug ray-winding (Class 1B/2/3), scaled by pullback $\sigma_{\min}(M_{\text{typo}}) = \min(s\sigma_{\min}(S_\psi), d)$ for $d > 0$ (or $s\sigma_{\min}(S_\psi)$ when $d = 0$).
  - *CSG Composition:* Scalar SDF unions strictly use **$\min(f_A, f_B)$** (or $C^1$ guarded $s_{\min}^{(2)}(a, b; k)$); NEVER arithmetic summation $\sum_k f_k$ or set-union `∪` on scalar SDFs!
- **Kinematics & Non-Negative Bounds (`VUX-SPEC-01` §7.1 Theorem 5.1, `DEF-P4-02`):**
  - Canonical presets: **Snappy Tap** ($\omega_0=28, \zeta=0.85$ on signed position/elevation $\Delta z$), **Critically Damped Reveal/Scale/Radius** ($\omega_0=18$–$28, \zeta=1.0$, monotonically non-negative!), **Focus/Hover Lift** ($\omega_0=24, \zeta=0.90$ on signed $\Delta z$), **Tactile Slider/Thumb** ($\omega_0=32, \zeta=0.78$ on signed position $x(t)$ clamped to track $[x_{\min}, x_{\max}]$), **Top-Layer Modal Rise** ($\omega_0=20, \zeta=1.0$).
  - *Mandatory Non-Negative Guard:* Any radius, box extent, opacity, or scale driven by a spring MUST use $\zeta \ge 1.0$ AND apply explicit clamping (`r = max(0.0, r(t))`, `scale = max(1e-4, s(t))`, `opacity = clamp(alpha(t), 0.0, 1.0)`). Indeterminate periodic animations (e.g., `<progress>`) use a bounded phase oscillator $p(\tau) = \frac{1}{2}(1 - \cos(\omega_{\text{ind}}\tau))$ (or `SpringStepperQ30::new_precomputed(phi, u32::MAX)` cyclic mode), never overflowing `ceil(+Inf/dt) as u32`.

---

### 3.1 Submodule `w1_document_meta.rs` — Document Root, Metadata, Styling, Scripting, Templates & Custom Elements (12 Elements)

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<html>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Html)` | Root world frame $\mathbf{T}_{\text{root}} = I_4$; viewport frustum $[0, W] \times [0, H] \times [z_{\text{near}}, z_{\text{far}}]$; background slab $f_{\text{slab}}(\mathbf{p}; (W/2, H/2), 0, \epsilon_z, 0)$ at $z = 0$ ($\mathcal{T}_{3\text{D}}^{\text{static}}$ root); returns `ChildControl::Descend`. | Static root container (no spring); viewport resize triggers deterministic re-layout. ARIA: `role="document"` (root `VuxAriaNode`, carries `lang`, `dir`). | `T-HTML-W1-001` |
| `<head>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Head)` | Non-visual metadata graph node ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$); compiles child metadata, style, and base URI registries into `CompileContext`; returns `ChildControl::SkipChildren`. | Static metadata container (no spring). ARIA: `role="none"` (non-rendered metadata branch). | `T-HTML-W1-002` |
| `<title>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Title)` | Non-visual in main scene ($z = \emptyset$, returns `SkipChildren`); optional Class 0/3 window-chrome glyph run $f_{\text{glyph}}(\mathbf{p}; s_{\text{chr}}, 600, 0, 0)$ via `vux-font`. | Static text sink; updates document title string atomically on mutation. ARIA: sets root `VuxAriaNode.name` (`document.title`). | `T-HTML-W1-003` |
| `<base>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Base)` | Non-visual URI resolution anchor ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); freezes canonical base URL/target for `<a>`, `<form>`, `<area>`, `<img>`, `<iframe>`. | Static immutable context binding (no spring). ARIA: `role="none"`. | `T-HTML-W1-004` |
| `<link>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Link)` | Non-visual resource descriptor ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); `rel="stylesheet"` injects `VUX-CSS-3D` rules; `rel="icon"` binds `VuxImageAsset` badge. | Static link loader (offline deterministic registry, zero raster fetch). ARIA: `role="none"`. | `T-HTML-W1-005` |
| `<meta>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Meta)` | Non-visual pragma/metadata tuple ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); `name="viewport"` configures `ViewportSpec` scale; `name="color-scheme"` sets OKLCH theme polarity. | Static configuration directive (no spring). ARIA: `role="none"`. | `T-HTML-W1-006` |
| `<style>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Style)` | Non-visual constraint sheet ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); compiles CSS rules into `VUX-CSS-3D` `ComputedStyle3D` constraints (emitting `UnsupportedCssProperty` out-of-subset). | Static cascade update; style mutations trigger deterministic re-solve of affected `RenderPrimitive` params. ARIA: `role="none"`. | `T-HTML-W1-007` |
| `<script>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Script)` | Non-visual execution unit ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); compiles headless declarative event/state-tick rules in Rust or binds Class 3 Studio host JS hook. | Deterministic frame-tick FSM driving `SpringState` targets and DOM attribute mutations. ARIA: `role="none"`. | `T-HTML-W1-008` |
| `<noscript>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Noscript)` | Conditional subtree: returns `SkipChildren` ($\mathcal{G}_{\text{EQ}} = \emptyset$) when script runner enabled; when disabled, returns `Descend` as transparent flow container at $z = z_{\text{parent}}$. | Static conditional branch (no spring). ARIA: `role="none"` when inert; transparent children when active. | `T-HTML-W1-009` |
| `<template>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Template)` | Inert immutable Equation-DAG fragment (`z = ∅`, returns `SkipChildren` until cloned); stores reusable parametric/SDF subgraph hashed for zero-copy DAG instancing. | Static blueprint; instantiation clones DOM semantics + shares immutable equation subgraphs (guarded against `CyclicReference`). ARIA: `role="none"` while inert. | `T-HTML-W1-010` |
| `<slot>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::Slot)` | Shadow-tree projection aperture: affine frame $\mathbf{T}_{\text{slot}}$ projecting assigned light-DOM children into parent 3D box at $z = z_{\text{parent}} + \Delta z_{\text{slot}}$ (or fallback children if unassigned); cycle-guarded. | Static projection routing; slot assignment changes trigger deterministic subtree re-layout. ARIA: `role="none"` (transparent semantic composition). | `T-HTML-W1-011` |
| `<autonomous-custom-element>` | `w1_document_meta` / `VuxElementKind::Html(HtmlTag::AutonomousCustomElement)` | Author-defined element (validated hyphenated tag): default slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ + optional custom VUX-EQ parametric/SDF descriptor + shadow `<slot>` composition at $z = z_{\text{parent}} + \Delta z_{\text{css}}$. | Author-bound spring-damper $(\omega_0, \zeta)$ & custom FSM via internal state map; defaults to `Static`. ARIA: author custom role or `role="generic"`. | `T-HTML-W1-012` |

---

### 3.2 Submodule `w2_sections_text.rs` — Body, Landmarks, Headings, Flow, Lists, Inline Typography, BiDi, Ruby & Edits (62 Elements)

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<body>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Body)` | Primary 3D document slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ (`ExtrudedRoundedRect`) + parametric border loop (4 lines + 4 rational quarter-arcs $\mathbf{R}_2(t), w_1=\frac{\sqrt{2}}{2}$) at $z = \Delta z_0$ ($\mathcal{T}_{3\text{D}}^{\text{static}}$). | Scroll-offset spring $(\omega_0=22, \zeta=1.0)$ for smooth deterministic viewport scrolling. ARIA: `role="generic"` (inherits root document landmark). | `T-HTML-W2-001` |
| `<article>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Article)` | Self-contained elevated 3D card slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ with bevel border $\mathbf{R}_2(t)$ at $z = z_{\text{parent}} + 2\Delta z_0$ ($\mathcal{T}_{3\text{D}}^{\text{static}}$). | Optional focus-within elevation lift $\Delta z(t)$ via $(\omega_0=24, \zeta=0.90)$; else static. ARIA: `role="article"`. | `T-HTML-W2-002` |
| `<section>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Section)` | Volumetric section slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ + optional divider line $\mathbf{L}(t)$ at $z = z_{\text{parent}} + \Delta z_0$. | Static layout container (no spring). ARIA: `role="region"` (when accessible name present) else `role="generic"`. | `T-HTML-W2-003` |
| `<nav>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Nav)` | Raised navigation rail slab $f_{\text{slab}}$ + edge hairline capsule $f_{\text{cap}}$ at $z = z_{\text{parent}} + 2\Delta z_0$. | Roving-focus indicator pill slides along active link via $(\omega_0=28, \zeta=0.90)$ clamped to nav rail bounds. ARIA: `role="navigation"`. | `T-HTML-W2-004` |
| `<aside>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Aside)` | Tangential sidebar 3D slab $f_{\text{slab}}$ + vertical separator capsule $f_{\text{cap}}$ at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Static sidebar (or drawer slide via $(\omega_0=18, \zeta=1.0)$ when CSS-transformed). ARIA: `role="complementary"`. | `T-HTML-W2-005` |
| `<header>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Header)` | Top-band volumetric slab $f_{\text{slab}}$ + bottom rule $\mathbf{L}(t)$ at $z = z_{\text{parent}} + 2\Delta z_0$. | Static landmark bar (no spring). ARIA: `role="banner"` (top-level) else `role="generic"`. | `T-HTML-W2-006` |
| `<footer>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Footer)` | Bottom-band volumetric slab $f_{\text{slab}}$ + top rule $\mathbf{L}(t)$ at $z = z_{\text{parent}} + \Delta z_0$. | Static landmark bar (no spring). ARIA: `role="contentinfo"` (top-level) else `role="generic"`. | `T-HTML-W2-007` |
| `<main>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Main)` | Dominant flow viewport slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + \Delta z_0$ ($\mathcal{T}_{3\text{D}}^{\text{static}}$). | Static dominant region (no spring). ARIA: `role="main"`. | `T-HTML-W2-008` |
| `<address>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Address)` | Flow block slab $f_{\text{slab}}$ carrying slanted `vux-font` glyph run $f_{\text{glyph}}(\mathbf{p}; s, 400, \psi=0.21\text{ rad}, d)$ at $z = z_{\text{parent}} + \Delta z_0$. | Static contact block (no spring). ARIA: `role="group"` (HTML-AAM contact landmark). | `T-HTML-W2-009` |
| `<hgroup>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Hgroup)` | Grouped heading vertical-stack slab $f_{\text{slab}}$ coupling primary heading + subtitle baselines at $z = z_{\text{parent}} + \Delta z_0$. | Static heading stack (no spring). ARIA: `role="group"`. | `T-HTML-W2-010` |
| `<search>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Search)` | Elevated search landmark frame $f_{\text{slab}}$ at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Focus-within border elevation via $(\omega_0=24, \zeta=0.90)$. ARIA: `role="search"`. | `T-HTML-W2-011` |
| `<h1>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H1)` | Extruded 3D display heading glyph run $f_{\text{glyph}}(\mathbf{p}; 2.0\text{ em}, 700, 0, d_1=0.06)$ with $K=8$ bandwise kerning at $z = z_{\text{parent}} + 2.5\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="1"`. | `T-HTML-W2-012` |
| `<h2>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H2)` | Extruded 3D heading glyph run $f_{\text{glyph}}(\mathbf{p}; 1.5\text{ em}, 700, 0, d_2=0.045)$ at $z = z_{\text{parent}} + 2.2\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="2"`. | `T-HTML-W2-013` |
| `<h3>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H3)` | Extruded 3D heading glyph run $f_{\text{glyph}}(\mathbf{p}; 1.17\text{ em}, 700, 0, d_3=0.035)$ at $z = z_{\text{parent}} + 2.0\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="3"`. | `T-HTML-W2-014` |
| `<h4>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H4)` | Extruded 3D heading glyph run $f_{\text{glyph}}(\mathbf{p}; 1.0\text{ em}, 700, 0, d_4=0.025)$ at $z = z_{\text{parent}} + 1.8\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="4"`. | `T-HTML-W2-015` |
| `<h5>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H5)` | Extruded 3D heading glyph run $f_{\text{glyph}}(\mathbf{p}; 0.83\text{ em}, 700, 0, d_5=0.020)$ at $z = z_{\text{parent}} + 1.6\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="5"`. | `T-HTML-W2-016` |
| `<h6>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::H6)` | Extruded 3D heading glyph run $f_{\text{glyph}}(\mathbf{p}; 0.67\text{ em}, 700, 0, d_6=0.015)$ at $z = z_{\text{parent}} + 1.4\Delta z_0$. | Static heading (no spring). ARIA: `role="heading"`, `aria-level="6"`. | `T-HTML-W2-017` |
| `<div>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Div)` | Generic 3D layout slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ (or transparent frame when fill/border alpha $= 0$) + parametric border $\mathbf{L}/\mathbf{R}_2$ at $z = z_{\text{parent}} + \Delta z_{\text{css}}$. | Static container (or `contenteditable`/`draggable`/`popover` dynamic slab when attributed). ARIA: `role="generic"`. | `T-HTML-W2-018` |
| `<p>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::P)` | Flow paragraph block containing wrapped multi-line `vux-font` SoA runs $f_{\text{glyph}}(\mathbf{p}; 1.0\text{ em}, 400, 0, d_{\text{text}})$ stepping downward ($-\Delta y = -1.4 s$ in `+Y UP`) at $z = z_{\text{parent}} + \Delta z_0$. | Static text block (supports text-selection highlight slab `f_slab` on drag). ARIA: `role="paragraph"`. | `T-HTML-W2-019` |
| `<hr>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Hr)` | Horizontal thematic 3D rod capsule $f_{\text{cap}}(\mathbf{p}; \mathbf{a}_L, \mathbf{a}_R, r_{\text{hr}})$ with centerline $\mathbf{L}(t)$ ($r_{\text{hr}} = 0.05\text{ em}$, `zero_thickness_cull = false` so NEVER dropped at $s_v=0$!) at $z = z_{\text{parent}} + \Delta z_0$. | Static separator (no spring). ARIA: `role="separator"`, `aria-orientation="horizontal"`. | `T-HTML-W2-020` |
| `<pre>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Pre)` | Recessed monospace code slab $f_{\text{slab}}$ + whitespace-preserving fixed-advance `vux-font` runs ($A_g \equiv 0.60\text{ em}$, kerning disabled) at $z = z_{\text{parent}} + \Delta z_0$. | Horizontal overflow scroll spring $(\omega_0=22, \zeta=1.0)$. ARIA: `role="generic"` (preserves literal whitespace). | `T-HTML-W2-021` |
| `<blockquote>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Blockquote)` | Indented 3D quote container $f_{\text{slab}}$ + left vertical accent bar capsule $f_{\text{cap}}(\mathbf{p}; \mathbf{a}_{\text{top}}, \mathbf{a}_{\text{bot}}, r_q)$ at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Static quotation block (no spring). ARIA: `role="blockquote"`. | `T-HTML-W2-022` |
| `<ol>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Ol)` | Ordered vertical-stack container $f_{\text{slab}}$ maintaining signed deterministic integer counter (`start`, `reversed` incl. negative runs `-5,-6,-7`, decimal/roman/alpha formatter) at $z = z_{\text{parent}} + \Delta z_0$. | Static list container (no spring). ARIA: `role="list"`. | `T-HTML-W2-023` |
| `<ul>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Ul)` | Unordered vertical-stack container $f_{\text{slab}}$ assigning nesting-depth bullet geometry (disc/ring/square) at $z = z_{\text{parent}} + \Delta z_0$. | Static list container (no spring). ARIA: `role="list"`. | `T-HTML-W2-024` |
| `<menu>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Menu)` | Toolbar/command-list 3D panel $f_{\text{slab}}$ arranging child command items horizontally/vertically at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Keyboard roving-focus highlight spring $(\omega_0=28, \zeta=0.90)$. ARIA: `role="list"` (or `role="menu"` when explicit). | `T-HTML-W2-025` |
| `<li>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Li)` | List-item flow slab $f_{\text{slab}}$ + analytical 3D marker: sphere $f_{\text{sphere}}(\mathbf{p}-\mathbf{c}_m; r_m)$ (disc), torus $f_{\text{torus}}$ (circle), `f_slab` (square), or ordinal `vux-font` numeral at $z = z_{\text{parent}} + \Delta z_0$. | Static item (inherits interactive lift if inside command `<menu>`). ARIA: `role="listitem"`. | `T-HTML-W2-026` |
| `<dl>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Dl)` | Two-column/stacked association-list container $f_{\text{slab}}$ aligning `<dt>`/`<dd>` name-value pairs at $z = z_{\text{parent}} + \Delta z_0$. | Static association container (no spring). ARIA: `role="list"` / description list group. | `T-HTML-W2-027` |
| `<dt>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Dt)` | Term header run $f_{\text{glyph}}(\mathbf{p}; 1.0\text{ em}, 600, 0, d_{\text{dt}})$ anchored at left margin at $z = z_{\text{parent}} + 1.2\Delta z_0$. | Static term label (no spring). ARIA: `role="term"`. | `T-HTML-W2-028` |
| `<dd>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Dd)` | Indented description flow block ($\Delta x = +2.0\text{ em}$) $f_{\text{slab}}$ + child glyph runs at $z = z_{\text{parent}} + \Delta z_0$. | Static definition block (no spring). ARIA: `role="definition"`. | `T-HTML-W2-029` |
| `<figure>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Figure)` | Elevated 3D exhibition frame $f_{\text{slab}}$ enclosing `VuxImageAsset`/`<svg>`/`<math>`/`<table>` + optional `<figcaption>` at $z = z_{\text{parent}} + 2\Delta z_0$. | Optional hover frame elevation $\Delta z$ via $(\omega_0=24, \zeta=0.90)$. ARIA: `role="figure"` (labelled by `<figcaption>`). | `T-HTML-W2-030` |
| `<figcaption>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Figcaption)` | Caption glyph run $f_{\text{glyph}}(\mathbf{p}; 0.88\text{ em}, 400, 0.14\text{ rad}, d)$ anchored to top/bottom edge of parent `<figure>` at $z = z_{\text{parent}} + \Delta z_0$. | Static caption (no spring). ARIA: `role="caption"` (populates parent `<figure>` accessible name). | `T-HTML-W2-031` |
| `<a>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::A)` | Interactive inline/block hyperlink: glyph run $f_{\text{glyph}}$ + analytical underline capsule $f_{\text{cap}}(\mathbf{p}; \mathbf{a}_L, \mathbf{a}_R, r_u)$ + focus ring $f_{\text{slab}}$ at $z = z_{\text{parent}} + \Delta z_{\text{hover}}(t)$. | Hover/focus lift & press detent FSM (`Idle -> Hover -> Active -> Visited`) driven by $(\omega_0=28, \zeta=0.85)$. ARIA: `role="link"` (when `href` present), `focusable = true`. | `T-HTML-W2-032` |
| `<em>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Em)` | Inline glyph run with italic shear matrix $S_\psi$ ($\psi = 0.21\text{ rad} \approx 12^\circ$) and pullback $\sigma_{\min}(M_{\text{typo}})$ at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static emphasis (no spring). ARIA: `role="emphasis"`. | `T-HTML-W2-033` |
| `<strong>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Strong)` | Inline glyph run at bold weight $w = 700$ (Mode 1 Minkowski dilation $r(s,700)$ or Mode 2 Multi-Master $\mu(700)$ + non-inverting kerning clamp) at $z = z_{\text{parent}} + 0.8\Delta z_0$. | Static importance (no spring). ARIA: `role="strong"`. | `T-HTML-W2-034` |
| `<small>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Small)` | Inline scaled glyph run $f_{\text{glyph}}(\mathbf{p}; 0.833 s, w, \psi, d)$ respecting zero-`f64` `check_nyquist_legibility_px` validator at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static side-comment (no spring). ARIA: `role="generic"`. | `T-HTML-W2-035` |
| `<s>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::S)` | Inline glyph run + mid-x-height strikethrough capsule $f_{\text{cap}}(\mathbf{p}; (x_0, y_m, z_s), (x_1, y_m, z_s), r_s)$ at $z_s = z_{\text{parent}} + 1.2\Delta z_0$. | Static inaccurate-text marker (no spring). ARIA: `role="deletion"` (HTML-AAM). | `T-HTML-W2-036` |
| `<cite>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Cite)` | Inline citation glyph run with italic shear $\psi = 0.21\text{ rad}$ at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static citation (no spring). ARIA: `role="generic"`. | `T-HTML-W2-037` |
| `<q>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Q)` | Inline glyph run bracketed by locale-aware analytical quotation glyphs (`U+201C`/`U+201D` or `"` via `vux-font`) at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static inline quote (no spring). ARIA: `role="generic"`. | `T-HTML-W2-038` |
| `<dfn>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Dfn)` | Inline defining-term glyph run ($\psi = 0.21\text{ rad}$) + 1-Lipschitz CSG-union dotted underline $\min_k f_{\text{sphere}}(\mathbf{p}-\mathbf{c}_k; r_d)$ at $z = z_{\text{parent}} + 0.5\Delta z_0$ (`DEF-P4-02` fixed!). | Static defining term (no spring). ARIA: `role="term"`. | `T-HTML-W2-039` |
| `<abbr>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Abbr)` | Inline glyph run + 1-Lipschitz CSG-union dotted underline $\min_k f_{\text{sphere}}(\mathbf{p}-\mathbf{c}_k; r_d)$ + optional hover `title` tooltip Top-Layer slab at $z = z_{\text{parent}} + 0.5\Delta z_0$ (`DEF-P4-02` fixed!). | Hover/focus `title` tooltip reveal spring $(\omega_0=24, \zeta=1.0)$ (clamped opacity $\in [0, 1]$). ARIA: `role="generic"` (exposes `title` as accessible description). | `T-HTML-W2-040` |
| `<data>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Data)` | Inline glyph run $f_{\text{glyph}}$ carrying exact machine-readable `value` scalar metadata attached to `VuxAriaNode.value` at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static data-bound phrase (no spring). ARIA: `role="generic"` with machine-readable `value` attribute. | `T-HTML-W2-041` |
| `<time>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Time)` | Inline glyph run $f_{\text{glyph}}$ storing normalized ISO-8601 `datetime` timestamp metadata at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static temporal phrase (no spring). ARIA: `role="time"` with canonical `datetime` value. | `T-HTML-W2-042` |
| `<code>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Code)` | Inline recessed pill slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, \min(0.15 s, b_y), h_z, r_b)$ (`ExtrudedRoundedRect`) + fixed-advance monospace glyph run ($A_g \equiv 0.60 s$) at $z = z_{\text{parent}} + 0.8\Delta z_0$. | Static inline code chip (no spring). ARIA: `role="code"`. | `T-HTML-W2-043` |
| `<var>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Var)` | Inline mathematical-italic glyph run ($\psi = 0.24\text{ rad}$) using Tier-1 Math/Latin glyphs at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static variable symbol (no spring). ARIA: `role="generic"`. | `T-HTML-W2-044` |
| `<samp>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Samp)` | Inline monospace glyph run ($A_g \equiv 0.60 s$) inside subtle terminal slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + 0.6\Delta z_0$. | Static program-output span (no spring). ARIA: `role="generic"`. | `T-HTML-W2-045` |
| `<kbd>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Kbd)` | Tactile 3D beveled keycap CSG union $\min\!\big(f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{\text{top}}, r_k, h_t, r_b),\; f_{\text{slab}}(\mathbf{p}-\mathbf{d}_{\text{base}}; \mathbf{b}_{\text{base}}, r_k, h_b, r_b)\big)$ + centered monospace glyph run at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Optional interactive key-press depression $\Delta z(t)$ via $(\omega_0=32, \zeta=0.78)$ when key matches active input. ARIA: `role="generic"`. | `T-HTML-W2-046` |
| `<sub>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Sub)` | Scaled & baseline-shifted glyph run (`+Y UP`: $\Delta y = -0.25 s$) $f_{\text{glyph}}(\mathbf{p} - (0, -0.25 s, 0); 0.72 s, w, \psi, d)$ at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static subscript (no spring). ARIA: `role="subscript"`. | `T-HTML-W2-047` |
| `<sup>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Sup)` | Scaled & baseline-shifted glyph run (`+Y UP`: $\Delta y = +0.42 s$) $f_{\text{glyph}}(\mathbf{p} - (0, +0.42 s, 0); 0.72 s, w, \psi, d)$ at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static superscript (no spring). ARIA: `role="superscript"`. | `T-HTML-W2-048` |
| `<i>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::I)` | Inline glyph run with italic shear $S_\psi$ ($\psi = 0.21\text{ rad}$) and exact pullback scale at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static alternate-voice span (no spring). ARIA: `role="generic"`. | `T-HTML-W2-049` |
| `<b>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::B)` | Inline glyph run at bold weight $w = 700$ (Mode 1 Minkowski dilation / Mode 2 Multi-Master + outer kerning clamp) at $z = z_{\text{parent}} + 0.7\Delta z_0$. | Static keyword span (no spring). ARIA: `role="generic"`. | `T-HTML-W2-050` |
| `<u>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::U)` | Inline glyph run + analytical underline capsule $f_{\text{cap}}(\mathbf{p}; (x_0, y_u, z_u), (x_1, y_u, z_u), r_u)$ (or sinusoidal cubic spline for spelling annotation) at $z_u = z_{\text{parent}} + 0.8\Delta z_0$. | Static annotation (no spring). ARIA: `role="generic"`. | `T-HTML-W2-051` |
| `<mark>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Mark)` | Luminous 3D highlighter ribbon slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, \min(0.12 s, b_y), h_z, r_b)$ (`ExtrudedRoundedRect`, WCAG-validated OKLCH contrast) underneath glyph run at $z_{\text{slab}} = z_{\text{parent}} + 0.3\Delta z_0$, $z_{\text{text}} = z_{\text{parent}} + 0.8\Delta z_0$. | Static highlight (no spring). ARIA: `role="mark"`. | `T-HTML-W2-052` |
| `<span>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Span)` | Inline phrasing container forwarding style/transform to child glyph runs (optional `f_slab` background if fill alpha $> 0$) at $z = z_{\text{parent}} + \Delta z_{\text{css}}$. | Static phrasing span (or `contenteditable` when attributed). ARIA: `role="generic"`. | `T-HTML-W2-053` |
| `<bdi>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Bdi)` | Isolated UAX #9 BiDi run (pushes isolate stack $\le 125$, auto-detects first strong Hebrew/Arabic/Latin directional character) emitting mirrored-kerning `vux-font` run at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static directional isolate (no spring). ARIA: `role="generic"` (preserves UAX #9 isolate boundaries). | `T-HTML-W2-054` |
| `<bdo>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Bdo)` | Explicit UAX #9 directional override (`dir="rtl"` or `"ltr"`, stack depth $\le 125$) reversing visual glyph placement order strictly via `vux-font` at $z = z_{\text{parent}} + 0.5\Delta z_0$. | Static directional override (no spring). ARIA: `role="generic"`. | `T-HTML-W2-055` |
| `<br>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Br)` | Zero-area hard line-break operator ($\mathcal{G}_{\text{EQ}} = \emptyset$): in canonical **`+Y UP`** coordinates resets $x_{\text{pen}} \leftarrow x_0$ and steps downward **$y_{\text{pen}} \leftarrow y_{\text{pen}} - \Delta y_{\text{line}}$** at $z = z_{\text{parent}}$ (`DEF-P4-02` fixed!). | Static layout control (no spring). ARIA: `role="none"` (emits `\n` in text stream). | `T-HTML-W2-056` |
| `<wbr>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Wbr)` | Zero-width optional wrap-opportunity anchor ($\mathcal{G}_{\text{EQ}} = \emptyset$): breaks line downward ($y_{\text{pen}} - \Delta y_{\text{line}}$) iff remaining inline span exceeds container width $W_{\max}$ at $z = z_{\text{parent}}$. | Static layout opportunity (no spring). ARIA: `role="none"`. | `T-HTML-W2-057` |
| `<ruby>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Ruby)` | Composite interlinear Ruby frame pairing base Tier-1 CJK/Kanji run $f_{\text{glyph}}(\mathbf{p}; s)$ with dynamically cleared `<rt>` annotation box at $z = z_{\text{parent}} + 0.6\Delta z_0$; returns `ChildControl::SkipChildren` after internal layout. | Static interlinear container (no spring). ARIA: `role="generic"` (announces base + annotation semantics). | `T-HTML-W2-058` |
| `<rt>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Rt)` | Scaled phonetic Kana/Ruby glyph run ($0.50 s$) anchored dynamically above exact base AABB at **`y_base_rt = base_aabb.max_y + 0.12 s`** (in `+Y UP`, zero collision with tall accented bases; Nyquist-checked) at $z = z_{\text{parent}} + 0.9\Delta z_0$. | Static phonetic annotation (no spring). ARIA: `role="generic"` (linked annotation of `<ruby>`). | `T-HTML-W2-059` |
| `<rp>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Rp)` | Fallback Ruby parenthesis: $\mathcal{G}_{\text{EQ}} = \emptyset$ when spatial Ruby layout active; emits `(` / `)` `vux-font` glyphs ONLY on Class 0 single-row degraded linear TTY mode at $z = z_{\text{parent}}$. | Static conditional fallback (no spring). ARIA: `role="none"` when hidden. | `T-HTML-W2-060` |
| `<ins>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Ins)` | Inserted-content glyph run + positive-chroma OKLCH underline capsule $f_{\text{cap}}$ + translucent insertion slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + 0.8\Delta z_0$. | Static document addition (exposes `cite`/`datetime`). ARIA: `role="insertion"`. | `T-HTML-W2-061` |
| `<del>` | `w2_sections_text` / `VuxElementKind::Html(HtmlTag::Del)` | Deleted-content glyph run + red-hue OKLCH mid-height strikethrough capsule $f_{\text{cap}}$ + muted slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + 0.8\Delta z_0$. | Static document removal (exposes `cite`/`datetime`). ARIA: `role="deletion"`. | `T-HTML-W2-062` |

---

### 3.3 Submodule `w3_tables_media_embed.rs` — Tables (10), Media, Image Maps, Canvas & Portals (12) (22 Elements)

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<table>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Table)` | Volumetric 3D grid chassis $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ + parametric row/column divider lattice $\bigcup \mathbf{L}(t)$; exact intrinsic column solver (small) or $O(\log R)$ `FenwickTree` virtualized row viewport ($R \ge 10^3$, `colspan` clamped $\le 1000$) at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Scroll viewport spring $(\omega_0=22, \zeta=1.0)$; decoupled optional Tier 1 Duty B filter/sort binding. ARIA: `role="table"` (`aria-rowcount`, `aria-colcount`). | `T-HTML-W3-001` |
| `<caption>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Caption)` | Top/bottom table title slab $f_{\text{slab}}$ + centered `vux-font` glyph run $f_{\text{glyph}}(\mathbf{p}; 1.05 s, 600, 0, d)$ at $z = z_{\text{table}} + \Delta z_0$. | Static table label (no spring). ARIA: `role="caption"` (sets parent `<table>` accessible name). | `T-HTML-W3-002` |
| `<colgroup>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Colgroup)` | Structural column-span geometry modifier ($\mathcal{G}_{\text{EQ}} = \emptyset$ unless background painted via column slab $f_{\text{slab}}$ behind rows at $z = z_{\text{table}} + 0.2\Delta z_0$); clamps `span <= 1000`. | Static column style group (no spring). ARIA: `role="none"`. | `T-HTML-W3-003` |
| `<col>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Col)` | Per-column width constraint & optional background strip $f_{\text{slab}}(\mathbf{p}; (w_j/2, H_T/2), 0, \epsilon_z, 0)$ at $z = z_{\text{table}} + 0.3\Delta z_0$; clamps `span <= 1000`. | Static column track specifier (no spring). ARIA: `role="none"`. | `T-HTML-W3-004` |
| `<tbody>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Tbody)` | Scrollable data-row group container bound to `FenwickTree` row-height prefix sums ($R_{\text{vis}} \le 8$ on Class 1A) at $z = z_{\text{table}} + 0.5\Delta z_0$. | Virtual scroll window update via $(\omega_0=22, \zeta=1.0)$. ARIA: `role="rowgroup"`. | `T-HTML-W3-005` |
| `<thead>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Thead)` | Sticky elevated header-row slab $f_{\text{slab}}$ + heavier bottom separator capsule $f_{\text{cap}}$ at $z = z_{\text{table}} + 1.2\Delta z_0$ (above scrolled `<tbody>` via Tier 2 BSP). | Static/sticky header group (no spring). ARIA: `role="rowgroup"`. | `T-HTML-W3-006` |
| `<tfoot>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Tfoot)` | Summary footer-row slab $f_{\text{slab}}$ + top rule capsule $f_{\text{cap}}$ anchored at bottom of `<table>` at $z = z_{\text{table}} + 1.0\Delta z_0$. | Static summary group (no spring). ARIA: `role="rowgroup"`. | `T-HTML-W3-007` |
| `<tr>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Tr)` | Horizontal row slab $f_{\text{slab}}(\mathbf{p}; (W_T/2, h_i/2), 0, t_r/2, 0)$ with bottom hairline $\mathbf{L}(t)$ at $z = z_{\text{group}} + 0.5\Delta z_0$. | Hover/selection highlight elevation $\Delta z(t)$ via $(\omega_0=26, \zeta=0.90)$. ARIA: `role="row"` (`aria-rowindex`). | `T-HTML-W3-008` |
| `<td>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Td)` | Cell bounding slab $f_{\text{slab}}$ spanning clamped `[colspan <= 1000, rowspan <= 65534]` + clipped child glyph/equation DAG at $z = z_{\text{row}} + 0.5\Delta z_0$. | Cell focus ring spring $(\omega_0=28, \zeta=0.90)$ when interactive/navigable. ARIA: `role="cell"` (`aria-colindex`, `aria-colspan`, `aria-rowspan`). | `T-HTML-W3-009` |
| `<th>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Th)` | Raised column/row header cell $f_{\text{slab}}$ + bold `vux-font` run ($w=700$) + optional analytical sort-chevron polyline $\mathbf{L}_1, \mathbf{L}_2$ at $z = z_{\text{row}} + 0.8\Delta z_0$. | Sort-chevron rotation $\theta(t) \in [0, \pi]$ via $(\omega_0=26, \zeta=0.90)$ on sort click. ARIA: `role="columnheader"` or `role="rowheader"` (`aria-sort`, `scope`). | `T-HTML-W3-010` |
| `<picture>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Picture)` | Display-class adaptive media selector container ($\mathcal{G}_{\text{EQ}}$ delegates to chosen `<source>` LOD `VuxImageAsset` or fallback `<img>`) at $z = z_{\text{parent}} + \Delta z_0$. | Deterministic media-query LOD re-selection on `ViewportSpec`/`DisplayClass` change (no spring). ARIA: `role="none"` (delegates to inner `<img>`). | `T-HTML-W3-011` |
| `<source>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Source)` | Non-visual media/LOD candidate descriptor ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$, returns `SkipChildren`); binds `VuxImageAsset`, `VuxVideoAsset`, or WAV/PCM stream matching `media` and `DisplayClass`. | Static deterministic candidate selection (no spring). ARIA: `role="none"`. | `T-HTML-W3-012` |
| `<img>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Img)` | Native `VuxImageAsset` (`.vux-img`) BFOS polygons with affine OKLCH color planes clipped inside $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ (zero runtime raster; legacy rasters pre-converted offline by `vectorizer.rs`) at $z = z_{\text{parent}} + \Delta z_0$. | Broken/missing asset renders crisp analytical frame + `alt` `vux-font` text; load opacity $\operatorname{clamp}(\alpha(t), 0, 1)$ via $(\omega_0=20, \zeta=1.0)$. ARIA: `role="img"` (`name = alt`) or `role="presentation"` if `alt=""`. | `T-HTML-W3-013` |
| `<iframe>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Iframe)` | Static 3D convex portal bezel $f_{\text{slab}}$ + `PortalAperture` quad corners in $\mathcal{T}_{3\text{D}}^{\text{static}}$; per-frame camera-dependent view-frustum clipping projects child `SceneIr` at $z = z_{\text{parent}} + 2\Delta z_0$ (`ChildControl::SkipChildren`, cycle detector + hard cap $D_{\text{iframe}} \le 8$). | Independent nested focus/scroll context; rejects cyclic `A->B->A` (`CyclicReference`) and depth $> 8$ (`MaxNestingExceeded`). ARIA: `role="region"` / nested document frame (`name = title`). | `T-HTML-W3-014` |
| `<embed>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Embed)` | Sandboxed vector plugin/document portal `PortalAperture` + frame $f_{\text{slab}}$ hosting `VuxImageAsset`, `VuxVideoAsset`, or `.vuxb` 3D explorer scene at $z = z_{\text{parent}} + 1.5\Delta z_0$ (depth cap $\le 8$). | Delegates interactive pointer/focus events to embedded VectorUX handler. ARIA: `role="application"` or `role="img"` per MIME type. | `T-HTML-W3-015` |
| `<object>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Object)` | Polymorphic VectorUX resource portal (`PortalAperture` for `.vuxir`/`.vux-img`/`.svg`/`.vuxb`); returns `SkipChildren` when active, or `Descend` rendering fallback child DOM subtree deterministically when unsupported/unavailable at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Resource load/fallback FSM (`Loading -> Active/Fallback`); cycle & depth-8 guarded. ARIA: `role="region"` / fallback children semantics. | `T-HTML-W3-016` |
| `<video>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Video)` | Native `VuxVideoAsset` (`.vux-vid`) temporal parametric splines $\mathbf{P}_i(\tau)$ + affine OKLCH color trajectories + centroid-aligned OT morph $f_{\text{OT}}(\mathbf{p}; \alpha(\tau))$ inside 3D bezel $f_{\text{slab}}$ + optional W4 SDF transport deck & `<track>` subtitles at $z = z_{\text{parent}} + 2\Delta z_0$. | `HTMLMediaElement` FSM (`Idle/Paused/Playing/Seeking/Ended`); scrubber thumb clamped to $[0, 1]$ via $(\omega_0=26, \zeta=1.0)$. ARIA: `role="region"` (`aria-roledescription="video"`), focusable transport buttons. | `T-HTML-W3-017` |
| `<audio>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Audio)` | 3D SDF transport deck $f_{\text{slab}}$ + live analytical waveform $\mathbf{B}_3(t)$ & spectrum spline scope computed from real PCM/WAV samples via `fft_radix2_f64` (corrupt/truncated WAV degrades cleanly to flat zero-amplitude scope + diagnostic) at $z = z_{\text{parent}} + 1.5\Delta z_0$ (`z = ∅` if `controls` absent). | `HTMLMediaElement` FSM (deterministic visual-only timeline progression on DAC-absent Class 0/1A/1B hosts); play/pause OT morph $\alpha(t) \in [0, 1]$ via $(\omega_0=28, \zeta=1.0)$. ARIA: `role="region"` (`aria-roledescription="audio"`), focusable controls. | `T-HTML-W3-018` |
| `<track>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Track)` | Timed WebVTT cue overlay: translucent caption slab $f_{\text{slab}}$ + high-contrast WCAG-validated `vux-font` glyph run overlaid on parent `<video>`/`<audio>` at $z = z_{\text{media}} + 3\Delta z_0$ (`DynamicSlab`); skips inverted cues (`t_end < t_start`). | Deterministic cue active-window FSM (`t_start <= tau < t_end`) with clamped fade spring $(\omega_0=24, \zeta=1.0)$. ARIA: `live_region = Some("polite")` cue announcements. | `T-HTML-W3-019` |
| `<map>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Map)` | Spatial hit-test group bound to target `<img>`/`<object>` 2D UV plane ($\mathcal{G}_{\text{EQ}} = \emptyset$ unless focus outline drawn at $z = z_{\text{img}} + \Delta z_0$). | Routes 3D ray-cast local 2D `(u, v)` picks sequentially through child `<area>` predicates. ARIA: `role="none"` (children exposed as interactive links). | `T-HTML-W3-020` |
| `<area>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Area)` | Exact analytical **2D UV** hit-test & focus outline in parent image UV plane (`DEF-P4-08` fixed!): `rect` ($f_{\text{rbox},2\text{D}}(\mathbf{uv}; \mathbf{b}_{uv}, 0)$), `circle` ($\lVert\mathbf{uv}-\mathbf{c}_{uv}\rVert_2 - r_{uv}$), `poly` (half-open `winding_line_2d_f64` guarded: `coords.len() < 6` or odd coordinate count $\implies$ empty non-hittable region, `0` panics) at $z = z_{\text{img}} + 1.2\Delta z_0$. | Hover/focus analytical border glow via $(\omega_0=28, \zeta=1.0)$; keyboard-focusable hyperlink activation. ARIA: `role="link"` (`name = alt`, `focusable = true`). | `T-HTML-W3-021` |
| `<canvas>` | `w3_tables_media_embed` / `VuxElementKind::Html(HtmlTag::Canvas)` | `VuxEquationCanvas` bounded Command Ring ($C_{\max} = 65,536$) storing pure VUX-EQ primitives clipped to viewport slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + 1.5\Delta z_0$; `clear_rect -> Result` $O(1)$ full reset, Stage-2 watermark $\le 0.75\,C_{\max}$; returns `SkipChildren` for visual rendering while indexing fallback children into `VuxAriaTree`. | Deterministic vector drawing FSM; rejects `putImageData` (`PixelMutationRejected`); analytical on-demand `getImageData`. ARIA: `role="img"` (exposes accessible fallback subtree children!). | `T-HTML-W3-022` |

---

### 3.4A Submodule `w4_forms_inputs.rs` — Form Containers & Controls (15 Elements)

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<form>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Form)` | Volumetric form container slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ owning deterministic `FormState` constraint registry (`BTreeMap<NodeId, FormControlValue>`) at $z = z_{\text{parent}} + \Delta z_0$. | WHATWG constraint-validation, submit, and reset FSM (`Pristine -> Dirty -> Valid/Invalid -> Submitted`). ARIA: `role="form"` (when named). | `T-HTML-W4-001` |
| `<label>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Label)` | Inline/block `vux-font` run $f_{\text{glyph}}$ + hit-test slab $f_{\text{slab}}$ forwarding pointer activation deterministically to associated control (`for` ID or descendant) at $z = z_{\text{parent}} + \Delta z_0$. | Pointer tap triggers target control focus/toggle kinematics cleanly. ARIA: binds `name` onto associated `VuxAriaNode`. | `T-HTML-W4-002` |
| `<input>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Input)` | Polymorphic 3D form-control dispatcher resolving `type` attribute into one of the 22 concrete `InputType` equation engines (Table 3.4B; unknown/missing `type` defaults cleanly to `InputType::Text` per WHATWG) at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Dispatches directly to the active `InputType` spring-damper FSM, WHATWG validation, and ARIA role in Table 3.4B. | `T-HTML-W4-003` |
| `<button>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Button)` | Extruded 3D beveled keycap slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ + analytical focus halo + centered `vux-font` glyph/icon run at $z = z_{\text{parent}} + 2\Delta z_0 + \Delta z_{\text{press}}(t)$ (`DynamicSlab`). | Interactive press/hover detent FSM (`Idle -> Hover (+0.004) -> Pressed (-0.008)`) via Snappy Tap spring $(\omega_0=28, \zeta=0.85)$ on signed $\Delta z$; fires `submit`/`reset`/`commandfor`/`popovertarget`. ARIA: `role="button"`, `aria-pressed`/`aria-expanded`, `focusable = true`. | `T-HTML-W4-004` |
| `<select>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Select)` | Closed: 3D beveled button slab $f_{\text{slab}}$ + `<selectedcontent>` slot + analytical chevron polyline; Open: Top-Layer `DynamicSlab` dropdown menu $f_{\text{slab}}(\mathbf{p}; (b_x, \max(10^{-4}, b_y(t))), r_{xy}, h_z, r_b)$ (`is_top_layer = true`) at $z_{\text{top}}$; returns `SkipChildren`. | Critically damped drawer height $b_y(t) \ge 0$ & chevron angle $\theta \in [0, \pi]$ via $(\omega_0=22, \zeta=1.0)$ (`DEF-P4-02` non-negative!). ARIA: `role="combobox"` (single) / `role="listbox"` (`multiple`), `aria-expanded`, `focusable = true`. | `T-HTML-W4-005` |
| `<selectedcontent>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::SelectedContent)` | Mirror frame inside `<select>` button: strictly clones active `<option>` semantic DOM descendants and re-executes W1/W2 style + layout into `<select>`'s local coordinate frame at $z = z_{\text{select}} + 0.5\Delta z_0$. | Updates atomically on `<option>` selection change (zero raw laid-out IR pointer aliasing!). ARIA: `role="none"` (provides active value text to `<select>`). | `T-HTML-W4-006` |
| `<datalist>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Datalist)` | Inert suggestion registry (`z = ∅`, returns `SkipChildren` when closed); when linked `<input list="...">` focuses/filters, emits Top-Layer suggestion popover `DynamicSlab` (`is_top_layer = true`) at $z_{\text{top}}$. | Prefix/substring filter FSM + critically damped reveal $(\omega_0=20, \zeta=1.0)$. ARIA: `role="listbox"` (linked via `aria-controls`). | `T-HTML-W4-007` |
| `<optgroup>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Optgroup)` | Indented option-group container $f_{\text{slab}}$ + non-selectable bold `label` glyph header ($w=700$) + top divider capsule $f_{\text{cap}}$ inside `<select>` Top-Layer at $z = z_{\text{select\_menu}} + 0.5\Delta z_0$. | Static group header (propagates `disabled` state to descendant `<option>`s). ARIA: `role="group"` (`name = label`). | `T-HTML-W4-008` |
| `<option>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Option)` | Selectable menu-row slab $f_{\text{slab}}$ + child glyph/rich content + analytical checkmark polyline $\mathbf{L}_1, \mathbf{L}_2$ when selected at $z = z_{\text{menu}} + \Delta z_0$. | Hover/active highlight glide via $(\omega_0=28, \zeta=0.90)$; selection updates parent `<select>` & `<selectedcontent>`. ARIA: `role="option"`, `aria-selected`, `aria-disabled`. | `T-HTML-W4-009` |
| `<textarea>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Textarea)` | Recessed 3D multi-line editor well $f_{\text{slab}}$ + UTF-8 piece-table wrapped `vux-font` runs + vertical caret capsule $f_{\text{cap}}$ + selection highlight `f_slab` + corner resize grip polylines at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Piece-table grapheme-safe edit/undo/IME/clipboard FSM; caret glide & scroll via $(\omega_0=28, \zeta=1.0)$; drag-resize corner handle. ARIA: `role="textbox"`, `aria-multiline="true"`, `focusable = true`. | `T-HTML-W4-010` |
| `<output>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Output)` | Recessed readout badge $f_{\text{slab}}$ + crisp `vux-font` calculated value glyph run at $z = z_{\text{parent}} + 1.2\Delta z_0$. | Deterministic reactive update when bound `for` controls change; subtle luminance pulse via $(\omega_0=24, \zeta=1.0)$. ARIA: `role="status"`, `live_region = Some("polite")`. | `T-HTML-W4-011` |
| `<progress>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Progress)` | Outer recessed track slab $f_{\text{slab}}$ + inner filled bar $f_{\text{slab}}$ scaled to $p = \operatorname{clamp}(\text{value}/\max(\text{max\_attr}, \varepsilon_0), 0, 1)$ (guards `max="0"`!) or bounded gliding indeterminate capsule when `value` omitted at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Determinate fill $p(t) \in [0, 1]$ via critically damped spring $(\omega_0=18, \zeta=1.0)$; indeterminate uses bounded phase oscillator $p(\tau)=\frac{1}{2}(1-\cos(\omega_{\text{ind}}\tau))$ / `SpringStepperQ30` cyclic `u32::MAX` (`DEF-P4-02` fixed!). ARIA: `role="progressbar"`, `aria-valuenow/min/max`. | `T-HTML-W4-012` |
| `<meter>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Meter)` | Segmented 3D gauge track $f_{\text{slab}}$ + inner semantic-zone OKLCH fill bar (optimal/suboptimal/critical from `low`/`high`/`optimum`; guards `min >= max` $\implies p = 0$ with 0 div-by-zero!) + tick capsules $f_{\text{cap}}$ at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Clamped value indicator spring $(\omega_0=20, \zeta=1.0)$; OKLCH color stays strictly inside sRGB gamut. ARIA: `role="meter"`, `aria-valuenow/min/max`. | `T-HTML-W4-013` |
| `<fieldset>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Fieldset)` | Volumetric framed group box $f_{\text{slab}}$ with analytical top border broken around `<legend>` AABB gap via two parametric lines + 4 quarter-arcs $\mathbf{R}_2(t)$ at $z = z_{\text{parent}} + \Delta z_0$. | Propagates `disabled` state to all descendant form controls **except** descendants of its first `<legend>` child (WHATWG rule!). ARIA: `role="group"` (labelled by `<legend>`). | `T-HTML-W4-014` |
| `<legend>` | `w4_forms_inputs` / `VuxElementKind::Html(HtmlTag::Legend)` | Floating caption pill $f_{\text{slab}}$ + bold `vux-font` run ($w=600$) straddling the top border cutout of parent `<fieldset>` at $z = z_{\text{fieldset}} + 1.5\Delta z_0$. | Static group title (no spring; exempt from parent `<fieldset disabled>`). ARIA: sets parent `<fieldset>` `VuxAriaNode.name`. | `T-HTML-W4-015` |

---

### 3.4B Submodule `w4_forms_inputs.rs` — Complete 22 `<input type="...">` State Machines

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<input type="hidden">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Hidden)` | Non-visual form state scalar ($\mathcal{G}_{\text{EQ}} = \emptyset$, $z = \emptyset$); binds `(name, value)` directly into parent `FormState`. | Static non-interactive state entry (no spring, non-focusable). ARIA: `role="none"`. | `T-HTML-W4-INP-01` |
| `<input type="text">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Text)` | Recessed 3D field well $f_{\text{slab}}$ + single-line UTF-8 piece-table `vux-font` run (newlines stripped) + analytical caret capsule $f_{\text{cap}}$ + selection slab at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Focus border & caret glide spring $(\omega_0=28, \zeta=1.0)$; IME/clipboard & `pattern`/`minlength`/`maxlength` validation FSM. ARIA: `role="textbox"`, `focusable = true`. | `T-HTML-W4-INP-02` |
| `<input type="search">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Search)` | Pill-ended `ExtrudedRoundedRect` slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}=b_y, h_z, r_b)$ (`DEF-P4-02`: 0% height collapse!) + left lens CSG $\min(f_{\text{torus}}, f_{\text{cap}})$ + text run + conditional right clear-`X` CSG $\min(f_{\text{cap},1}, f_{\text{cap},2})$ at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Critically damped clear-`X` scale $s(t) = \max(10^{-4}, s_{\text{ode}}(t))$ via $(\omega_0=26, \zeta=1.0)$ (zero negative-scale inversion!); Escape clears text. ARIA: `role="searchbox"`, `focusable = true`. | `T-HTML-W4-INP-03` |
| `<input type="tel">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Tel)` | Recessed field well $f_{\text{slab}}$ + analytical handset icon ($\mathbf{B}_3(t)$ capsule) + single-line `vux-font` run + caret capsule at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Focus/caret spring $(\omega_0=28, \zeta=1.0)$; `pattern` validation & numeric-keypad hint metadata. ARIA: `role="textbox"`, `focusable = true`. | `T-HTML-W4-INP-04` |
| `<input type="url">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Url)` | Recessed field well $f_{\text{slab}}$ + analytical chain-link icon (two interlocked rounded-rect SDF rings via CSG $\min$) + single-line `vux-font` run + validation badge at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Focus/caret spring $(\omega_0=28, \zeta=1.0)$; strict WHATWG absolute-URL constraint validation (OKLCH valid/invalid border). ARIA: `role="textbox"`, `aria-invalid`, `focusable = true`. | `T-HTML-W4-INP-05` |
| `<input type="email">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Email)` | Recessed field well $f_{\text{slab}}$ + analytical `@` glyph/envelope icon + single-line (or comma-separated `multiple`) `vux-font` run + caret capsule at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Focus/caret spring $(\omega_0=28, \zeta=1.0)$; WHATWG RFC-aligned email & `multiple` list validation FSM. ARIA: `role="textbox"`, `aria-invalid`, `focusable = true`. | `T-HTML-W4-INP-06` |
| `<input type="password">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Password)` | Recessed field well $f_{\text{slab}}$ + 1-Lipschitz CSG bullet masks $\min_i f_{\text{sphere}}(\mathbf{p}-\mathbf{c}_i; \max(0, r_b(t)))$ (obscuring cleartext at geometry level!) + caret capsule at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Bullet pop-in radius $r_b(t) \ge 0$ via critically damped spring $(\omega_0=32, \zeta=1.0)$; **zero** cleartext bytes ever written to `VuxAriaNode.value`. ARIA: `role="textbox"` (`aria-roledescription="password"`), `focusable = true`. | `T-HTML-W4-INP-07` |
| `<input type="date">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Date)` | Field well $f_{\text{slab}}$ (`YYYY-MM-DD`) + Top-Layer 3D proleptic Gregorian ISO-8601 calendar grid `DynamicSlab` (`7 x 6` day slabs `f_slab`, exact leap-year calendar rejecting `2026-02-29`/`2100-02-29` and accepting `2000-02-29`/`2020-02-29`) at $z_{\text{top}}$. | Calendar popover reveal $(\omega_0=20, \zeta=1.0)$ + selected-day pill slide $(\omega_0=28, \zeta=0.90)$; `min`/`max`/`step` validation. ARIA: `role="group"` / `grid` picker, `focusable = true`. | `T-HTML-W4-INP-08` |
| `<input type="month">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Month)` | Field well $f_{\text{slab}}$ (`YYYY-MM`) + Top-Layer `4 x 3` 3D month-tile grid `DynamicSlab` + year stepper arrows at $z_{\text{top}}$. | Popover open/close $(\omega_0=20, \zeta=1.0)$ + tile highlight glide $(\omega_0=28, \zeta=0.90)$; ISO `YYYY-MM` validation. ARIA: `role="group"` / `grid`, `focusable = true`. | `T-HTML-W4-INP-09` |
| `<input type="week">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Week)` | Field well $f_{\text{slab}}$ (`YYYY-Www`) + Top-Layer ISO-8601 week-row calendar grid `DynamicSlab` computing exact 52/53-week years (ISO Monday-start week 1 rule, verified on 2020/2026) at $z_{\text{top}}$. | Popover & full-row week selection ribbon spring $(\omega_0=24, \zeta=1.0)$; `min`/`max`/`step` validation. ARIA: `role="group"` / `grid`, `focusable = true`. | `T-HTML-W4-INP-10` |
| `<input type="time">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Time)` | Field well $f_{\text{slab}}$ (`HH:MM[:SS]`) + Top-Layer radial 3D clock dial `DynamicSlab` (`f_torus` face + 12 tick capsules + hour/minute hand capsules $f_{\text{cap}}$ + center pin $f_{\text{sphere}}$) at $z_{\text{top}}$. | Clock hand angular sweep $\theta(t)$ driven by $(\omega_0=26, \zeta=0.90)$; `min`/`max`/`step` clamp. ARIA: `role="group"` / `spinbutton` segments, `focusable = true`. | `T-HTML-W4-INP-11` |
| `<input type="datetime-local">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::DatetimeLocal)` | Composite field well $f_{\text{slab}}$ (`YYYY-MM-DDTHH:MM`) + dual-pane Top-Layer `DynamicSlab` coupling ISO-8601 calendar grid + radial 3D clock dial side-by-side at $z_{\text{top}}$. | Synchronized date+time selection FSM with $(\omega_0=20, \zeta=1.0)$ popover reveal; timezone-free ISO validation. ARIA: `role="group"`, `focusable = true`. | `T-HTML-W4-INP-12` |
| `<input type="number">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Number)` | Recessed numeric field $f_{\text{slab}}$ + right-aligned 3D increment/decrement stepper keycaps (`+`/`-` analytical chevrons) at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Stepper detent spring $(\omega_0=30, \zeta=0.85)$ on signed $\Delta z$; guards `step <= 0` (defaults to `1.0`), `min > max`, and `NaN` with zero div-by-zero. ARIA: `role="spinbutton"`, `aria-valuenow/min/max`, `focusable = true`. | `T-HTML-W4-INP-13` |
| `<input type="range">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Range)` | Horizontal/vertical track capsule $f_{\text{cap}}(\mathbf{p}; \mathbf{a}_L, \mathbf{a}_R, r_t)$ + active fill capsule + 3D draggable spherical thumb $f_{\text{sphere}}$ (or $s_{\min}^{(2)}$ blend on Class 3; guards `min >= max` $\implies$ thumb pinned at center, 0 div-by-zero!) at $z = z_{\text{parent}} + 2\Delta z_0$ (`DynamicSlab`). | Continuous drag / step-snap thumb position $x(t)$ clamped to $[x_L, x_R]$ via Tactile Thumb spring $(\omega_0=32, \zeta=0.78)$; arrow/Home/End keys. ARIA: `role="slider"`, `aria-valuenow/min/max`, `focusable = true`. | `T-HTML-W4-INP-14` |
| `<input type="color">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Color)` | Swatch button $f_{\text{slab}}$ + Top-Layer 3D OKLCH Picker `DynamicSlab`: hue ring $f_{\text{torus}}(\mathbf{p}; R, r)$ + exact Operator B full-sRGB 2D $(L, C)$-slice `ColorSlice2D` (`oklch_lc_slice_sdf`, covering 100% `#000000`–`#FFFFFF`) + numeric hex/OKLCH fields (Class 0/1A degrades to 3 sliders + Bayer swatch) at $z_{\text{top}}$. | Hue-marker & $(L, C)$-reticle tracking via $(\omega_0=28, \zeta=0.90)$; invalid `#ZZZ` falls back cleanly to `#000000` with `aria-invalid`. ARIA: `role="button"` + `dialog` color picker, `focusable = true`. | `T-HTML-W4-INP-15` |
| `<input type="checkbox">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Checkbox)` | Default: 3D recessed box $f_{\text{slab}}$ + parametric checkmark polyline $\mathbf{L}_1, \mathbf{L}_2$ (or `-` indeterminate capsule); with `switch` attr: capsule track $f_{\text{cap}}$ + sliding spherical knob $f_{\text{sphere}}$ (CSG $s_{\min}^{(2)}$ on Class 3) at $z = z_{\text{parent}} + 1.8\Delta z_0$ (`DynamicSlab`). | Toggle FSM (`Unchecked <-> Checked/Indeterminate`) driving checkmark draw-in $[0, 1]$ / switch knob travel via $(\omega_0=32, \zeta=0.82)$ clamped strictly to track bounds. ARIA: `role="checkbox"` (or `role="switch"` with `switch`), `aria-checked`, `focusable = true`. | `T-HTML-W4-INP-16` |
| `<input type="radio">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Radio)` | Outer 3D annular ring $f_{\text{torus}}(\mathbf{p}; R_o, r_o)$ + inner selected core sphere $f_{\text{sphere}}(\mathbf{p}; \max(0, r_i(t)))$ at $z = z_{\text{parent}} + 1.8\Delta z_0$ (`DynamicSlab`). | Mutually exclusive radio-group FSM (by `name`) animating core radius $r_i(t) \ge 0$ strictly via **critically damped $(\omega_0=30, \zeta=1.0)$** (`DEF-P4-02`: zero negative-radius undershoot!). ARIA: `role="radio"`, `aria-checked`, `focusable = true`. | `T-HTML-W4-INP-17` |
| `<input type="file">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::File)` | Native 3D dashed-border vector drop-zone $f_{\text{slab}}$ + analytical upload-arrow icon + selected-file badge list `f_slab` + VectorUX `<dialog>`+`<table>` directory picker (native/WASI) or sandboxed `DataTransfer`/offscreen `<= 1px` permission trigger (Class 3, zero OS UI in scene) at $z = z_{\text{parent}} + 1.8\Delta z_0$. | Drag-over elevation $\Delta z(t)$ via $(\omega_0=24, \zeta=0.90)$; enforces `accept` MIME filter and `multiple` selection state. ARIA: `role="button"` (`name = "Choose file"` + selected filenames), `focusable = true`. | `T-HTML-W4-INP-18` |
| `<input type="submit">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Submit)` | Primary-accent 3D beveled keycap slab $f_{\text{slab}}(\mathbf{p}; \mathbf{b}_{xy}, r_{xy}, h_z, r_b)$ + bold `vux-font` label (`value` or default `"Submit"`) at $z = z_{\text{parent}} + 2\Delta z_0 + \Delta z_{\text{press}}(t)$ (`DynamicSlab`). | Snappy Tap press detent $(\omega_0=28, \zeta=0.85)$ on signed $\Delta z$; triggers ancestor `<form>` WHATWG constraint validation & submit event. ARIA: `role="button"`, `focusable = true`. | `T-HTML-W4-INP-19` |
| `<input type="image">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Image)` | Interactive `VuxImageAsset` analytical vector button clipped to $f_{\text{slab}}$ (offline vectorizer for legacy sources; `alt` text fallback) at $z = z_{\text{parent}} + 2\Delta z_0 + \Delta z_{\text{press}}(t)$ (`DynamicSlab`). | Press detent $(\omega_0=28, \zeta=0.85)$; records exact clicked local `(x, y)` coordinates into parent `<form>` submission payload. ARIA: `role="button"` (`name = alt`), `focusable = true`. | `T-HTML-W4-INP-20` |
| `<input type="reset">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Reset)` | Secondary 3D beveled keycap slab $f_{\text{slab}}$ + `vux-font` label (`value` or default `"Reset"`) at $z = z_{\text{parent}} + 2\Delta z_0 + \Delta z_{\text{press}}(t)$ (`DynamicSlab`). | Snappy Tap press detent $(\omega_0=28, \zeta=0.85)$; resets all resettable controls in parent `<form>` back to initial default states. ARIA: `role="button"`, `focusable = true`. | `T-HTML-W4-INP-21` |
| `<input type="button">` | `w4_forms_inputs` / `VuxElementKind::Input(InputType::Button)` | Neutral 3D beveled keycap slab $f_{\text{slab}}$ + `vux-font` label (`value`) at $z = z_{\text{parent}} + 2\Delta z_0 + \Delta z_{\text{press}}(t)$ (`DynamicSlab`). | Snappy Tap press detent $(\omega_0=28, \zeta=0.85)$; fires declarative click/command/popover handlers without default form submission. ARIA: `role="button"`, `focusable = true`. | `T-HTML-W4-INP-22` |

---

### 3.5 Submodule `w5_interactive_foreign.rs` — Interactive Disclosure/Dialog & Foreign Vector Roots (5 HTML Elements)

| HTML Element / `<input type>` | Rust Submodule & `VuxElementKind` | 3D Geometric Equation (Parametric + Exact 3D SDF + Z-Layer) | State-Machine Spring-Damper Kinematics & ARIA Machine Semantic Role | Mandatory Test ID |
|---|---|---|---|---|
| `<details>` | `w5_interactive_foreign` / `VuxElementKind::Html(HtmlTag::Details)` | Expandable 3D accordion chassis $f_{\text{slab}}(\mathbf{p}; (b_x, \max(b_{y,\text{sum}}, b_y(t))), r_{xy}, h_z, r_b)$ revealing body children below `<summary>` at $z = z_{\text{parent}} + 1.5\Delta z_0$ (`DynamicSlab`; returns `SkipChildren` when closed after emitting `<summary>`). | Open/closed FSM (`Closed <-> Open`, supporting exclusive accordion `name` grouping) driven by Critically Damped Reveal $(\omega_0=18, \zeta=1.0)$. ARIA: `role="group"`. | `T-HTML-W5-001` |
| `<summary>` | `w5_interactive_foreign` / `VuxElementKind::Html(HtmlTag::Summary)` | Disclosure header bar $f_{\text{slab}}$ + analytical disclosure triangle `ClosedContour2D` (`f_extrude` 3-line contour rotated $\theta(t) \in [0, \pi/2]$) + `vux-font` heading at $z = z_{\text{details}} + 0.8\Delta z_0$. | Triangle rotation $\theta(t)$ via $(\omega_0=26, \zeta=0.90)$; toggles parent `<details>` `open` state on Enter/Space/click. ARIA: `role="button"`, `aria-expanded`, `focusable = true`. | `T-HTML-W5-002` |
| `<dialog>` | `w5_interactive_foreign` / `VuxElementKind::Html(HtmlTag::Dialog)` | Inert (`z = ∅`, `SkipChildren`) when closed; when open, floating 3D Top-Layer `DynamicSlab` (`is_top_layer = true`) $f_{\text{slab}}$ at $z_{\text{top}} = z_{\max} + 0.10 + 0.01 \cdot \text{layer}$ + modal backdrop scrim $f_{\text{slab}}$ at $z_{\text{top}} - 0.005$ (`showModal()`). | Top-Layer Modal Rise $(\omega_0=20, \zeta=1.0)$ animating $z$ and clamped scrim opacity $\alpha \in [0, 1]$; traps keyboard focus strictly inside dialog, closes on Escape / `returnValue`. ARIA: `role="dialog"`, `aria-modal="true"` (when modal), `focusable = true`. | `T-HTML-W5-003` |
| `<svg>` | `w5_interactive_foreign` / `VuxElementKind::Html(HtmlTag::Svg)` | Native 2D/3D vector namespace root mapping `viewBox` + `preserveAspectRatio` via affine $\mathbf{T}_{\text{svg}}$ into 3D viewport slab $f_{\text{slab}}$ at $z = z_{\text{parent}} + 1.5\Delta z_0$; returns `SkipChildren` after compiling all 26 SVG 2.0 Core elements (Table 4.2) directly to `VUX-EQ` with zero rasterization. | Delegates interactive transforms/hover to child `<a>`/`<g>` elements; cyclic `<use>` cap $\le 16$, pixel `<filter>` emits `UnsupportedPixelFilter`. ARIA: `role="img"` or `role="graphics-document"` (labelled by `<title>`/`<desc>`). | `T-HTML-W5-004` |
| `<math>` | `w5_interactive_foreign` / `VuxElementKind::Html(HtmlTag::Math)` | Native mathematical typesetting root returning `SkipChildren` after compiling all 28 MathML Core elements (Table 4.3, `+Y UP` baseline) into analytical `vux-font` Math/Greek glyph runs, stretchy parametric Bézier operators, fraction bar capsules, and 2D matrix grids at $z = z_{\text{parent}} + 1.5\Delta z_0$. | Static high-precision mathematical formula (supports inline & `display="block"` centering + zoom invariance up to $1000\times$). ARIA: `role="math"` (exposes semantic tree & `<annotation>` alt text). | `T-HTML-W5-005` |

---

## 4. Companion Normative Analytical Sub-Matrices (7 Interactive APIs + 26 SVG Core + 28 MathML Core)

### 4.1 Normative 2025/2026 Non-Tag Interactive HTML APIs (7 Specs)

| API Specification | Rust Submodule | 3D Vector Equation & BSP Layer Contract | Spring Kinematics & ARIA Semantics | Mandatory Test ID |
|---|---|---|---|---|
| `is="..."` (Customized Built-In Elements) | `w1_document_meta` | Inherits parent built-in tag's 3D SDF/parametric geometry + attaches author-defined custom parametric/SDF overlays (validates hyphenated name) at $z = z_{\text{builtin}} + \Delta z_{\text{ext}}$. | Inherits built-in FSM + author spring parameters; preserves built-in ARIA role unless overridden cleanly. | `T-API-01` |
| Popover API (`popover`, `popovertarget`, `popovertargetaction`) | `w5_interactive_foreign` | Closed: $z = \emptyset$; Open: floating Top-Layer `DynamicSlab` (`is_top_layer = true`) $f_{\text{slab}}$ at $z_{\text{top}}$; `auto` light-dismiss stack closes non-ancestor popovers on outside click / Escape. | Top-Layer Modal Rise $(\omega_0=20, \zeta=1.0)$; sets invoker `aria-expanded` & `aria-details`/`aria-controls`. | `T-API-02` |
| Invoker Commands API (`command`, `commandfor`) | `w5_interactive_foreign` | Zero extra geometry on trigger `<button>`; routes built-in commands (`show-modal`, `close`, `toggle-popover`, `show-popover`, `hide-popover`, `--custom`) directly to target `NodeId` FSM without JS (safe no-op if target missing/disabled!). | Target element executes its canonical spring transition cleanly; ARIA state updates atomically. | `T-API-03` |
| `contenteditable` (Rich Inline Vector Editing) | `w2_sections_text` | UTF-8 piece-table backed inline `vux-font` SoA glyph runs + vertical caret capsule $f_{\text{cap}}$ + multi-line selection highlight slabs $f_{\text{slab}}$ at $z = z_{\text{elem}} + \Delta z_0$. | Grapheme-safe caret glide $(\omega_0=28, \zeta=1.0)$, IME `compositionstart/update/end` & clipboard streams. ARIA: `role="textbox"`, `aria-multiline="true"`, `focusable = true`. | `T-API-04` |
| `<input type="checkbox" switch>` | `w4_forms_inputs` | Capsule track $f_{\text{cap}}(\mathbf{p}; \mathbf{a}_L, \mathbf{a}_R, r_t)$ + sliding spherical thumb $f_{\text{sphere}}(\mathbf{p}-\mathbf{c}(t); r_k)$ joined by guarded $s_{\min}^{(2)}$ on Class 3 at $z = z_{\text{parent}} + 1.8\Delta z_0$. | Tactile Toggle spring $(\omega_0=32, \zeta=0.82)$ driving knob travel clamped to track $[x_L, x_R]$. ARIA: `role="switch"`, `aria-checked`, `focusable = true`. | `T-API-05` |
| HTML Drag-and-Drop (`draggable`) | `w5_interactive_foreign` | Lifts dragged element clone into Top-Layer `DynamicSlab` (`is_top_layer = true`) at $z_{\text{top}}$ + analytical drop-target highlight ring $f_{\text{slab}}$ + optional Wendland cursor field $\psi(u)$. | Lift/drop spring $(\omega_0=24, \zeta=0.90)$ with deterministic `dragstart -> dragover -> drop -> dragend` FSM. ARIA: `aria-grabbed` / live drag announcements. | `T-API-06` |
| `HTMLMediaElement` State Machine | `w3_tables_media_embed` | Drives temporal spline cursor $\tau \in [0, D]$ for `<video>` (`VuxVideoAsset`) and `<audio>` (PCM/WAV radix-2 FFT spline scope) + deterministic silent/visual-only tick advance on DAC-absent Class 0/1A/1B hosts. | Play/pause/seek/rate/loop deterministic FSM; transport control states projected onto `VuxAriaNode`. | `T-API-07` |

### 4.2 SVG 2.0 Core Analytical Subset — `w5_interactive_foreign.rs` (26 Elements, `DEF-P4-02` & `DEF-P4-04` Remediated)

| SVG Core Tag (`SvgCoreTag`) | VUX-EQ Analytical Representation (Frozen `PaintStyle` / `ClosedContour2D`, Zero Runtime Rasterization) | Mandatory Test ID |
|---|---|---|
| `<svg>` (`Svg`) | Viewport affine map `viewBox` $\to$ 3D frame $\mathbf{T}_{\text{svg}}$, optional clipping slab $f_{\text{slab}}$. | `T-SVG-01` |
| `<g>` (`G`) | Hierarchical transform group accumulating $\mathbf{T}_{\text{child}} = \mathbf{T}_{\text{parent}} \cdot \mathbf{T}_g$ & inherited `MaterialStyle`. | `T-SVG-02` |
| `<defs>` (`Defs`) | Inert reusable equation/gradient/clip/symbol registry (`z = ∅`, indexed by `BTreeMap<String, NodeId>`). | `T-SVG-03` |
| `<use>` (`Use`) | Instanced affine reference to `<defs>` target with explicit ancestor cycle detector (`Err(CyclicReference)`) & depth cap $\le 16$. | `T-SVG-04` |
| `<symbol>` (`Symbol`) | Inert `viewBox`-parameterized reusable vector template instantiated via `<use>`. | `T-SVG-05` |
| `<path>` (`Path`) | Exact parser for `M/L/H/V/Q/T/C/S/A/Z` compiling into `ContourSeg2D` + `PrimitiveGeom::ClosedContour2D` (fills via strict half-open winding) and `Line3D`/`QuadBezier3D`/`CubicBezier3D`/`RationalArc3D` ($\theta \le \pi/2$) strokes. | `T-SVG-06` |
| `<rect>` (`Rect`) | Exact `ExtrudedRoundedRect` slab $f_{\text{slab}}$ ($0 \le r_{xy} \le \min(b_x, b_y)$) + parametric boundary lines & quarter-arcs $\mathbf{R}_2(t)$. | `T-SVG-07` |
| `<circle>` (`Circle`) | Exact `Sphere`/circle SDF $f_{\text{sphere}}$ + 4 rational quadratic quarter-arcs ($w_1 = \sqrt{2}/2$). | `T-SVG-08` |
| `<ellipse>` (`Ellipse`) | Exact `Superellipse3D` ($\varepsilon = 1.0$) + 4 affine-scaled rational quarter-arcs + regularized `sdf_superquadric_f64` ($\varepsilon_1 = \varepsilon_2 = 1.0$, boundary consistency $\le 5 a_{\max}\varepsilon_{\text{reg}}$). | `T-SVG-09` |
| `<line>` (`Line`) | Exact `Line3D` $\mathbf{L}(t)$ + guarded `Capsule` stroke SDF $f_{\text{cap}}(\mathbf{p}; \mathbf{p}_0, \mathbf{p}_1, w_s/2)$. | `T-SVG-10` |
| `<polyline>` (`Polyline`) | Connected sequence of `Line3D` + Minkowski capsule CSG union $\min_i f_{\text{cap},i}$ with exact round/miter/bevel joins. | `T-SVG-11` |
| `<polygon>` (`Polygon`) | `PrimitiveGeom::ClosedContour2D` (`ContourSeg2D::Line`) + strict half-open ray-crossing winding `winding_line_2d_f64` + stroke capsules. | `T-SVG-12` |
| `<text>` (`Text`) | `vux-font` Dual-Mode flat SoA analytical glyph run anchored at `(x, y)` with `text-anchor` alignment (zero OS fonts!). | `T-SVG-13` |
| `<tspan>` (`Tspan`) | Inline styled/shifted sub-run (`dx`, `dy`, `rotate`) within parent `<text>` glyph layout. | `T-SVG-14` |
| `<textPath>` (`TextPath`) | Arc-length parameterized glyph placement along target `<path>` tangent frame $(\mathbf{T}(s), \mathbf{N}(s))$ using Wang/Simpson arc length. | `T-SVG-15` |
| `<linearGradient>` (`LinearGradient`) | `PaintStyle::LinearGradient`: $u(\mathbf{p}) = 0$ if $\lVert\mathbf{p}_1-\mathbf{p}_0\rVert_2^2 \le \varepsilon_0^2$ else $\operatorname{clamp}(\frac{(\mathbf{p}-\mathbf{p}_0)\cdot(\mathbf{p}_1-\mathbf{p}_0)}{\lVert\mathbf{p}_1-\mathbf{p}_0\rVert_2^2}, 0, 1)$ over `gradient_stops` (`DEF-P4-02` guarded!). | `T-SVG-16` |
| `<radialGradient>` (`RadialGradient`) | `PaintStyle::RadialGradient`: solves exact two-circle quadratic $A u^2 + 2 B u + C = 0$ (degenerate $A \approx 0$ linear root, $\Delta < 0$ transparent fallback, valid-radius selection $r(u) = r_0 + u(r_1 - r_0) \ge 0$) over `gradient_stops` (`DEF-P4-02` guarded!). | `T-SVG-17` |
| `<stop>` (`Stop`) | Sorted `GradientStop { offset: [0, 1], color: OklchColor }` appended into `SceneIr.gradient_stops`. | `T-SVG-18` |
| `<clipPath>` (`ClipPath`) | Registers `PrimitiveGeom` in `SceneIr.clip_contours` bound via `MaterialStyle.clip_id`: analytical CSG $\max(f_{\text{shape}}, f_{\text{clip}})$ (Class 1B/3) & 2D analytical clipper (Class 2). | `T-SVG-19` |
| `<mask>` (`Mask`) | Registers mask contour/style bound via `MaterialStyle.mask_id`: analytical clamped-luminance alpha multiplier $\alpha_{\text{out}} = \alpha_{\text{src}} \cdot Y_{\text{mask}}(\mathbf{p})$ from mask equations. | `T-SVG-20` |
| `<pattern>` (`Pattern`) | `PaintStyle::Pattern`: guards $W_t \le \varepsilon_0 \lor H_t \le \varepsilon_0 \implies$ transparent no-op; folds coordinates via Euclidean modulo `(p.x.rem_euclid(W_t), p.y.rem_euclid(H_t))` over `SceneIr.pattern_prims` (zero tile bitmap; `DEF-P4-02` fixed!). | `T-SVG-21` |
| `<title>` (`Title`) | Non-visual accessible name (`VuxAriaNode.name`) for enclosing SVG element. | `T-SVG-22` |
| `<desc>` (`Desc`) | Non-visual accessible long description (`VuxAriaNode` metadata) for enclosing SVG element. | `T-SVG-23` |
| `<view>` (`View`) | Named camera/viewBox preset target switching $\mathbf{T}_{\text{svg}}$ deterministically. | `T-SVG-24` |
| `<a>` (`A`) | Interactive SVG hyperlink group adding focus halo & spring hover detent $(\omega_0=28, \zeta=0.85)$; ARIA `role="link"`. | `T-SVG-25` |
| `<style>` (`Style`) | Embedded `VUX-CSS-3D` rule block scoped to the SVG subtree (`UnsupportedPixelFilter` emitted on pixel `<filter>` refs). | `T-SVG-26` |

### 4.3 MathML Core Analytical Subset — `w5_interactive_foreign.rs` (28 Elements, `MathCoreTag::Msubsup` Verified!)

| MathML Core Tag (`MathCoreTag`) | VUX-EQ Analytical Mathematical Typesetting Equation (`+Y UP` Polarity) | Mandatory Test ID |
|---|---|---|
| `<math>` (`Math`) | Mathematical equation root (`display="inline"` or `"block"`), sets math axis $y_{\text{axis}} = +0.25 s$ and 3D plane $z = z_{\text{parent}} + 1.5\Delta z_0$. | `T-MATH-01` |
| `<mi>` (`Mi`) | Math identifier: single-char italic shear ($\psi = 0.24\text{ rad}$), multi-char upright, via Tier-1 Latin/Greek `vux-font`. | `T-MATH-02` |
| `<mn>` (`Mn`) | Upright tabular-figure numeral run via `vux-font`. | `T-MATH-03` |
| `<mo>` (`Mo`) | Operator run with symmetric spacing (`lspace`/`rspace`); stretchy operators (`∫`, `∑`, `(`, `)`, `[`, `]`, `{`, `}`) emit analytical height-scaled cubic Bézier splines $\mathbf{B}_3(t)$ matching sibling AABB. | `T-MATH-04` |
| `<mtext>` (`Mtext`) | Upright text glyph run embedded inside math layout flow. | `T-MATH-05` |
| `<mspace>` (`Mspace`) | Exact parametric advance box `(width, height, depth)` with $\mathcal{G}_{\text{EQ}} = \emptyset$. | `T-MATH-06` |
| `<ms>` (`Ms`) | String literal run bracketed by analytical quote glyphs (`"`). | `T-MATH-07` |
| `<mrow>` (`Mrow`) | Horizontal grouping container summing child advances and computing unified `[ascent, descent]` for stretchy `<mo>` sizing. | `T-MATH-08` |
| `<mfrac>` (`Mfrac`) | Centered numerator above + denominator below analytical vinculum bar capsule $f_{\text{cap}}(\mathbf{p}; (x_0, y_{\text{axis}}), (x_1, y_{\text{axis}}), t_{\text{rule}}/2)$ (`linethickness="0"` omits bar; malformed arity $\neq 2$ renders safe fallback). | `T-MATH-09` |
| `<msqrt>` (`Msqrt`) | Parametric radical sign polyline + horizontal overbar capsule $f_{\text{cap}}$ automatically scaled to cover radicand `[W, H]` AABB. | `T-MATH-10` |
| `<mroot>` (`Mroot`) | Parametric radical sign (`<msqrt>`) + scaled index expression ($0.58 s$) anchored cleanly in upper-left radical notch (missing index degrades safely to `<msqrt>`). | `T-MATH-11` |
| `<mstyle>` (`Mstyle`) | Inheritable style modifier (`mathsize`, `mathcolor`, `displaystyle`, `scriptlevel`) propagated to subtree. | `T-MATH-12` |
| `<merror>` (`Merror`) | Diagnostic error container wrapping children in red-hue OKLCH analytical border $f_{\text{slab}}$. | `T-MATH-13` |
| `<mpadded>` (`Mpadded`) | Explicit bounding-box padding/offset modifier (`width`, `height`, `depth`, `lspace`, `voffset`) adjusting child transform $\mathbf{T}$. | `T-MATH-14` |
| `<mphantom>` (`Mphantom`) | Invisible layout spacer reserving exact child AABB advance/height while suppressing primitive emission ($\mathcal{G}_{\text{EQ}} = \emptyset$). | `T-MATH-15` |
| `<msub>` (`Msub`) | Base expression + scaled subscript ($0.71 s$) translated by $(W_{\text{base}}, -0.25 s, 0)$ (`+Y UP`). | `T-MATH-16` |
| `<msup>` (`Msup`) | Base expression + scaled superscript ($0.71 s$) translated by $(W_{\text{base}}, +0.42 s, 0)$ (`+Y UP`). | `T-MATH-17` |
| `<msubsup>` (`Msubsup`) | Base expression + vertically aligned simultaneous subscript and superscript with collision-free vertical clearance $\ge 0.12 s$ (`DEF-P3-06`/`DEF-P4-01` fixed!). | `T-MATH-18` |
| `<munder>` (`Munder`) | Base expression + horizontally centered underscript ($0.71 s$) below base descent (stretches accents/underbraces analytically). | `T-MATH-19` |
| `<mover>` (`Mover`) | Base expression + horizontally centered overscript ($0.71 s$) above base ascent (stretches overbar/hat/tilde splines analytically). | `T-MATH-20` |
| `<munderover>` (`Munderover`) | Base expression (e.g., `∑`, `∫`, `lim`) + centered simultaneous lower and upper limit expressions in `displaystyle`. | `T-MATH-21` |
| `<mmultiscripts>` (`Mmultiscripts`) | Generalized tensor pre- and post-subscript/superscript column stacks aligned left/right of base AABB. | `T-MATH-22` |
| `<mprescripts>` (`Mprescripts`) | Structural separator inside `<mmultiscripts>` transitioning parser from post-scripts to pre-scripts ($\mathcal{G}_{\text{EQ}} = \emptyset$). | `T-MATH-23` |
| `<mtable>` (`Mtable`) | 2D mathematical matrix/equation-array layout solver aligning column widths & row baselines centered on $y_{\text{axis}}$ (clamps `columnspan`/`rowspan` $\le 1000$). | `T-MATH-24` |
| `<mtr>` (`Mtr`) | Row container inside `<mtable>` computing unified row ascent/descent. | `T-MATH-25` |
| `<mtd>` (`Mtd`) | Matrix cell container supporting clamped `columnspan`/`rowspan` and centered/left/right alignment inside `<mtr>`. | `T-MATH-26` |
| `<semantics>` (`Semantics`) | Renders primary presentation child while attaching machine-readable `<annotation>` payloads to `VuxAriaNode`. | `T-MATH-27` |
| `<annotation>` (`Annotation`) | Non-visual machine-readable alternate encoding (TeX/LaTeX/Content-MathML string) attached to parent `<semantics>` ARIA metadata. | `T-MATH-28` |

---

## 5. Programmatic Zero-Omission & Finalized SAD-Bijection Audit Receipt (`DEF-P4-07`)

Executed directly against finalized `docs/specs/whatwg_html_elements.json` (SHA-256 `165b6ad2422223da32d6f302a4c9f1d1f96e572fa0ab14212c69c99119c0f7e5`), finalized `docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md`, and finalized `docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md` via `audit_138_matrix.py`, exit code **`0`**:

| Audit Dimension | Expected | Verified | Missing / Diff | Duplicates / Violations | Status |
|---|---:|---:|---:|---:|---|
| WHATWG HTML Elements (`whatwg_html_elements.json`) | 116 | 116 | 0 | 0 | **PASS** |
| WHATWG `<input type="...">` States | 22 | 22 | 0 | 0 | **PASS** |
| Total HTML Matrix Specifications (`116 + 22`) | 138 | 138 | 0 | 0 | **PASS** |
| Finalized SAD Submodule Partition (`w1..w5`: `12+62+22+15+5` + `22` inputs in `w4`) | 138 | 138 | 0 | 0 | **PASS** |
| Finalized SAD Rust Enum Bijection (`HtmlTag` 116, `InputType` 22, `SvgCoreTag` 26, `MathCoreTag` 28 incl. `Msubsup`) | 192 | 192 | 0 | 0 | **PASS** |
| Synchronized SAD Wave 2 IR Types (`VuxElementKind`, `PaintStyle`, `ExtrudedRoundedRect`, `ClosedContour2D`, `VuxImageAsset`, `VuxVideoAsset`, `OwnedRenderInputQ16`) | 7 / 7 | 7 / 7 | 0 | 0 | **PASS** |
| Unique Normative Test IDs (`138` `T-HTML-*` + `7` `T-API-*` + `26` `T-SVG-*` + `28` `T-MATH-*`) | 199 | 199 | 0 | 0 | **PASS** |
| Epics (`E1`–`E8`) & Atomic Stories with Structured `Feature`/`Scenario`/`Given`/`When`/`Then` Gherkin | 8 / 41 | 8 / 41 | 0 | 0 | **PASS** |
| Banned Legacy / Stale Draft Symbols (All 7 Red-Team Remediation Signatures) | 0 | 0 | 0 | 0 | **PASS** |
| Parallel Wave File-Write Disjointness & Acyclic Wave DAG | 0 conflicts | 0 conflicts | 0 | 0 | **PASS** |
| GFM Markdown Table Column Integrity (All Tables) | 0 bad rows | 0 bad rows | 0 | 0 | **PASS** |
