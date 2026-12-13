# VectorUX: A Universal Analytical Equation Specification, Complete Zero-Raster HTML Replacement, and Two-Tier $N$-D $\to$ 3D BSP Compression Architecture

**Authors:** VectorUXFramework Research & Systems Engineering Party  
**Date:** November 27, 2026  
**Repository & Artifact Baseline:** `VectorUXFramework` v0.2.0 (`rustc 1.98.1`, `edition = "2024"`, zero third-party runtime dependencies in Tier 0 kernel and `vux-splat`, `#![forbid(unsafe_code)]` across all workspace crates; publication IEEEtran LaTeX/PDF at `docs/whitepaper/vectorux_whitepaper.tex` / `vectorux_whitepaper.pdf`)  
**Primary Proof Ledger:** `proofs/junit.xml`, `proofs/adr/adr01..adr08.json`, `proofs/adr/adr13_gaussian_splat_kernel.json` (`5/5` PASS), `proofs/adr/adr14_gaussian_splat_runtime_codecs.json` (`5/5` PASS), `proofs/cross_isa/thumbv6m_elf_audit.json` (`15/15` PASS), `proofs/cross_isa/wasm32_parity.json` (`9/9` PASS), `proofs/renders/manifest.json` (`7/7` backends PASS), `proofs/renders/studio_wasm32_webgl2_e2e.json` (`16/16` ACCEPTED), `proofs/whitepaper_pdf_build.json` (`PASS`) — plus `ADR-09..11` (`16/16` PASS), `Appendix F` (`8/8` PASS), and `ADR-12` (`6/7`, `p6` explicitly unwaived as `UNVERIFIED_TOOLCHAIN_MISSING` for absent Lean 4 `lake`)  
**Governing Axiom:** *The Vector Law — "If a device has a display satisfying minimal separability, contrast, temporal realizability, and deterministic addressability axioms, it can render any finite VectorUX Equation Graph with deterministically bounded geometric error and zero raster assets."*

---

## Abstract

Contemporary user interface engines and high-dimensional data visualization stacks suffer from a four-way architectural fracture: fixed-resolution raster entrapment (bitmap/MSDF font atlases, rasterized DOM tiles, OS-drawn controls), hardware Z-buffer and floating-point unit (FPU) lock-in that excludes microcontrollers and physical vector displays, a semantic-visual schism between opaque byte-stream compression and non-invertible scatter projections (t-SNE/UMAP), and severely incomplete HTML parity in 3D UI frameworks ($<10\%$).

We present **VectorUX**, a zero-dependency, pure-Rust analytical architecture uniting three tightly coupled foundations: (1) **`VUX-EQ`**, a dual-representation 3D parametric curve and Signed Distance Field (SDF) mathematical kernel executing under provably bounded dual arithmetic—pure-integer `Q16.16`/`Q2.30`/`i64` with automated camera-relative rebasing for FPU-less bare-metal microcontrollers and pure-Rust `#![no_std]` deterministic `det_f64` transcendentals for host/WebAssembly/GPU hosts; (2) **`vux-html` & `vux-font`**, a **199-specification** zero-raster engine covering the pinned `2026-11-27` WHATWG HTML Living Standard (`116` elements + `22` `<input>` states + `7` interactive APIs + `26` SVG 2.0 Core + `28` MathML Core, explicitly partitioned into **`163` Tier A full layout/interactive**, **`32` Tier B structural/ARIA**, and **`4` Tier C host-delegated/unsupported** specs) backed by a 486-glyph Dual-Mode analytical vector font (`6,088 B` core ROM, `20,254 B` full Tier-1 ROM, `0` collisions across `236,196` bold pairs); and (3) **`vux-bsp`**, a **Two-Tier Decoupled BSP Architecture** separating an $N$-D closed-loop BFOS rate-distortion Data BSP (`VUXB` v1.0) from a Z-buffer-free 3D Render BSP ($\mathcal{T}_{3\text{D}}$) bridged by an $O(N)$ Rank-Revealing SVD + Higham Padé(13) Stiefel manifold geodesic projector.

Empirical execution across three target ISAs (`x86_64-pc-windows-msvc`, bare-metal ARM Cortex-M0+ `thumbv6m-none-eabi`, and `wasm32-unknown-unknown` under Node.js `v24.16.0`), seven display backends (`0 B` hardware Z-buffer across all seven), eight stratified $N$-D corpora (`A1–A5, B1–B3`), and four adversarial query corpora (`C1–C4`) demonstrates: `100.0%` cross-ISA SHA-256 bit-parity across `x86_64` (`-O0`/`-O3`) and zero-import `wasm32`; bare-metal ARMv6-M Class 1A core compilation in **`25,896 B` Flash** and **`1,040 B` SRAM** (`0` `__aeabi_d*`, `0` heap allocations, `3.7517×` smaller math kernel than soft-float `f64`, `227,507` weighted cycles/frame = `16.18×` cycle reduction); `0 B` RAM growth (`23,600 B` constant, `≤ 0.229 px` Hausdorff) from $0.25\times$ to $1000\times$ zoom versus `962.67×` adaptive mesh memory explosion (`540 KB` $\to$ `519.84 MB`); **`0`** 3D occlusion inversions across 36 camera poses and 500 dynamic frames (`1.111×` max split factor, `0` rebuilds) versus **`1,616`** inversions from direct $N$-D projection; and `0`-ULP lossless `VUXB` compression outperforming compact JSON by `3.44×–6.10×` (`f32`), RFC 8949 CBOR by `1.59×–5.67×`, C `zlib` by `1.15×–1.72×`, and Apache Parquet+Zstd by `1.61×–1.76×` (`1.15×–1.25×` vs Arrow IPC+Zstd) on structured corpora while answering direct compressed $O(h)$ queries in `1.0–182.35 μs` scanning `0.83%–2.65%` of stream bytes (`T(15) ∈ [0.9862, 1.0000]`). We equally document all empirically observed boundaries and failure modes, including the Shannon incompressibility floor on i.i.d. noise (`B1`/`B2`), adversarial high-intrinsic-dimension query degradation (`C1`/`C3`, up to `99.96%` scan), the empirical **Coordinate-Coherence Ceiling** explaining why oblique splits beat KD-BSP by `+39.38%` on 32D Sylvester-Hadamard `A5` and `+16.38%` on 16D `A2` yet only `+1.50%` on locally coherent 32D `A1` (`|r_loc| = 0.9971`), high-frequency natural photography vectorization limits (`18.15 dB` PSNR), V8 SSE2 scalar `f64` parity (`0.923×` while Rust Q16 beats Node `BigInt` `52.364×`), and the absent Lean 4 `lake` formal-verification toolchain (`ADR-12 p6`).

---

## 1. Introduction & The Vector Law Axiom

### 1.1 Structural Failure Modes of Contemporary UI & Visualization Stacks

Modern graphical user interface (GUI) frameworks and multi-dimensional analytics pipelines exhibit four persistent architectural defects:

1. **Resolution-Bound Raster Entrapment:** Browser engines, game UI libraries, and OS toolkits materialize discrete pixel buffers at multiple pipeline stages—pre-rasterized font atlases (FreeType, DirectWrite, CoreText, MSDF textures), rasterized DOM compositor tiles under CSS 3D transforms, fixed-DPI bitmap assets, and opaque OS-drawn form popups (`<select>`, `<input type="date|color|file">`). Under steep 3D perspective ($75^\circ$ tilt) or $10\times$–$1000\times$ zoom, raster intermediates either blur/pixelate (`250 px` Hausdorff error for 48 ppem bitmaps at $1000\times$) or trigger $O(z^2)$ texture-memory explosion (`11.20 GB` at $100\times$ re-rasterization).
2. **Hardware Stratification & Z-Buffer Lock-In:** Conventional 3D UI frameworks presuppose IEEE-754 hardware FPUs, megabyte-scale RGBA framebuffers, hardware Z-buffers, and programmable GPU shaders. On an ARM Cortex-M0+ microcontroller driving a $400 \times 240$ 1-bit Sharp Memory LCD (`12,000 B` VRAM, `32 KB` SRAM), a 16-bit Z-buffer demands `192,000 B` ($6\times$ total SRAM); on an irreversible HPGL pen plotter or additive XY CRT oscilloscope, a Z-buffer is physically impossible.
3. **The Semantic-Visual Schism in Multi-Dimensional Data:** High-dimensional structured tables ($N \ge 4$ attributes, $M$ records) force engineers into mutually incompatible encodings: raw JSON/CSV incurs severe byte overhead and $O(M)$ full scans; general-purpose byte-stream codecs (`zlib`, `brotli`, `lz4`) destroy spatial locality and require sequential decompression before querying; and non-linear visual embeddings (t-SNE, UMAP) are stochastic, non-invertible, and unsuitable for exact machine querying.
4. **Fragmented Specification Parity:** Existing 3D UI toolkits implement $<10\%$ of the WHATWG HTML Living Standard, falling back to flat 2D DOM overlays that break 3D occlusion, accessibility, and portability.

### 1.2 Formal Display Tuple, Admissibility Axioms & Computability Theorem

A physical or virtual display apparatus is formally specified as a 4-tuple $D = (\Omega, \Phi, \Gamma, \kappa)$:

1. **Addressable Spatial Domain ($\Omega$):** A compact metric space $(\Omega, d_\Omega) \subset \mathbb{R}^2$ operating either as a *Discrete Lattice* $\Omega_{\text{lat}}$ ($W \times H$ grid with pitch $\Delta x, \Delta y > 0$, spatial quantum $\delta_D \triangleq \min(\Delta x, \Delta y) > 0$, and covering radius $\rho_D = \frac{1}{2}\sqrt{\Delta x^2 + \Delta y^2}$) or a *Continuous Stroke/Beam Domain* $\Omega_{\text{cont}} = [0, W_{\text{phys}}] \times [0, H_{\text{phys}}]$ with $\delta_D \triangleq \max(\Delta_{\text{DAC}}, \frac{1}{2}\text{FWHM}_{\text{spot}}) > 0$.
2. **Temporal Refresh Capability ($\Phi$):** $\Phi = (f_{\min}, f_{\max}, \tau_{\text{lat}}, \mu_{\text{sync}})$ permitting bistable zero-power devices ($f_{\min} = 0\text{ Hz}$ for E-Ink, Braille, plotters) through $120\text{ Hz}$ XR HMDs.
3. **Chromatic / Luminance Quantization Space ($\Gamma$):** $\Gamma = (\mathcal{C}_D, b_L, \mathbf{Q}_\Gamma)$ mapping perceptual OKLCH color into $b_L \ge 1$ physically distinguishable optical or tactile states via deterministic gamut mapping (exact multi-level $4\times 4$ Bayer dithering on Class 0/1A; OKLCH $\to$ linear sRGB on Class 1B–3).
4. **Compute & Execution Class ($\kappa$):** $\kappa = (\text{class}, M_{\text{sram}}, M_{\text{flash}}, \text{arith}, \text{raster\_mode})$ mapped across five canonical hardware classes (Table 1.1).

**Vector-Law Admissibility Axioms (A1–A4):** A display $D$ is Vector-Law Admissible iff:
- **A1 (Spatial Separability):** $\operatorname{diam}_x(\Omega) \ge \delta_D$, $\operatorname{diam}_y(\Omega) \ge \delta_D$, and for discrete lattices $|\Omega| \ge 4$ (minimum $2 \times 2$ addressable dots; $0\times 0$ is a safe empty no-op and $1\times 1$ preserves semantic ARIA state only).
- **A2 (State Contrast):** $|\Gamma| \ge 2$ with distinguishable states $L(s_1) > L(s_0)$ (optical contrast $>1$ or tactile elevation $h(s_1) > h(s_0)$).
- **A3 (Finite Temporal Realizability):** Any finite polyline ($\ell < \infty$) or lattice update ($|\Omega| < \infty$) finishes in $T_{\text{frame}} < \infty$.
- **A4 (Deterministic Spatial Addressability):** A total deterministic viewport map $\mathcal{V}_D: [-1, 1]^2 \to \Omega$ exists with quantization error $\le \frac{1}{2}\delta_D$ per axis.

**Theorem 1.1 (Vector Law Computability & Bounded Chordal Projection):** *For any admissible display $D = (\Omega, \Phi, \Gamma, \kappa)$, perspective or orthographic projection $\Pi$ with $z_{\text{near}} > 0$, and finite VectorUX Equation Graph $\mathcal{G}_{\text{EQ}} = (V, E, \mathcal{E})$ whose parametric primitives are subdivided in view space until every control point satisfies $z_i \ge z_{\text{near}} > 0$ (strictly positive rational weights) under arithmetic rounding error $\epsilon_{\text{arith}} < \frac{1}{2}\delta_D$, there exists a deterministic, terminating projection operator $\Phi_c(\mathcal{S}, \Pi)$ such that:*
1. *Every projected parametric curve $\tilde{\gamma}_v = \Pi_{xy} \circ \gamma_v$ is approximated by a finite polyline $\hat{\gamma}_v$ of $N_v = \max(1, \lceil\sqrt{M_v^{\text{proj}} / (8(\frac{1}{2}\delta_D - \epsilon_{\text{arith}}))}\rceil)$ segments with total Hausdorff error $\epsilon_{\text{total}} \le \frac{1}{2}\delta_D$ (bounded by $D_{\max}=16$ on fixed-stack Class 0/1A).*
2. *Every implicit SDF primitive $f_v$ localizes $\partial \mathcal{S}_v$ to $\le \frac{1}{2}\delta_D$ per axis via adjacent-site sign detection ($b_L = 1$) or screen-space gradient-normalized analytical coverage ($b_L > 1$):*
   $$\alpha(\mathbf{q}) = \operatorname{clamp}\!\left(\frac{1}{2} - \frac{f_v(\mathbf{q})}{\max\!\big(\delta_D \|\nabla_{\text{screen}} f_v(\mathbf{q})\|_2,\; \varepsilon_{\text{grad}}\big)},\; 0,\; 1\right), \qquad \varepsilon_{\text{grad}} = 10^{-12}$$
3. *Global 3D visibility is resolved deterministically with **$0\text{ B}$ Z-buffer memory** via Tier 2 Render BSP $\mathcal{T}_{3\text{D}}$ in $\Theta(|\mathcal{T}_{3\text{D}}|)$ node visits and bounded stack depth $h_{\text{render}} \le 64$.*

### 1.3 Canonical Five-Class Display Hardware Taxonomy

| Attribute | **Class 0 (`braille_tty`)** | **Class 1A (`mono_1bit`)** | **Class 1B (`rgb_raster`)** | **Class 2 (`svg_path`, `plotter_hpgl`, `canvas2d_js`)** | **Class 3 (`webgl2_sdf`)** |
|---|---|---|---|---|---|
| **Target Hardware** | VT100/Kitty TTY ($80{\times}24$–$240{\times}80$), Unicode Braille `U+2800..U+28FF`, Refreshable Braille | FPU-less MCUs: ARM Cortex-M0/M0+ (`thumbv6m`), RV32IM; SSD1306 ($128{\times}64$), Sharp MemLCD, E-Ink | Headless CI Golden Oracle, CPU WASM, `/dev/fb0` | SVG 2.0, HPGL-2 plotters ($1016\text{ DPI}$), XY CRT DACs, analytical Canvas2D JS | WebGL2 (GLSL 300 es) / WebGPU / Vulkan / Metal GPUs, XR HMDs |
| **Memory Budget** | $\le 8,192\text{ B}$ UTF-8 PTY frame ($80{\times}24$ mono $= 5,784\text{ B}$) | `#![no_std]`, `0` heap; SRAM $\le 16\text{ KB}$, Flash $\le 64\text{ KB}$ (core $\le 32\text{ KB}$) | Host RAM | Plotter FIFO to Host RAM | GPU RGBA32F equation textures (zero bitmap atlases) |
| **Arithmetic Kernel** | Pure-integer `Q16.16`/`Q2.30`/`i64` on $\mathcal{D}_Q = [-128, 128]$ | **100% Integer** `Q16.16`/`Q2.30`/`i64` (**`0` floats, `0` 64-bit DDA inner ops**) | Pure-Rust `det_f64` with CPU camera-relative rebasing | Pure-Rust `det_f64` | CPU `det_f64` camera-relative rebasing $\to$ GPU `f32` (`0.0 px` drift @ $1000\times$) |
| **Visibility & Z-Buffer** | **`0 B`** Z-buffer (Tier 2 BSP BTF) | **`0 B`** Z-buffer (Tier 2 BSP BTF) | **`0 B`** Z-buffer (BTF Porter-Duff) | **`0 B`** Z-buffer (FTB hidden-line clip for HPGL; BTF for SVG/Canvas2D) | **`0 B`** Z-buffer (Tier 2 BSP order-independent transparency) |

### 1.4 Why Existing Stacks Fail Universality

Published rendering and data systems address isolated corners of this design space rather than the full hardware and specification envelope: FreeType and MSDF (Chlumský, 2015) rely on fixed-resolution glyph textures; Loop & Blinn (2005) and Lengyel's Slug (2017; US Patent `10,373,352` dedicated to the public domain on March 17, 2026 via USPTO Form SB/43) provide exact GPU curve evaluation on Class 3 hardware only—VectorUX directly adopts Lengyel/Slug banded ray-winding for Class 3 Mode 2 typography while unifying it with Class 0–2 evaluators; Pathfinder 3, Vello, Rive, and Skia Graphite target 2D planar rendering without 3D BSP occlusion or 199-spec HTML parity; Dear ImGui, Three.js UI, and WebXR DOM Overlays depend on GPU rasterization and cover $<10\%$ of HTML; and in data representation, Parquet/Arrow and general entropy codecs (`zlib`/`brotli`/`lz4`) offer no native 3D visibility hierarchy while R-Trees (Guttman, 1984) have overlapping bounding boxes that prohibit acyclic painter's order and t-SNE/UMAP (van der Maaten & Hinton, 2008; McInnes et al., 2018) sacrifice invertibility and determinism.

---

## 2. Mathematical Kernel (`VUX-EQ`) & Deterministic Dual-Arithmetic

All six core crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-cli`) enforce `#![forbid(unsafe_code)]`, zero third-party dependencies, and strict finite-input validation (`NaN`/`±Inf` $\to$ `Err(VuxError::NonFiniteInput)`).

### 2.1 Parametric 3D Curves, Wang's Formula & De Casteljau Contraction

Every `VUX-EQ` primitive exposes unified parametric and implicit SDF semantics from a single `Copy` representation (`PrimitiveGeom`):

1. **Quadratic & Cubic Bézier Curves:** $\mathbf{B}_2(t) = (1-t)^2\mathbf{P}_0 + 2(1-t)t\mathbf{P}_1 + t^2\mathbf{P}_2$ and $\mathbf{B}_3(t) = \sum_{i=0}^{3}\binom{3}{i}(1-t)^{3-i}t^i\mathbf{P}_i$ with exact second-derivative bound $\sup_{t\in[0,1]}\|\mathbf{B}_3''(t)\|_2 = 6\max(\|\Delta^2\mathbf{P}_0\|_2, \|\Delta^2\mathbf{P}_1\|_2)$. By Wang's formula and Peano/Rolle chordal error, flat polyline approximation satisfies $\epsilon_{\text{chord}} \le \frac{3}{4\cdot 4^D}\max(\|\Delta^2\mathbf{P}_0\|_2, \|\Delta^2\mathbf{P}_1\|_2)$ after $D$ De Casteljau midpoint subdivisions (halving chordal error by $4\times$ per level, capped at $D_{\max}=16$ with diagnostic `DepthCapExceeded` on fixed-stack Class 0/1A hardware). Before perspective projection, view-space De Casteljau clipping subdivides until $\min_i z_i \ge z_{\text{near}} > 0$, eliminating negative homogeneous weights (e.g., $z_{\text{ctrl}} = [1.0, -0.5, 1.0, 1.0]$).
2. **Rational Conics & Clamped NURBS:** Circular arcs with sweep $\theta > \frac{\pi}{2}$ subdivide to $\lceil 2\theta/\pi \rceil$ sub-arcs ensuring $w_1 = \cos(\theta/2) \ge \frac{\sqrt{2}}{2}$. Clamped degree-$p$ NURBS over valid knot vectors ($u_0 = \dots = u_p < u_{p+1} \le \dots \le u_n < u_{n+1} = \dots = u_{n+p+1}$, interior multiplicity $\le p$) evaluate via exact Cox-de Boor recursion:
   $$\mathbf{C}(u) = \frac{\sum_{i=0}^{n} N_{i,p}(u)w_i\mathbf{P}_i}{\sum_{i=0}^{n} N_{i,p}(u)w_i}, \qquad N_{i,k}(u) = \frac{u - u_i}{u_{i+k} - u_i}N_{i,k-1}(u) + \frac{u_{i+k+1} - u}{u_{i+k+1} - u_{i+1}}N_{i+1,k-1}(u), \quad \frac{0}{0} \triangleq 0$$
   preserving partition of unity $\sum_i N_{i,p}(u) = 1$ within $\le 2.22\times 10^{-16}$.
3. **Bounded Half-Octant Superellipses, Max-Normalized Superquadrics & Centripetal Catmull-Rom:** For convex superellipses $\varepsilon \in (0, 2]$, re-parameterizing each symmetric half-octant over $u \in [0, 2^{-\varepsilon/2}]$ via $x = au, \; y = b(1 - u^{2/\varepsilon})^{\varepsilon/2}$ enforces uniform derivative bound $|dy/du| \le b/a$ everywhere. For 3D superquadrics (Barr, 1981) with semi-axes $(a_1, a_2, a_3)$ and $q_i = 2/\varepsilon_i$, max-normalized regularized evaluation with $\varepsilon_{\text{reg}} = 10^{-12}$ eliminates both large-coordinate power overflow and axis-singularity gradients:
   $$\tilde{u}_i = \sqrt{(p_i/a_i)^2 + \varepsilon_{\text{reg}}^2}, \quad r_{xy} = \max(\tilde{u}_x, \tilde{u}_y), \quad \tilde{s}_{xy} = r_{xy}\!\left[\left(\frac{\tilde{u}_x}{r_{xy}}\right)^{q_2} + \left(\frac{\tilde{u}_y}{r_{xy}}\right)^{q_2}\right]^{1/q_2}$$
   $$M = \max(\tilde{s}_{xy}, \tilde{u}_z), \quad \tilde{R} = M\!\left[\left(\frac{\tilde{s}_{xy}}{M}\right)^{q_1} + \left(\frac{\tilde{u}_z}{M}\right)^{q_1}\right]^{1/q_1}, \quad \tilde{f}_{\text{SQ}}(\mathbf{p}) = \frac{\tilde{R}(\mathbf{p}) - 1}{\max(\|\nabla \tilde{R}(\mathbf{p})\|_2, 10^{-12})}$$
   In `adr02_dual_ir.json`, regularized superquadric boundary consistency measures **`0.000216 × (a_max · 10⁻¹²)`** (well inside `≤ 5.0`), and exact SDF scale-relative boundary error is **`0.0`**. Centripetal Catmull-Rom ($\alpha = 0.5$) guards coincident control points against `0/0` NaNs.

### 2.2 Exact 2D/3D Signed Distance Fields, Winding & Smooth CSG

- **Exact 3D Primitives:** Sphere $f(\mathbf{p}) = \|\mathbf{p}-\mathbf{c}\|_2 - r$; Capsule $f(\mathbf{p}) = \|\mathbf{p}-\mathbf{a} - h(\mathbf{b}-\mathbf{a})\|_2 - r$ with $h = \operatorname{clamp}(\frac{(\mathbf{p}-\mathbf{a})\cdot(\mathbf{b}-\mathbf{a})}{\|\mathbf{b}-\mathbf{a}\|_2^2}, 0, 1)$ (degenerate $\mathbf{a}=\mathbf{b} \implies$ Sphere); RoundedBox $f(\mathbf{p}) = \|\max(\mathbf{q}, \mathbf{0})\|_2 + \min(\max(q_x, q_y, q_z), 0) - r$ where $\mathbf{q} = |\mathbf{p}| - (\mathbf{b} - r\mathbf{1})$; Torus $f(\mathbf{p}) = \sqrt{(\|\mathbf{p}_{xy}\|_2 - R)^2 + p_z^2} - r_t$.
- **Thin 3D UI Slab (`ExtrudedRoundedRect`):** To prevent 3D rounded-box collapse when corner radius $r_{xy}$ exceeds half-thickness $h_z$, UI buttons, pills, and panels evaluate exact rounded extrusion of the 2D rounded rectangle $f_{\text{rbox},2\text{D}}$ with $r_{xy} \le \min(b_x, b_y)$ and $r_b \le \min(h_z, r_{xy})$:
  $$\mathbf{w} = \big(f_{\text{rbox},2\text{D}}(\mathbf{p}_{xy}; \mathbf{b}_{xy}, r_{xy}) + r_b,\; |p_z| - (h_z - r_b)\big), \quad f_{\text{ext}}(\mathbf{p}) = \min(\max(w_x, w_y), 0) + \|\max(\mathbf{w}, \mathbf{0})\|_2 - r_b$$
- **Origin-Shifted Quadratic Bézier SDF & Half-Open Winding:** Shifting coordinates by $\mathbf{q}_i = \mathbf{P}_i - \mathbf{p}$ prior to solving the depressed cubic $t^3 + pt + q = 0$ (Cardano/Viète) eliminates catastrophic cancellation at $10^6$-shifted coordinates and $10^9$-distant cusps ($\le 10^{-14}$ relative error). Closed planar contours classify interior/exterior strictly via the half-open horizontal ray winding rule ($y_0 \le 0 < y_1 \implies +1$, $y_1 \le 0 < y_0 \implies -1$), guaranteeing zero double-counting at V-tips.
- **1-Lipschitz Guarded Smooth Union & Optimal-Transport Morph:** Quadratic smooth minimum $s_{\min}(a, b; k) = \min(a, b) - \frac{k}{4}\max(1 - |a-b|/k, 0)^2$ guards $a = b = +\infty$ and satisfies $|\nabla s_{\min}| \le 1$; disjoint morphing blends shapes via centroid-transported SDF interpolation avoiding topological pinch-off.

### 2.3 Deterministic Dual-Arithmetic: Integer `Q16.16`/`Q2.30`/`i64` & Pure-Rust `det_f64`

VectorUX eliminates cross-platform numerical drift and soft-float overhead via two strictly isolated arithmetic tiers gated by Cargo feature `f64` (OFF under `--no-default-features` for Class 1A MCUs):

1. **Class 0 / Class 1A Pure-Integer Kernel (`vux-math::q16`):** Operates on pre-clipped local coordinates $\mathcal{D}_Q = [-128, +128]$ (`i32` Q16.16, $\Delta_Q = 2^{-16}$, $\epsilon_q = 2^{-17}$) with UB-free unsigned-magnitude round-to-nearest-even (`round_rne_shift`), unshifted `i64` Q32.32 dot products (`dot64_q32`, eliminating the `181.02` saturation cliff), exact `u64` integer square root (`norm_q16`), **30-step `u64` binary restoring division** for capsule parameter $h_{Q30} \in [0, 2^{30}]$ (keeping remainders $< 2^{51} \ll 2^{64}$ with zero `u128`), and `i32` **Q2.30** rotation matrices and BSP normals ($\epsilon_M = 2^{-31}$), evaluating planes in un-truncated `i64` Q46:
   $$s_{Q46} = \sum_{i=1}^{3} \operatorname{i64}(n_i^{(Q30)})\cdot\operatorname{i64}(p_i^{(Q16)}) - \big(\operatorname{i64}(d_v^{(Q16)}) \ll 30\big)$$
   Verified empirically in `proofs/adr/adr03_q16_vs_softfloat.json` and `adr02_dual_ir.json`: core SDF max error **`0.000016`** ($\le 3\Delta_Q = 4.58\times 10^{-5}$), grazing capsule max error **`0.000017`**, depth-16 $SO(3)$ chain drift **`0.000078`** ($\le 4.397\times 10^{-4}$; legacy Q16 fails at `0.002625` with `3` SDF overflows), **`0 / 50,000`** Q46 BSP sign flips outside $|s_v| < 2^{-14}$, clean `30`-case `eps_grad`/`eps_reg` conditioning across extreme zoom/grazing regimes (`0.000216 × a_max·1e-12` superquadric bound), and PASS on automated camera-relative scene rebasing into local `[-128, +128]` `Q16.16` tiles under deep world coordinates and zoom.
2. **Class 1B / 2 / 3 Pure-Rust `#![no_std]` `det_f64` (`vux-math::det_f64`):** Bans all OS CRT `libm` calls and hardware FMA contraction (`mul_add` never called) and preserves full IEEE-754 binary64 normals and subnormals down to `5e-324`. Implements exact 54-bit integer-rounded `sqrt_f64` ($\le 0.5\text{ ULP}$), 4-part Cody-Waite ($|x| \le 2^{19}\frac{\pi}{2}$) + **1280-bit (`20 × u64`) Payne-Hanek** range reduction ($\le 1.0\text{ ULP}$ to `f64::MAX`), half-angle cancellation-free `acos_f64` near $|x| \to 1$, and FMA-free Veltkamp-Dekker double-double `ln_f64_dd`/`exp_f64_dd` powering `pow_f64` ($\le 2.0\text{ ULP}$). Cross-ISA SHA-256 verification (`proofs/cross_isa/wasm32_parity.json`) confirms `100.0%` bit-identical digests across `x86_64 -O0`, `x86_64 -O3`, and `wasm32-unknown-unknown -O3`.

### 2.4 Closed-Form 3-Branch Kinematics, RK4 Vector Fields & Dual OKLCH Color

- **3-Branch Dimensionless Spring-Damper ODE & $C^\infty$ Lyapunov Settling:** For $\ddot{\mathbf{u}} + 2\zeta\omega_0\dot{\mathbf{u}} + \omega_0^2\mathbf{u} = \mathbf{0}$, define $\tau = \omega_0 t$, $\alpha t = \zeta\tau$, and $\sigma t^2 = \tau^2(1-\zeta)(1+\zeta)$:
  1. *Near-Critical ($|\sigma t^2| \le 10^{-3}$):* 4-term dimensionless Taylor series ($c_0, \tilde{s}_1$, truncation $<2.5\times 10^{-17}$, zero $\omega_0^2$ overflow even at $\omega_0 = 10^{160}, t = 10^{-160}$).
  2. *Underdamped ($0 \le \zeta < 1$):* Exact damped harmonic form in $\tilde{q} = \sqrt{(1-\zeta)(1+\zeta)}$.
  3. *Overdamped ($\zeta > 1$):* Cancellation-free `expm1` formulation with slow root $r_1 t = -\tau/(\zeta + s)$ matching 60-digit `Decimal` within $\le 3.62\times 10^{-14}$.
  Settling time $T_{\text{settle}} = \frac{1}{\omega_0\gamma(\zeta)}\ln(E_0/\epsilon_{\text{eff}})$ derives from the $C^\infty$ Lyapunov matrix $P = \begin{pmatrix} 1+2\zeta\delta & \delta \\ \delta & 1 \end{pmatrix}$ ($\delta = \frac{\zeta}{1+\zeta^2}$), continuous across $\zeta = 1$, bounding both position and velocity, and mapping $\zeta = 0$ cleanly to `settle_ticks = u32::MAX` in the Q2.30 discrete stepper `SpringStepperQ30`.
- **Stagnation-Guarded RK4 Vector Fields:** Regularized Plummer gravity wells, Lamb-Oseen vortices, and compact $C^2$ Wendland cursor fields integrate streamlines via all-stage stagnation-guarded RK4 ($h_{\text{try}}L_{\text{loc}} \le 2.5$, empirical convergence order $p \in [3.95, 4.05]$), converting accepted steps to $C^1$ cubic Bézier Hermite spans; Q16 finite differences fix $h = 2^{-6}$.
- **Dual-Operator OKLCH Color & Clamped WCAG 2.1:**
  - *Operator A (Data-Visualization Cylinder):* Non-saturating algebraic bijection $\phi(u) = \frac{1}{2}(1 + \frac{u}{1+|u|})$ maps unbounded attributes into a cusp-free sRGB-interior analytical cylinder $L \in [0.35, 0.80]$, $C_{\text{env}}(L) = C_0\sin(\frac{\pi(L-0.15)}{0.80})$ with **$C_0 = 0.08 < C_0^* = 0.081749$**, guaranteeing $100\%$ linear sRGB $\in [0.00130, 0.71043] \subset (0, 1)^3$ and $\partial_H C_{\text{env}} \equiv 0$.
  - *Operator B (Full-sRGB UI & `<input type="color">` Picker):* Exact Ottosson (2020) `OKLCH` $\leftrightarrow$ `sRGB` transform with 52-step exact sRGB boundary max-chroma solver and $[0,1]^3$-clamped WCAG 2.1 contrast ratio $\in [1, 21]$.

---

## 3. Complete 199-Spec Zero-Raster HTML Replacement (`vux-html` & `vux-font`)

### 3.1 Dual-Mode Analytical Vector Font Engine (`vux-font`)

`vux-font` (`#![no_std]`, `#![forbid(unsafe_code)]`) replaces FreeType/DirectWrite/CoreText and bitmap/MSDF atlases with a two-mode analytical vector typeface:

- **Mode 1 (Single-Stroke Minkowski Centerline ROM — Class 0, 1A, 2 Plotters):** Uses `u16` BMP codepoints, `8 B` `GlyphMetaCompact` headers, `i8` Q6.2 quantized commands, and sparse 8-band envelopes. Verified in `proofs/adr/adr06_font_modes.json` and `proofs/cross_isa/thumbv6m_elf_audit.json`:
  - **Total Tier-1 Analytical Glyphs:** **`486`** unique glyphs (`>= 449` spec floor) covering ASCII, Latin-1 Supplement, Math/Greek/UI/Box-Drawing, Hebrew, Arabic isolated/contextual, Hiragana, Katakana, Kanji/Ruby, combining marks, and `.notdef`.
  - **Modular ROM Sizes:** Core ASCII+UI (`rom_core.rs`) = **`6,088 B`** ($\le 10\text{ KB}$), Latin-1 = `4,124 B`, RTL = `4,091 B`, CJK = `5,951 B`; largest modular Class 1A deployment (`core + CJK`) = **`12,039 B`** ($\le 24\text{ KB}$); complete 486-glyph Tier-1 Mode 1 ROM = **`20,254 B`** ($\le 32\text{ KB}$).
- **Mode 2 (Multi-Master Closed Quadratic Bézier Outlines — Class 1B, 2 SVG, 3 WebGL2):** Eliminates the non-polynomial parallel-offset fallacy by linearly interpolating topologically matched light/regular/bold master control points, preserving crisp corners and exact quadratic closure for public-domain Lengyel/Slug banded ray-winding on WebGL2 (`44` Slug bands verified in `adr06`, `ΔRAM = 0 B` from $1\times$ to $1000\times$, max contour Hausdorff error **`0.006132 px`** across $0^\circ$–$75^\circ$ tilts).
- **Collision-Safe Bandwise Analytical Kerning, BiDi & Nyquist Floor:** Eliminates $O(|\mathcal{G}|^2)$ kerning tables by evaluating 8 horizontal contour bands with normalized log-sum-exp optical clearance (exact $g_{\min}$ on integer Q16) and a non-inverting outer collision clamp $\max(d_{\text{coll}} - g_{\min}, \min(d_0(w) - g_{\text{opt}}, +\kappa_{\max}))$. Exhaustive verification across all **$486^2 = 236,196$ bold glyph pairs** recorded **`0` collisions in `f64`**, **`0` collisions in `Q16`**, **`0` NaNs**, and natural optical kerning (`AV = -0.201646 em`). Full UAX #9 BiDi (depth cap `125`), UAX #29 grapheme clustering (Zalgo combining cap `8` + orphan guard + astral `.notdef`), multi-script shaping stress tests (Arabic/Hebrew BiDi + diacritics, CJK ideographs, `75°` tilt), ear-clipping contour stress hardening, and Theorem 3.2 `5×7` pixel Nyquist legibility enforcement are verified in `adr06_font_modes.json`.

### 3.2 Complete 199-Spec WHATWG 2026 HTML + SVG + MathML Architecture (`vux-html`)

Anchored to the pinned `2026-11-27` WHATWG inventory (`docs/specs/whatwg_html_elements.json`, SHA-256 `0cd2426d...`), `vux-html` partitions all **199 normative specifications** (`116` HTML elements + `22` `<input>` states + `7` interactive APIs + `26` SVG 2.0 Core elements + `28` MathML Core elements) into an explicit behavioral compliance matrix—**`163` Tier A (Full Layout + Interactive Semantics)**, **`32` Tier B (Structural/ARIA Semantics)**, and **`4` Tier C (Host-Delegated / Unsupported Capability)**—with formalized host-bridge diagnostics and opt-in analytical SDF filter approximations (`UnsupportedPixelFilter` fallback) compiled through an iterative depth-10,000-safe parser and 5 disjoint parallel Rust submodules returning `ChildControl { Descend, SkipChildren }`:

| Submodule (`crates/vux-html/src/`) | Normative Spec Coverage (Total = **199**) | Key 3D Analytical Equation & Runtime Contracts |
|---|---|---|
| `w1_document_meta.rs` | **12 HTML** (`html`..`slot`, `autonomous-custom-element`) + `is=""` API | VUX-CSS-3D cascade (`--vux-depth`, OKLCH tokens), immutable equation-DAG sharing for `<template>`/`<slot>`, declarative headless `<script>` ticks |
| `w2_sections_text.rs` | **62 HTML** (sections, flow, lists, inline, BiDi, Ruby) + `contenteditable` | 3D Flow/Flex/Grid solver, `ExtrudedRoundedRect` panels, UTF-8 piece-table inline editing SDFs, dynamic `<rt>` Ruby anchor above base AABB |
| `w3_tables_media_embed.rs` | **22 HTML** (10 table + 12 media/embed/canvas/portal) + `HTMLMediaElement` | $O(\log R)$ Fenwick-tree virtualized 3D `<table>`, bounded `VuxEquationCanvas`, offline `.vux-img` BFOS vectorizer, `.vux-vid` OT morph, real WAV+FFT `<audio>`, depth-8 cyclic-safe `<iframe>` portals |
| `w4_forms_inputs.rs` | **15 HTML** + **22 `<input>` states** + `switch` API | Zero OS widgets; 3D OKLCH torus + LC slice `<input type="color">`; ISO-8601 proleptic calendar (53-week & leap-year exact); zero-cleartext `<input type="password">` (`\bullet` SDFs only); WHATWG `<selectedcontent>` cloning |
| `w5_interactive_foreign.rs` | **5 HTML** (`details`, `summary`, `dialog`, `svg`, `math`) + **26 SVG 2.0** + **28 MathML Core** + `popover`, `commandfor`, `draggable` | Top-Layer dynamic BSP slabs for `<dialog>`/`popover`; cyclic `<use>` depth-16 guard & `UnsupportedPixelFilter` diagnostic; full fraction/radical/matrix/underover MathML layout |

**Bounded Zero-Raster `<canvas>` & Offline Raster Vectorization (`adr08_canvas_media.json`):** `VuxEquationCanvas` enforces a strict command ring ($C_{\max} = 65,536$) with $O(1)$ full `clearRect` (`0 B` ΔRAM over 10,000 clears, `0.0 μs` median / `0.1 μs` p99), 2-stage compaction (opaque BSP occlusion cull + `0.75 · C_MAX = 49,152` FIFO watermark emitting `CanvasRingEviction`, `0.219 μs` amortized draw, `3.020 ms` p99 compaction), continuous RK4 vector-field drawing, and deterministic `PixelMutationRejected` diagnostics on legacy raster pixel mutation attempts. Legacy raster `<img>` assets ingest offline via BFOS/OKLab hierarchical vectorization into `.vux-img` closed polygons (`0.0 src-px` source localization error and `0.0 viewport-px` edge roughness at $100\times$ zoom on structured UI/CAD/gradient inputs, vs. `50.0 px` staircase artifacts on raw bitmaps).

---

## 4. Two-Tier Coupled BSP Compression & Native 3D Visualization (`vux-bsp`)

### 4.1 Theorem of Projection Separation: Why Tier 1 ($\mathcal{T}_N$) Must Decouple from Tier 2 ($\mathcal{T}_{3\text{D}}$)

A tempting fallacy in multi-dimensional BSP visualization is attempting to traverse an $N$-D oblique Data BSP $\mathcal{T}_N$ directly in painter's order after projecting its leaves to 3D via an orthonormal 3-frame $\mathbf{U}_3 \in \mathbb{R}^{3 \times N}$. This fails geometrically: an $N$-D hyperplane $H_v = \{\mathbf{x} : \mathbf{n}_v^\top \mathbf{x} = d_v\}$ yields disjoint 3D projected half-spaces under $\mathbf{U}_3$ **if and only if** $\mathbf{n}_v \in \operatorname{rowspan}(\mathbf{U}_3)$. Whenever $\mathbf{n}_v$ has any non-zero orthogonal component $\mathbf{n}_{v,\perp} = (I_N - \mathbf{U}_3^\top \mathbf{U}_3)\mathbf{n}_v \neq \mathbf{0}$, points from $H_v^-$ and $H_v^+$ project onto overlapping 3D volumes, producing catastrophic occlusion inversions.

VectorUX enforces strict two-tier decoupling:
- **Tier 1 ($\mathcal{T}_N$ in $\mathbb{R}^N$):** Handles $N$-D space partitioning, BFOS rate-distortion pruning, lossless/lossy encoding, and $O(h)$ machine querying.
- **Tier 2 ($\mathcal{T}_{3\text{D}}$ in $\mathbb{R}^3$):** Independently partitions the $K$ projected 3D leaf superquadrics/polytopes (or native 3D UI primitives) along 3D oriented planes using Fuchs-Kedem-Naylor (1980) iterative explicit-stack traversal ($h_{\text{render}} \le 64$, `512 B` SRAM) with explicit coplanar emission when $s_v(\mathbf{e}) = 0$, non-capped convex portal intervals for curved SDFs, and a two-level static-backdrop + dynamic-slab updater for 60 FPS interaction.

**Empirical Proof (`proofs/adr/adr05_two_tier_bsp.json`):** Across `36` camera poses (including exact coplanar eyepoints $s_v(\mathbf{e}) = 0$), Tier 2 $\mathcal{T}_{3\text{D}}$ produces **`0` occlusion inversions** against an independent `f64` ray-cast oracle, whereas the direct $N$-D projection negative control suffers **`1,616` inversions**. Static 2,000-primitive UI builds finish in **`2.705 ms`** ($\rho = 1.0$, max depth `11`), 32/64-slab dynamic updates take **`0.011 ms` / `0.016 ms`** (**`168×`** faster than full rebuild), live Stiefel $K=512$ full rebuilds complete in **`2.211 ms` p99** (`1.531 ms` p50), desktop BTF traversal takes **`0.003 ms`**, and the 500-frame continuously moving translucent/opaque slab stress test finishes with **`50` coalesced slabs**, **`0` full rebuilds**, **`1.111×` max split factor**, max depth **`3`**, and **`0` depth inversions**.

### 4.2 Closed-Loop BFOS Direct-Cost DP & Zero-ULP `LEAF_CODEC_ADAPTIVE_COL`

At every internal node $v$ of $\mathcal{T}_N$, candidate hyperplanes across `AxisAligned` ($\mathbf{e}_j$), `SparseKAxis` ($2 \le k \le 4$), and `ObliquePca` (deterministic matrix-free power iteration on anchor-shifted power-of-2 Welford covariance) are quantized closed-loop (`i16` Q1.15 normals with unit-sphere clamp $\hat{n}_{\text{last}} = \operatorname{sgn}_+(n_{\text{last}})\sqrt{\max(0, 1-\sum\hat{n}_j^2)}$ and empty-leaf abort). Post-order BFOS dynamic programming (Chou, Lookabaugh & Gray, 1989) computes the exact globally optimal subtree $\mathcal{T}^* = \arg\min_{\mathcal{T}\preceq\mathcal{T}_0}[D(\mathcal{T}) + \lambda R(\mathcal{T})]$ in $O(|\mathcal{T}_0|)$ time using strictly the additive direct cost test:
$$J_{\text{leaf}}(v) = D(v) + \lambda\big(1 + B_{\text{leaf}}(v)\big) \le \lambda\big(1 + B_{\text{type}} + B(H_v) + B_{\text{int\_meta}}(v)\big) + J^*(\mathcal{T}_L^*) + J^*(\mathcal{T}_R^*) = J_{\text{split}}(v)$$
Avoiding division by $\Delta R(v)$ eliminates sign inversions when local residual coding achieves $\Delta R(v) \le 0$ alongside $\Delta D(v) > 0$.

For `0`-ULP lossless encoding (`x_dec.to_bits() == x_src.to_bits()`, preserving `-0.0` vs `+0.0`), each leaf evaluates `LEAF_CODEC_ADAPTIVE_COL` (`codec = 4` in `crates/vux-bsp/src/vuxb.rs`), selecting per column $j \in \{0,\dots,N-1\}$ the minimum-byte bit-exact encoding among:
1. `COL_CODEC_CONST` (`0`): all records match the leaf centroid bit-for-bit (`0` residual bits).
2. `COL_CODEC_DICT` (`1`): small exact IEEE-754 dictionary of $\le 16$ distinct bit patterns packed at $\lceil\log_2 |\mathcal{D}|\rceil$ bits/record (capturing quantized ADC rails, frame counters, and discrete states in `A3`/`A4`).
3. `COL_CODEC_SORTABLE_BITPACK` (`2`): order-preserving IEEE-754 $\leftrightarrow$ sortable unsigned integer delta from leaf centroid + ZigZag + exact minimal `bit_width[j]` LSB packing.
4. `COL_CODEC_CENTROID_XOR` (`3`): XOR against centroid bits + minimal trailing-bit packing.
5. `COL_CODEC_RAW` (`4`): non-expanding raw LE fallback; if the entire stream fails to beat raw size (Theorem 4.2 high-entropy noise), the encoder emits root `0x04 IncompressibleRawFallbackLeaf`.

### 4.3 Canonical `VUXB` v1.0 Wire Format & $O(h)$ Streaming Queries

`VUXB` v1.0 uses a fixed **64-byte** little-endian header (`"VUXB\x01\x00"`, `flags`, `dims`, `record_count`, `node_count`, `leaf_count`, `max_depth <= 64`, `meta_offset == 64`, `tree_offset`, `tree_byte_len`, `footer_offset`, `header_crc32`), Section 1 exact-framed global Welford stats and optional Stiefel $Y_0$, Section 2 pre-order interleaved tree where every internal node carries `right_skip_bytes: u64`, and Section 3 `CRC32` (+ optional `SHA-256`) footer. Because decoding enforces strict slice shrinking (`0 < skip < rem.len()`), cycles are structurally impossible and `VuxbView::query_point` / `query_range` / `query_knn` / `query_aggregate` skip unvisited subtrees in $O(1)$ pointer advances without decompressing them—achieving `1.1–2.6 μs` point queries and `47.0–168.35 μs` range queries scanning `0.83%–2.65%` of bytes across `A1–A4` (`adr04_bsp_families.json`) with `0` panics across `100,000` fuzz mutations and full rejection of 68-byte `dims` and 200-byte 34-GB `LEAF_ZERO_VARIANCE` OOM bombs (`adr07_vuxb_codec.json`).

### 4.4 Rank-Revealing $O(N)$ Stiefel Geodesic Projection & Visual Channels

Hidden dimensions $4\dots N$ rotate smoothly into 3D along exact $SO(N)$ geodesics on the Stiefel manifold $V_3(\mathbb{R}^N)$ (Edelman, Arias & Smith, 1998) via Kahan-Parlett twice-orthogonalization of the tangent $\Delta_\perp$, One-Sided Jacobi thin SVD extracting exact rank $r \in \{0, 1, 2, 3\}$, and a compact $(3+r)\times(3+r)$ Higham (2005) Padé [13/13] scaling-and-squaring matrix exponential:
$$Y(t) = [Y_0, Q_r]\exp\!\left(t\begin{pmatrix}\mathbf{B} & -R_r^\top \\ R_r & \mathbf{0}_{r\times r}\end{pmatrix}\right)\begin{pmatrix}I_3 \\ \mathbf{0}_{r\times 3}\end{pmatrix}$$
with polar re-orthonormalization preserving $\|Y(t)^\top Y(t) - I_3\|_F = \mathbf{0.0} \le 10^{-14}$ across 100 consecutive frames (`adr05_two_tier_bsp.json`) in $O(N)$ complexity. Residual orthogonal dimensions $4\dots 9$ map deterministically through $\phi(u)$ into Operator A's cusp-free OKLCH cylinder $(L, C, H)$ and convex zero-overshoot superquadric exponents $\varepsilon_1, \varepsilon_2 \in [0.2, 2.0]$.

### 4.5 Empirical Law of Oblique vs. Axis-Aligned Coordinate Coherence

A key scientific discovery from our empirical evaluation (`adr04_bsp_families.json`) is a sharp quantitative law governing when oblique PCA hyperplanes outperform axis-aligned KD-BSP splits at matched rate. Define the **principal-direction coordinate coherence** of a dataset (or local cluster) with top unit singular vector $\mathbf{u}_1 \in S^{N-1}$ as:
$$\mu(\mathbf{u}_1) \triangleq \|\mathbf{u}_1\|_\infty \in \left[\frac{1}{\sqrt{N}},\; 1\right], \qquad |r_{\max}| \triangleq \max_{j \in \{1,\dots,N\}} \big|\operatorname{corr}(X_{:,j},\; X_c \mathbf{u}_1)\big|$$

- **Coordinate-Incoherent Regimes (`A2`, `10k × 16` $H_{16}/\sqrt{16}$; `A5`, `20k × 32` $H_{32}/\sqrt{32}$):** Every column of $H_{16}/\sqrt{16}$ ($|entry| = 0.2500$) and $H_{32}/\sqrt{32}$ ($|entry| = 0.1768$) spreads manifold energy across coordinates, yielding low coherence $\mu(\mathbf{u}_1) = 0.3565$ ($1.426\times$ floor) and $|r_{\max}| = 0.9347$ on `A2`, and $\mu(\mathbf{u}_1) = 0.2418$ and $|r_{\max}| = 0.9159$ on `A5`. Here axis-aligned splits slice obliquely across manifold sheets, and `HybridBfos` achieves **`+16.377%` lower MSE at matched rate** on `A2` (`+15.52%` raw at $\lambda = 0.25$: `3,905 B` MSE `0.040238` vs. KD-BSP `3,944 B` MSE `0.047631`, up to **`-49.30%` Hausdorff $L_2$ reduction**) and **`+39.376%` lower matched-rate MSE** at full 32D parity on `A5`.
- **Coordinate-Coherent / Separated-Cluster Regime (`A1`, 4D $\to$ 32D 8-Cluster Manifold):** Under random Gaussian-orthogonalized 32D embedding, extreme-value concentration produces a dominant coordinate (`axis 29`) with $\mu(\mathbf{u}_1) = 0.3845$ ($2.175\times$ floor) and global $|r_{\max}| = 0.9974$; critically, *within* each isolated cluster where fine VQ splits operate, local coherence reaches $\mu(\mathbf{u}_{1,\text{loc}}) = 0.4432$ ($2.507\times$ floor) with single-axis correlation **`|r_loc| = 0.997093`**. Because a single 13-byte axis split aligns within $4.36^\circ$ ($\arccos 0.9971$) of the local tangent while avoiding the 78-byte oblique 32D normal cost, `AxisAligned` and `HybridBfos` isolate identical 8- and 16-leaf cluster partitions (`0.00%` difference at $\lambda \ge 0.05$) and achieve only **`+1.496%` matched-rate MSE gain** (confirming the Coordinate-Coherence Law against `A5` at matched $32$-D ambient dimension).

Consequently, oblique splits should be activated selectively when $\mu(\mathbf{u}_1)$ approaches $1/\sqrt{N}$ (or $|r_{\max}| \lesssim 0.95$) and leaf budgets exceed inter-cluster isolation—a principled criterion that `HybridBfos` automatically respects via its direct Lagrangian cost test (incurring **`0.00%`** rate overhead on axis-aligned `A3`).

### 4.6 Clean-Room Gaussian Splat Kernel, Stiefel Projection & 4-Pass Zero-Z Compositor (`ADR-13` & `ADR-14`)

To unify volumetric 3D radiance fields, $N$-D data-density enrichment, and high-PSNR 2D analytical imagery under `DIR-01..07`, VectorUX adds first-party clean-room Gaussian splatting across all three tiers (zero copied external OSS code, zero third-party splat/compression crates):

1. **3D Anisotropic Covariance & EWA Jacobian Projection (Zwicker et al., 2001/2002; Kerbl et al., 2023):** Each `GaussianSplat3D` (`vux-math::splat`) stores center $\boldsymbol{\mu} \in \mathbb{R}^3$, positive scales $\mathbf{s} \in \mathbb{R}_{>0}^3$, unit quaternion $\mathbf{q}$, opacity $\alpha \in [0, 1]$, `OklchColor`, SH coefficient slice (`0..=3`), and `cluster_id`. World covariance $\boldsymbol{\Sigma} = \mathbf{R}(\mathbf{q})\operatorname{diag}(s_x^2, s_y^2, s_z^2)\mathbf{R}(\mathbf{q})^\top \in \mathbb{S}_{++}^3$ projects via exact `det_f64` camera-relative rebasing $\mathbf{p}_{\text{rel}} = \boldsymbol{\mu} - \mathbf{e}_{\text{eye}}$ into right-handed view space $\mathbf{t} = \mathbf{W}\mathbf{p}_{\text{rel}}$ with positive forward depth $z_d = -t_z \ge z_{\text{near}}$ and tangent-clamped perspective Jacobian:
   $$\mathbf{J} = \begin{pmatrix} \frac{f_x}{z_d} & 0 & \frac{f_x t_x}{z_d^2} \\ 0 & \frac{f_y}{z_d} & \frac{f_y t_y}{z_d^2} \\ 0 & 0 & 0 \end{pmatrix}, \qquad \boldsymbol{\Sigma}_{2\text{D}} = (\mathbf{J}\mathbf{W}\boldsymbol{\Sigma}\mathbf{W}^\top\mathbf{J}^\top)_{0:2,0:2} + \epsilon_{\text{lp}}\mathbf{I}_2 \quad (\epsilon_{\text{lp}} = 0.3\text{ px}^2)$$
   guaranteeing strict SPD conic inverse $\boldsymbol{\Sigma}_{2\text{D}}^{-1}$, closed-form $3\sigma$ screen bounds, and $k\sigma$ 3-meridian analytical wireframe ellipses (`72` segments/splat, `DIR-05`).
2. **2D Analytical Gaussians, Planar 2DGS & Bare-Metal `Q16.16`:** `GaussianSplat2D` evaluates $G(\mathbf{x}) = \alpha\exp(-q(\mathbf{d}))$ with Mahalanobis cutoff $q(\mathbf{d}) = \frac{1}{2}(c_{xx}d_x^2 + 2c_{xy}d_xd_y + c_{yy}d_y^2) \le 4.5$. `PlanarDisk2D` (Huang et al., 2024) intersects oriented tangent disks $(\mathbf{t}_u, \mathbf{t}_v)$ via ray-plane intersection. On FPU-less Class 0/1A MCUs (feature `splat_q16`, OFF in `q16_class1a_core` keeping Flash **`25,896 B <= 32 KiB`**), `GaussianSplat2DQ16` (`<= 36 B`) evaluates $q(\mathbf{d})$ in `i64` + `exp_neg_q16` + `bayer_dither_4x4` with **`2.286 LSB`** max error ($\le 2.5\text{ LSB}$, `adr13`). All `7/7` display classes (`0`, `1A`, `1B`, `2×3`, `3`) render splats with **`0 B` Z-buffer**.
3. **Rank-$r$ `VUXB` + `StiefelFrame::project_leaf_splat` & `.vuxs` Container:** `FLAG_HAS_LEAF_LOWRANK_COV = 0x0100` stores rank-$r$ ($r \in \{0..3\}$) leaf factors $\mathbf{U}_k \in \mathbb{R}^{N\times r}$ plus residual variance $\sigma_{\text{res}}^2$ with `0 B` overhead on legacy `VUXB` v1.0 streams. `StiefelFrame::project_leaf_splat` projects exact 3D marginal covariances $\boldsymbol{\Sigma}_{3\text{D}} = (\mathbf{Y}^\top\mathbf{U}_k)(\mathbf{Y}^\top\mathbf{U}_k)^\top + \sigma_{\text{res}}^2\mathbf{I}_3$ (`5.22e-16` Frobenius error, `adr13`) into `OKLCH_CYLINDER_C0 = 0.08` ellipsoids. `.vuxs` (`"VUXS\x01\x00"`) embeds a compressed 3D `VUXB` spatial tree (`4,564 B` for `256` splats = `17.83 B/splat`) supporting `O(h)` zero-full-decode `query_frustum`, `query_knn` (`12/12` exact parity), and progressive LODs.
4. **Five Rendering Modes, 4-Pass `wgpu 30` Zero-Z Compositor & Verified GenUI:** `SplatRenderMode` supports `DataFieldAdditive` (order-independent density + analytical iso-contours, locked to `C0 = 0.08`), `DataFieldOit`, `Radiance3D` (SH 0–3 with StopThePop per-tile sorting; Radl et al., 2024), `Image2D` (Zhang et al., 2024), and `PlanarDisk2D`. `vux-runtime` packs `GpuSplatPacked` in **`64 B`** and composites via a 4-stage `wgpu 30` pipeline (`SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass`, **`depth_stencil_attachment: None`**) supporting UI slice planes (`0.0%` modal bleed-through), AccessKit `Role::GraphicsDocument` + `Role::GraphicsObject` landmarks, `vux-dsl` `splat_view`/`data_splat`, and `vux-genui` `A2uiCatalogKind::SplatView` enforcing **`INV-SPLAT-01..04`** (`4/4` verified, `adr14`).
5. **Clean-Room Codecs (`vux-splat`) & 2DGS Image Fit:** With **zero third-party dependencies**, `vux-splat` implements RFC 1951/1952 `gzip`, ASCII/LE/BE `.ply`, Niantic `.spz` v1–v3 (`45.27×` vs `.ply` on 1,024 SH-3 splats: `3,732 B` vs `168,940 B`; `.vuxs` `17,812 B` = `9.48×`), ratified Khronos `KHR_gaussian_splatting` `.glb`, and `encode_vux_gs2d` (`34.152 dB` on `adr08` `synthetic_high_freq_texture` vs `18.154 dB` BFOS ceiling, and **`46.38 dB`** in `adr14`).

---

## 5. Concrete Worked End-to-End Examples

### Example 1: HTML5 + `<input type="color">` + `<table>` + `<svg>` + `<math>` Across All 7 Display Backends

**Input:** The canonical VectorUX showcase HTML document (`crates/vux-cli/src/showcase.rs`) combining styled 3D `<header>`/`<section>` slabs (`--vux-depth: 12px`/`8px`), `<form>` controls (`<input type="text">`, `range`, `checkbox`, `color` `#38bdf8`, `<progress>`, `<meter>`, `<button>`), a 3-row `<table>`, inline `<svg>` (`<rect>`, `<circle>`, quadratic `<path>`), `<math><mrow><mi>J</mi><mo>=</mo><mi>D</mi><mo>+</mo><mi>λ</mi><mi>R</mi></mrow></math>`, and `<details open>`.

**Compilation to 3D Equation IR (`vux-html`):** Compiles **`63` scene source primitives**, **`353` positioned vector glyphs**, and **`44` canonical ARIA nodes** into a Tier 2 Render BSP of maximum visited depth **`14`** (`z_buffer_bytes = 0` universally).

**Verified Multi-Display Projection Outputs (`proofs/renders/manifest.json`):**
- **Class 0 (`braille_tty`, $80\times 24$):** `5,784 B` UTF-8 Unicode Braille (`0.840 ms`, SHA-256 `5e83cf89...`), strictly $\le 8,192\text{ B}$ PTY cap.
- **Class 1A (`mono_1bit`, $128\times 64$):** `1,034 B` binary PBM `P4\n128 64\n...` (`10 B` header + `1,024 B` packed 1-bit VRAM, `0.759 ms`, SHA-256 `2840db33...`).
- **Class 1B (`rgb_raster`, $640\times 360$):** `922,098 B` deterministic pure-Rust RGBA8 PNG oracle (`327.703 ms` — `31.3×` speedup from tile/scanline spatial culling with bit-exact parity, SHA-256 `b950baf9...`).
- **Class 2 (`svg_path`, $640\times 360$):** `698,988 B` analytical SVG 2.0 (`381` `<path>` elements, **`0` `<text>` elements**—every character emitted as quadratic Bézier outlines, `26.833 ms`, SHA-256 `045072d3...`).
- **Class 2 (`plotter_hpgl`, $640\times 360$):** `1,026,094 B` FTB hidden-line-clipped HPGL-2 stream opening with `IN;SP1;PU4300,1583;PD5134,1563;...` (`647.507 ms`, SHA-256 `b97cd838...`).
- **Class 2 (`canvas2d_js`, $640\times 360$):** `1,286,068 B` analytical Canvas2D JS command module (`js_banlist_clean: true` — zero `fillText`/`drawImage`/`putImageData`, `33.154 ms`, SHA-256 `d3f8d977...`).
- **Class 3 (`webgl2_sdf`, $640\times 360$):** `1,515,803 B` GLSL `300 es` payload (`13` shader uniforms, camera rebased to `eye_rebased_f32 = [0, 0, 0]` from `eye_world_f64 = [381.209202, 40.936197, 792.925334]`, `65` BTF primitives, `353` Lengyel/Slug glyphs packed into `40,856` RGBA32F curve texels, `5,648` band headers, and `62,321` band indices, `37.670 ms`, SHA-256 `d6efd72a...`).

### Example 2: 16D/32D Manifold $\to$ `VUXB` v1.0 $\to$ 3D Stiefel Human View & $O(h)$ Machine Query

**Input:** Dataset `A2` (`10,000 × 16` Sylvester-Hadamard rotated 4D manifold, `640,000 B` raw `f32`, `1,753,103 B` compact JSON) and `A1` (`20,000 × 32`, `2,560,000 B` raw `f32`, `7,087,764 B` compact JSON), seeded deterministically at `seed = 20261127`.

1. **Tier 1 `VUXB` v1.0 Encoding (`HybridBfos`):**
   - *Lossless `f32` (`0` ULP mismatches):* `A2` compiles to `76` leaves (depth `9`) in **`509,538 B`** (`3.441×` smaller than compact JSON, `1.590×` vs RFC 8949 CBOR, `1.149×` vs host C `zlib`, `1.256×` vs `lz4`). `A1` compiles to `133` leaves (depth `8`) in **`1,864,898 B`** (`3.801×` JSON, `1.737×` RFC 8949, `1.271×` C `zlib`, `1.373×` C `lz4`).
   - *Lossy BFOS:* At $\lambda = 0.25$ on `A2`, `HybridBfos` compresses `640,000 B` $\to$ **`3,905 B`** (`18` leaves, `163.89×` raw, MSE `0.040238` vs KD-BSP `0.047631` at `3,944 B`, matching `+16.38%` log-interpolated MSE gain). On `A1` ($\varepsilon_{\text{rel}} = 0.0449$ in `adr07_vuxb_codec.json`), lossy `VUXB` compresses `2.56 MB` $\to$ **`18,213 B`** (`140.56×` RFC 8746 CBOR).
2. **Direct $O(h)$ Machine Hyperplane Query (Zero Full Decompression):** On the compressed lossless `VUXB` stream (`adr04_bsp_families.json`):
   - `A2`: point query median **`2.4 μs`** (`1.693%` bytes scanned); 4-axis range query **`61.75 μs`** (`2.223%` bytes scanned, `range_exact_oracle_match: true`); 10-NN **`118.55 μs`** (`2.665%` scanned).
   - `A1`: point query **`2.0 μs`** (`0.826%` scanned); range query **`182.35 μs`** (`2.405%` scanned, exact oracle match `true`); 10-NN **`282.75 μs`** (`1.983%` scanned).
3. **Human 3D Stiefel Geodesic View:** Top-3 global PCA Stiefel frame $Y_0 \in V_3(\mathbb{R}^N)$ preserves local neighborhood fidelity with Venna-Kaski trustworthiness **`T(15) = 0.999991`** (`A2`) and **`0.999691`** (`A1`) across `n = 2,000` subsamples (`0.999901` / `1.000000` on leaf centroids), projecting leaves to convex superquadrics sorted by Tier 2 $\mathcal{T}_{3\text{D}}$ with `0` occlusion inversions.

### Example 3: Bare-Metal ARM Cortex-M0+ (`thumbv6m-none-eabi`) Zero-Float Execution Trace

**Build:** `cargo rustc -p vux-thumb-harness --target thumbv6m-none-eabi --release --no-default-features --features q16_class1a_core -- -C link-arg=-Tcrates/vux-thumb-harness/link.x -C link-arg=--gc-sections` (`#![no_std]`, `#![no_main]`, `#![deny(unsafe_code)]`, `0` unsafe blocks).

**Linked ELF32 Audit (`proofs/cross_isa/thumbv6m_elf_audit.json`, SHA-256 `b17d13f6...`):**
- Machine `e_machine = 40` (ARM), entry `0x080003a1`, deterministic load image SHA-256 `9402ce7c0137e389...`.
- Sections: `.text = 25,412 B` (`0x08000000`), `.rodata = 484 B` (`0x08006344`), `.data = 0 B`, `.bss = 1,040 B` (`0x20000000`) $\implies$ **`25,896 B` Flash** (`6,872 B` headroom under `32 KiB`) and **`1,040 B` static SRAM** (`15,344 B` headroom under `16 KiB`).
- Symbol Table (`214` defined symbols): **`0` `__aeabi_d*`**, **`0` `__aeabi_f*`**, **`0` `compiler_builtins::float`**, **`0` `__rust_alloc`**; only `11` integer/memory EABI helpers (`__aeabi_idiv`, `__aeabi_lmul`, `memcpy`, etc.).
- **Frame Execution (`proofs/adr/adr03_q16_vs_softfloat.json`):** Rendering 64 primitives onto a `128×64` 1-bit OLED (`1,024 B` VRAM, `0 B` Z-buffer) executes **`48,877` raw integer ops** and **`227,507` weighted ARMv6-M cycles** with **`0` 64-bit inner-loop ops**, achieving a **`16.18×` cycle reduction** relative to the `3,681,482`-cycle soft-float model (equivalent to $>210\text{ FPS}$ theoretical ceiling on a 48 MHz Cortex-M0+ before SPI bus transfer).

<!-- VUX_LIVING_BLOCK:WASM32_STUDIO_PROOF -->
### Example 4: Production Zero-HTML/CSS WASM32 + WebGL2 Pure-Vector Studio (`DIR-05` & `studio_wasm32_webgl2_e2e.json` `578fc252bc859d08`)

To prove the **Vector Law** under the strictest zero-HTML/CSS browser invariant (`DIR-05`: *nothing visible on screen may be non-vectorized; the entire UI must render in full wireframe; non-transparent geometry must obscure behind it purely via BSP/painter tessellation*), `vux-render::tessellator`, `vux-render::studio_app`, and `vux-wasm-shim` compile the entire interactive 3D Studio—five 3D/HTML scenes, live 16D Sylvester-Hadamard `StiefelFrame` Padé(13) geodesics, real `vux-font` Mode 1 UI typography + hole-bridging ear-clipped Mode 2 3D extruded glyphs (`O, V, H, 8`), live `vux serve` HTML hot-reload, interactive panels, buttons, sliders, toggles, and analytical pointer hit-testing—into a single zero-import `wasm32-unknown-unknown` module (`studio/vux_wasm_shim.wasm`, **`4,853,210 B`**, **`0` host imports**) driving a single full-viewport WebGL2 `<canvas>` (`studio/index.html`, **`16 / 16` Playwright Chromium E2E checks ACCEPTED**).

| Verified `DIR-05` Studio Gate | Live Measured Result (`1280×720` Chromium WebGL2) | Governance Proof |
|---|---|---|
| **Zero HTML/CSS UI Chrome** | **`0`** DOM UI elements, **`0`** `innerText` chars, `body = [CANVAS, SCRIPT]` | `0` banned JS/CSS tokens (`fillText`/`drawImage`/`tailwindcss`) |
| **Zero Hardware Z-Buffer** | `DEPTH_BITS = 0`, `STENCIL_BITS = 0`, `gl.disable(gl.DEPTH_TEST)` | `0 B` depth buffer; back-to-front painter + Tier 2 BSP (`depth = 6` on Stiefel 16D) |
| **Full UI + 3D Vector Tessellation** | `1,051` scene tris + `16,580` UI tris (**`14,124`** `vux-font` glyph tris); Mode 2 3D glyphs = `1,551` tris | Unified `18`-float (`72 B`) barycentric vertex stream (`frame_sha256: 4a38ebc0f5204e3f...`) |
| **Tessellation Occlusion (`Scene 04`)** | `OCCLUDED WIRE` = `3,676` lit px vs `X-RAY WIRE` = `16,692` lit px (**`+13,016`** hidden wireframe px revealed) | Opaque tessellation obscures back geometry; transparent BSP plane does not |
| **Zero-Leak WASM32 Frame Arena** | **`0 B`** heap delta across `120` consecutive frames (`16.17 MiB` peak, `10.30 ms` median / `11.60 ms` p99) | Safe `AtomicUsize` frame-checkpoint reset (`0` `unsafe {}` blocks) |
| **Static UI Cache & Opt-In Z-Buf Bench** | **`120`** cached UI hits / 120 frames; `0`-bit Certified `11.60 ms` p99 vs opt-in `?bench_zbuf=1` (`24`-bit `DEPTH_TEST`) `7.80 ms` med / `8.80 ms` p99 | Generation-keyed static UI vertex reuse; default WebGL2 remains `0`-bit depth buffer |
| **Live HTML (`vux serve`), Shaders & `2D FLATTEN`** | `Scene 05` hot-reload `rev 1 -> 2` (`126` DOM / `41` ARIA); `2D FLATTEN` = `4,731` vs `3D BSP` = `4,943` tris (`0` sort ops) | `5` GLSL 300 es shaders (incl. `05 WEB UI`) × `4` closed-outline vector fonts (`gl.getError() == 0`) |
<!-- /VUX_LIVING_BLOCK:WASM32_STUDIO_PROOF -->

---

## 6. Comprehensive Empirical Benchmarks & Comparison Tables

Every figure and table cell in this section is pulled verbatim from executed JSON/XML receipts in `proofs/` (`seed = 20261127`, `x86_64-pc-windows-msvc`, `rustc 1.98.1`, `Node.js v24.16.0`, `Python 3.12.5` host C `zlib`/`brotli`/`lz4`).

![Figure 1 — Multi-Dimensional Compression Ratio Comparison](figures/fig1_compression_comparison.svg)

### Table 6.1: Multi-Dimensional Compression & $O(h)$ Query Benchmark Across All 8 Corpora (`adr04_bsp_families.json` `c44f0054...` & `adr07_vuxb_codec.json` `123fec21...`)

| Dataset ($M \times N$) | Raw `f32` (B) | Compact JSON `f32` (B) | CBOR 8949 `f32` (B) | CBOR 8746 `f32` (B) | Host C `lz4` / `zlib` / `brotli` `f32` (B) | **VUXB Lossless `f32` (`HybridBfos`, 0-ULP)** | **VUXB Lossless `f64` (vs Raw `f64`)** | **VUXB Lossy `f32` (`adr07` $\le 5\%$ / fine)** | Range Query Median / `%` Scanned | Top-3 PCA $T(15)$ (`n=2000`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **A1** (`20k×32` 4D manifold) | `2,560,000` | `7,087,764` | `3,240,003` | `2,560,016` | `2,560,179` / `2,369,932` / `2,364,546` | **`1,864,898 B`** (`1.373×` raw, `3.801×` JSON, `1.271×` zlib) | `4,213,113 B` (`1.215×`) | **`18,213 B`** (`140.56×` 8746, `rel=4.49%`) | `182.35 μs` / **`2.405%`** | **`0.999691`** |
| **A2** (`10k×16` Hadamard $H_{16}$) | `640,000` | `1,753,103` | `810,003` | `640,015` | `640,059` / `585,263` / `584,152` | **`509,538 B`** (`1.256×` raw, `3.441×` JSON, `1.149×` zlib) | `1,101,674 B` (`1.162×`) | **`147,618 B`** (`4.336×` 8746, `rel=4.50%`) | `61.75 μs` / **`2.223%`** | **`0.999991`** |
| **A3** (`20k×16` sensors) | `1,280,000` | `2,613,934` | `1,620,003` | `1,280,015` | `842,037` / `667,920` / `631,512` | **`471,028 B`** (`2.717×` raw, `5.549×` JSON, `1.418×` zlib) | `928,036 B` (`2.759×`) | **`1,799 B`** (`711.52×` 8746, `rel=3.50%`) | `58.45 μs` / **`1.745%`** | **`0.986180`** |
| **A4** (`16k×24` frame-state) | `1,536,000` | `2,101,694` | `1,952,003` | `1,536,016` | `765,435` / `593,678` / `429,217` | **`344,548 B`** (`4.458×` raw, `6.100×` JSON, `1.723×` zlib) | `720,865 B` (`4.262×`) | **`8,209 B`** (`187.11×` 8746, `rel=4.48%`) | `73.70 μs` / **`2.646%`** | **`0.999803`** |
| **A5** (`20k×32` Hadamard $H_{32}$) | `2,560,000` | `7,097,951` | `3,240,003` | `2,560,016` | `2,560,179` / `2,354,649` / `2,351,965` | **`1,940,444 B`** (`1.319×` raw, `3.658×` JSON, `1.213×` zlib) | `4,294,891 B` (`1.192×`) | **`150,715 B`** (`16.986×` 8746, `rel=4.49%`) | `137.30 μs` / **`1.450%`** | **`0.999992`** |
| **B1** (`10k×16` Unif noise) | `640,000` | `1,800,182` | `810,003` | `640,015` | `640,059` / `591,252` / `589,442` | `605,387 B` (`1.057×` raw, `0.977×` zlib — Shannon floor) | `1,226,837 B` (`1.043×`) | `190,780 B` (`3.355×` 8746, `rel=66.0%`) | N/A (noise) | N/A |
| **B2** (`4k×64` Gauss noise) | `1,024,000` | `2,800,781` | `1,288,003` | `1,024,016` | `1,024,083` / `948,703` / `946,562` | `1,025,105 B` (`0.999×` raw — `0x04` fallback, `1.001×` exp.) | `2,050,129 B` (`0.999×`) | `289,561 B` (`3.536×` 8746, `rel=85.8%`) | N/A (noise) | N/A |
| **B3** (`10k×64` constant) | `2,560,000` | `2,880,001` | `3,220,003` | `2,560,016` | `10,834` / `10,079` / `140` | **`1,618 B`** (`K=1`, `1,582.2×` raw, `6.229×` zlib) | `2,898 B` (`1,766.7×`) | **`1,490 B`** (`1,718.1×` 8746, `rel=0.0%`) | `O(1)` (`K=1`) | N/A |

*(Note: `adr07_vuxb_codec.json` adds a `32 B` SHA-256 footer on lossless streams, accounting for the exact `+32 B` difference on `B3` [`1,650 B` vs `1,618 B`] and `B2` [`1,025,137 B` vs `1,025,105 B`]. On `A1–A5`, `HybridBfos` beats `lz4`, `zlib`, and `brotli` on lossless `f32`, while simultaneously retaining an $O(h)$ spatial query index!)*

#### 6.1b Modern Fair Baselines (Apache Parquet+Zstd / Arrow IPC+Zstd) & Adversarial Query Suite (`C1–C4`)

| Corpus / Workload | Fair Baseline / Metric | VUXB Lossless / Query Scan | Latency / Oracle Result |
|---|---|---|---|
| **A1** (`20k×32` Parquet / Arrow) | Parquet+Zstd `3,284,916 B` (wr `73.2 ms`, rd `151.6 ms`, range **`240.076 ms`** `20/20` RG); Arrow IPC+Zstd `2,335,824 B` (wr `4.1 ms`) | VUXB **`1,864,898 B`** (**`1.762×`** smaller vs Parquet+Zstd; **`1.253×`** vs Arrow+Zstd) | VUXB Range **`182.35 μs`** (`adr04`) / `317.0 μs` (`adr07`), **`2.405%`–`4.240%`** scanned |
| **A2** (`10k×16` Parquet / Arrow) | Parquet+Zstd `821,452 B` (wr `18.2 ms`, rd `125.4 ms`); Arrow IPC+Zstd `585,784 B` (wr `1.4 ms`) | VUXB **`509,538 B`** (**`1.613×`** smaller vs Parquet+Zstd; **`1.150×`** vs Arrow+Zstd) | VUXB Range **`61.75 μs`**, `2.223%` scanned, `0` mismatches |
| **A5** (`20k×32` Parquet / Arrow) | Parquet+Zstd `3,300,256 B` (wr `73.5 ms`, rd `143.4 ms`); Arrow IPC+Zstd `2,354,392 B` (wr `5.1 ms`) | VUXB **`1,940,444 B`** (**`1.701×`** smaller vs Parquet+Zstd; **`1.213×`** vs Arrow+Zstd) | VUXB Range **`137.30 μs`**, `1.450%` scanned, `0` mismatches |
| **B1** (`10k×16` Noise Control) | Parquet+Zstd `827,715 B` (wr `19.9 ms`, rd `119.2 ms`); Arrow IPC+Zstd `591,960 B` (wr `1.2 ms`) | VUXB **`605,387 B`** (`1.367×` vs Parquet+Zstd; near Arrow IPC+Zstd) | Incompressible uniform Shannon floor control |
| **C1** (`10k×32` `0x04` fallback) | `1,280,625 B` lossless VUXB (triggers raw incompressible fallback leaf) | Pt `99.957%`/`99.957%`, Sel `99.957%`, Broad `99.957%`, 10-NN `99.957%`, Agg `99.957%` | Pt `0.5 μs`, Sel `1,274.65 μs`, Broad `1,519.15 μs`, **`0` oracle mismatches** |
| **C2** (`10k×32` skewed/heavy-tailed) | `1,004,280 B` lossless VUXB (structured-skewed regime) | Pt `1.999%`/`2.763%`, Sel `5.238%`/`5.510%`, Broad `42.664%`, 10-NN `5.053%`, Agg `43.626%` | Pt `4.4 μs`, Sel `274.70 μs`, 10-NN `338.05 μs`, **`0` oracle mismatches** |
| **C3** (`10k×16` high $d_{\text{eff}} \to N$) | `637,700 B` lossless VUXB (adversarial high-intrinsic-dim queries) | Pt `11.191%`/`42.000%`, Sel `78.971%`/`88.236%`, Broad `99.954%`, 10-NN `98.950%`, Agg `98.754%` | Pt `2.1 μs`, Sel `999.05 μs`, 10-NN `3,934.35 μs`, **`0` oracle mismatches** |
| **C4** (`10k×16` mixed/collinear) | `549,086 B` lossless VUXB (mixed structured/collinear queries) | Pt `1.399%`/`3.070%`, Sel `7.026%`/`13.200%`, Broad `70.131%`, 10-NN `7.695%`, Agg `60.627%` | Pt `3.2 μs`, Sel `148.35 μs`, 10-NN `394.85 μs`, **`0` oracle mismatches** |

![Figure 2 — Closed-Loop BFOS Rate-Distortion Curves](figures/fig2_rate_distortion_curves.svg)

![Figure 3 — Resolution-Independent Zoom Scaling](figures/fig3_zoom_ram_scaling.svg)

![Figure 4 — Bare-Metal ARM Cortex-M0+ ELF32 Flash & SRAM Breakdown](figures/fig4_armv6m_flash_footprint.svg)

### Table 6.2: Multi-Display Backend Performance, ARMv6-M ELF32 Profiles & Cross-ISA SHA-256 Parity

#### 6.2a Seven-Backend Multi-Display Showcase (`proofs/renders/manifest.json` — `63` primitives, `353` glyphs, `44` ARIA nodes)

| Display Class & Backend | Output Artifact | Viewport | Output Size | Z-Buffer | Max BSP Depth | Render Time | JS Banlist Clean | Output SHA-256 Prefix |
|---|---|---:|---:|---:|---:|---:|:---:|---|
| Class 0 `braille_tty` | `showcase_class0_braille.txt` | `80×24` | `5,784 B` | **`0 B`** | `14` | `0.840 ms` | `true` | `5e83cf894ff8` |
| Class 1A `mono_1bit` | `showcase_class1a_mono1bit.pbm` | `128×64` | `1,034 B` | **`0 B`** | `14` | `0.759 ms` | `true` | `2840db33c6a0` |
| Class 1B `rgb_raster` | `showcase_class1b_rgb_raster.png` | `640×360` | `922,098 B` | **`0 B`** | `14` | `327.703 ms` | `true` | `b950baf902c2` |
| Class 2 `svg_path` | `showcase_class2_svg_path.svg` | `640×360` | `698,988 B` | **`0 B`** | `14` | `26.833 ms` | `true` | `045072d302e7` |
| Class 2 `plotter_hpgl` | `showcase_class2_plotter_hpgl.hpgl` | `640×360` | `1,026,094 B` | **`0 B`** | `14` | `647.507 ms` | `true` | `b97cd8384a19` |
| Class 2 `canvas2d_js` | `showcase_class2_canvas2d.js` | `640×360` | `1,286,068 B` | **`0 B`** | `14` | `33.154 ms` | `true` | `d3f8d97747a7` |
| Class 3 `webgl2_sdf` | `showcase_class3_webgl2_sdf.json` | `640×360` | `1,515,803 B` | **`0 B`** | `14` | `37.670 ms` | `true` | `d6efd72afb44` |

#### 6.2b Linked ARMv6-M (`thumbv6m-none-eabi`) ELF32 & Cross-ISA WASM32 Parity (`thumbv6m_elf_audit.json` `b17d13f6...` & `wasm32_parity.json` `3a031ec0...`)

| Target Profile / Cross-ISA Workload | `.text` / Size | `.rodata` (incl. Font ROM) | Static SRAM (`.bss`) | Float / Alloc / Imports | Empirical Ratio / Bit-Parity Verification |
|---|---:|---:|---:|---:|---|
| `thumbv6m` `q16_math_kernel` | `6,056 B` | `0 B` | `16 B` | `0` float / `0` alloc | Baseline `1.0000×` (`load_sha256: 17d1adea...`) |
| `thumbv6m` `softfloat_f64_baseline` *(control)* | `22,304 B` | `416 B` (`22,720 B` Flash) | `16 B` | `15 __aeabi_d*` + `3 builtins` (`18` total float syms, `3,894 B`) | **`3.7517×`** larger than `q16_math_kernel` (`1fee19e0...`) |
| `thumbv6m` `q16_class1a_core` | `25,412 B` | `484 B` | `1,040 B` | `0` float / `0` alloc | **`25,896 B <= 32 KiB`** (`+6,872 B` headroom, `9402ce7c...`) |
| `thumbv6m` `q16_class1a_with_font` | `32,132 B` | `6,570 B` (`6,088 B` ROM) | `1,040 B` | `0` float / `0` alloc | **`38,702 B`** (excl. ROM `32,614 B <= 32 KiB`, `86f28276...`) |
| `thumbv6m` `q16_engine` (Dual Backend) | `43,904 B` | `6,622 B` (`6,088 B` ROM) | `1,040 B` | `0` float / `0` alloc | **`50,526 B <= 64 KiB`** (`+15,010 B` headroom, `68f8abda...`) |
| `wasm32` `vux_wasm_shim.wasm` (`0` imports) | `4,853,210 B` | Arena peak `2.41 MiB` (`2,522,960 B`) | — | **`0` host/WASI imports** | `100.0%` exact SHA-256 across `x86_64 -O0/-O3` & `wasm32 -O3` (`math: 65c38e1a...`, `font: 19d73bff...`, `bsp: 6b100186...`, `html_render: 47aaf12d...`; `7,357.70 ms` run) |

*(Note: `adr01_stack_parity.json` audits the zero-import WASM shim with `100%` 4-workload repeatability, plus `2,000`-primitive WebGL2 flat `f32` pack in `0.038 ms` and full rebased payload in `0.213 ms` median / `0.218 ms` p99 with `0.0 px` drift at $1000\times$.)*

### Table 6.3: Dual-IR Zoom Scaling, HPGL Extraction, Typography ROM & Offline Vectorizer (`adr02`, `adr06`, `adr08`)

| Benchmark Domain & Metric | VectorUX Analytical Result | Conventional Baseline / Control | Verified Advantage / Receipt |
|---|---|---|---|
| **Zoom RAM ($0.25\times \to 1000\times$, 50 prims)** | **`23,600 B`** constant (**`ΔRAM = 0 B`**) | Adaptive Mesh: `540,000 B` ($1\times$) $\to$ **`519,840,000 B`** ($1000\times$) | **`22,027×`** smaller @ $1000\times$ (`962.67×` mesh explosion; `adr02`) |
| **Zoom/Tilt Contour Hausdorff ($0^\circ..75^\circ$)** | **`≤ 0.229266 px`** (all zooms & tilts) | Static $1\times$ Mesh @ $1000\times$: **`460.949 px`** | Sub-pixel fidelity unconditionally preserved (`adr02`) |
| **HPGL Plotter Contour Extraction** | **`204` segments** in **`44.89 μs`** | Adaptive Quadtree MS: **`7,972` segments** in **`18,793.4 μs`** | **`39.08×`** fewer segments, **`418.65×`** faster (`adr02`) |
| **Typography (`486` glyphs, $1000\times, 75^\circ$)** | **`6,088 B`** core / **`20,254 B`** full ROM; **`0.006132 px`** err; **`0` / `236,196`** bold collisions | 48 ppem Bitmap: `1.12 MB` $\to$ `11.20 GB`, `250 px` err; Baked $64^2$ Chlumský MSDF: `5.97 MB`, `0.035743 em` max / `0.033037 em` p99, **`3,314.411 px` max / `3,063.509 px` p99** | Zero raster atlases, `ΔRAM = 0 B`, `0` NaNs (`adr06`) |
| **Canvas Ring (`C_MAX = 65,536`)** | 10k `clearRect` `0 B` ΔRAM (`0.0 μs` med); watermark `49,152` (`3.020 ms` p99, `0.219 μs` draw) | Unbounded display list / raster pixel mutation (`PixelMutationRejected`) | Bounded SRAM & real-time 60 FPS compaction (`adr08`) |
| **Vectorizer: `smooth_gradient` (`65,536 B` RGBA)** | **`306 B`** (`2` polys), **`38.086 dB`** PSNR, **`0.997572`** SSIM, `0.0 px` roughness @ $100\times$ | `65,737 B` PNG, `50.0 px` staircase @ $100\times$ | **`214.8×`** smaller than PNG (`61.373 ms`; `adr08`) |
| **Vectorizer: `technical_schematic` (`65,536 B`)** | **`3,686 B`** (`28` polys), **`55.300 dB`** PSNR, **`0.999968`** SSIM, `0.0 px` roughness | `65,737 B` PNG, `50.0 px` staircase @ $100\times$ | **`17.8×`** smaller than PNG (`75.723 ms`; `adr08`) |
| **Vectorizer: `ui_card` (`65,536 B` RGBA)** | **`15,386 B`** (`118` polys), **`57.331 dB`** PSNR, **`0.999495`** SSIM, `0.0 px` roughness | `65,737 B` PNG, `50.0 px` staircase @ $100\times$ | **`4.27×`** smaller than PNG (`70.425 ms`; `adr08`) |
| **Vectorizer: `synthetic_high_freq_texture`** *(limit)* | `66,606 B` (`512` polys), **`18.154 dB`** PSNR, **`0.315214`** SSIM, `0.0 px` edge roughness | `65,737 B` PNG (`1.013×` larger than PNG) | **Documented non-photographic boundary** (`73.883 ms`; `adr08`) |

![Figure 5 — Clean-Room Gaussian Splat Compression, 2DGS Image Fit PSNR, and wgpu 30 Parity](figures/fig5_gaussian_splat_benchmarks.svg)

#### 6.3b Gaussian Splatting Benchmarks, Clean-Room Codecs & `wgpu 30` Parity (`adr13` `21434248...` & `adr14` `1f3cc9d4...`)

| Gaussian Splat Domain / Benchmark | Empirical VectorUX Result | Baseline / Threshold | Receipt / Proof |
|---|---|---|---|
| **Tier 0 EWA / 2DGS / `Q16.16` Kernel** | `GaussianSplat2DQ16` max error **`2.286 LSB`**, `StiefelFrame` orthonormality **`5.22e-16`**, `72` wireframe segs/splat | `<= 2.5 LSB`, `<= 1e-11` Frob, `0 B` Z-buf | `adr13_gaussian_splat_kernel.json` |
| **`.vuxs` Spatial BSP Container (`256` / `1,024` splats)** | **`4,564 B`** (`17.83 B/splat`, `12/12` exact KNN); `1,024` SH-3 splats = **`17,812 B`** (`9.48×` vs `.ply`) | Exact brute-force $k$-NN oracle (`0` mismatches) | `adr13` & `splat_codec_tests` |
| **Clean-Room `.spz` v2 & `KHR_gaussian_splatting` `.glb`** | `1,024` SH-3 splats: `.spz` **`3,732 B`** (**`45.27×`** vs `168,940 B` `.ply`); `96` SH-0 (`adr14`): `.spz` **`1,863 B`** (`3.73×`, pos err `1.88e-4`), `.glb` `6,644 B` | `0` third-party codec crates; `.spz` v4 ZSTD explicitly rejected | `adr14` & `splat_codec_tests` |
| **Analytical 2DGS Image Fit (`encode_vux_gs2d`)** | `adr08` `synthetic_high_freq_texture`: **`34.152 dB`** (`2,048` splats); `smooth_photo` **`43.525 dB`**; `checkerboard` **`42.104 dB`**; `adr14` **`46.376 dB`** | Breaks **`18.154 dB`** BFOS polygon ceiling by **`+16.00 dB`** (`>= 32.0 dB`) | `adr14` & `splat_codec_tests` |
| **`wgpu 30` Offscreen Parity (RTX 4080 SUPER Vulkan)** | `DataFieldAdditive` **`65.37 dB`**, `DataFieldOit` **`69.85 dB`**, `Radiance3D` **`69.86 dB`**, `Image2D` **`68.01 dB`**, `PlanarDisk2D` **`66.93 dB`** (`adr14`: `66.19 dB`) | `>= 48.0 dB` PSNR, `>= 99.9% <= 2/255`, `0 B` Z-buf (`64 B` `GpuSplatPacked`) | `adr14` & `splat_runtime_tests` |
| **4-Pass Compositor, ARMv6-M & GenUI Gates** | `SplatBackPass -> UiLayerPass -> SplatFrontPass -> ModalScrimPass` (`0.0%` modal bleed), `7/7` classes `0 B` Z-buf, ARMv6-M **`25,896 B`**, **`4/4` `INV-SPLAT`** | `<= 32,768 B` Flash (`0` float/alloc), `4/4` `INV-SPLAT-01..04` | `adr13` & `adr14` |

<!-- VUX_LIVING_BLOCK:TABLE_6_4_LEDGER -->
### Table 6.4: Live Synchronized Empirical Proof Ledger (`188 / 189` Total Empirical Gates PASS — Auto-Bound via `vux whitepaper sync`)

| Gate / ADR | Receipt Path | Checks Passed | Raw Receipt Verdict | Governance Status | Deterministic `SHA-256` Prefix | Key Empirical Qualification / Finding |
|---|---|---:|:---:|:---:|---|---|
| **ADR-01** | `proofs/adr/adr01_stack_parity.json` | `10 / 10` | `CONDITIONAL` | **`ACCEPTED (QUALIFIED)`** | `10c9a57fe648165b` | Rust Q16 beats Node BigInt **`51.37×`**; ARMv6-M `25,896 B`; tight scalar V8 `Float64Array` parity `0.91×`; 4-stage parity `100%`. |
| **ADR-02** | `proofs/adr/adr02_dual_ir.json` | `9 / 9` | `PASS` | **`ACCEPTED`** | `07e4f493c5cc9b78` | `ΔRAM = 0 B` (`23,600 B`), Hausdorff `0.229 px`, HPGL `39.08×` fewer segs & `324.6×` faster vs Quadtree MS, 30-case `eps_grad`/`eps_reg` conditioning PASS. |
| **ADR-03** | `proofs/adr/adr03_q16_vs_softfloat.json` | `13 / 13` | `PASS` | **`ACCEPTED`** | `47800e354241a68d` | `3.7517×` smaller Flash than soft-float, `0` `__aeabi_d*`, `227,507` cyc (`16.18×` win), `0 / 50,000` BSP flips, automated Q16 rebasing PASS. |
| **ADR-04** | `proofs/adr/adr04_bsp_families.json` | `15 / 15` | `PASS` | **`ACCEPTED`** | `c44f0054c65776e3` | `A2` Hadamard **`+16.38%`** & `A5` 32D Hadamard **`+39.38%`** MSE PASS; `A1` `+1.50%` (`abs(r_loc)=0.9971`); real Apache Parquet/Arrow IPC baselines. |
| **ADR-05** | `proofs/adr/adr05_two_tier_bsp.json` | `15 / 15` | `PASS` | **`ACCEPTED`** | `1fe47f52359ed449` | **`0`** inversions vs `1,616` direct $N$-D; dyn update `0.008 ms` (`130.5×`); Stiefel $K=512$ `1.423 ms` p99; 500-frame dyn BSP (`ρ=1.111`, depth `3`/`48`, `0` inv). |
| **ADR-06** | `proofs/adr/adr06_font_modes.json` | `14 / 14` | `PASS` | **`ACCEPTED`** | `15d124f40836cc91` | `486` glyphs, `6,088 B` core / `20,254 B` full ROM, `0.0061 px` err, **`0 / 236,196`** bold collisions, 64² Chlumsky MSDF `3314.4 px` @ 1000×/75°, multiscript BiDi/CJK PASS. |
| **ADR-07** | `proofs/adr/adr07_vuxb_codec.json` | `15 / 15` | `PASS` | **`ACCEPTED`** | `123fec219cb431ca` | `0`-ULP lossless all 8 datasets (`A1–A5, B1–B3`), real Parquet/Arrow IPC comparisons, `<= 4.24%` scan (`0.377 ms`), adversarial `C1..C4` `0` oracle mismatches, `100,000` fuzz mutations `0` panics. |
| **ADR-08** | `proofs/adr/adr08_canvas_media.json` | `10 / 10` | `PASS` | **`ACCEPTED`** | `202b85564a1b85e5` | `0 B` ΔRAM 10k clears, `49,152` watermark (`1.251 ms` p99), `0.0 px` edge roughness @ `100×` on all 4 images. |
| **ADR-09** | `proofs/adr/adr09_perceptual_depth.json` | `7 / 7` | `PASS` | **`ACCEPTED`** | `227604aa55bb262d` | ED `r_max = 5.2772` (`Q16` rel `<= 2.18e-6`), `Q16` `exp(-x)` `0.748` LSB, `Still = 0.0` (`ADR-15`), `K-P-4` `8/8`, `E.1` `2.2e-16`, `0` `feGaussianBlur`, `R-14` & `DIR-07`. |
| **ADR-10** | `proofs/adr/adr10_layout_nre_parity.json` | `4 / 4` | `PASS` | **`ACCEPTED`** | `4f86e7b0389200f3` | `R-07-FIX` `9,025` bold ASCII pairs OK & raw `('L', U+0027)` catches `L-2002`; `R-08` `0 / 1,796` misses; `A.4.5`/`R-09`/`R-06` + `6/6` error diags; `NRE == Renderer` `100%` SHA-256 parity. |
| **ADR-11** | `proofs/adr/adr11_hci_presentron_ptc.json` | `5 / 5` | `PASS` | **`ACCEPTED`** | `48364d93ceba0e34` | Zero-`eval` AST `expr` (`max_depth=64`), `P5` `87 == 87 == 87` bijection (`67/1/19`, `R-16` 4/4, `HCI-P-1001..1003`), live APG + undo, App F policy & `DIR-07`, Presentron `18/18` & `PRES-1105`. |
| **ADR-12** | `proofs/adr/adr12_formal_p6_and_release_gates.json` | `6 / 7` | `FAIL` | **`ACCEPTED (QUALIFIED)`** | `941e864ce86bd120` | OpenSpec §18 Release Gates `P1`–`P7` `6/7` (`P3` `11/11` ADRs, `P5` `87==87==87`, `P6` `9` `.lean` files / `61` thms / `0` `sorry`; Lean build `UNVERIFIED_TOOLCHAIN_MISSING` per `VUX-SPEC-09 G-01`, `PW-29` & `DIR-04`). |
| **ADR-13** | `proofs/adr/adr13_gaussian_splat_kernel.json` | `5 / 5` | `PASS` | **`ACCEPTED`** | `214342485d396134` | Tier 0 EWA/2DGS/`Q16` (`2.286` LSB), Stiefel `VUXB` (`5.2e-16`), `.vuxs` `4,564` B (`12/12` KNN), `7/7` `0 B` Z-buf classes, ARMv6-M `25,896` B. |
| **ADR-14** | `proofs/adr/adr14_gaussian_splat_runtime_codecs.json` | `5 / 5` | `PASS` | **`ACCEPTED`** | `1f3cc9d48966e04f` | `.spz` `3.73`× vs `.ply`, `2DGS` `46.38` dB (`> 18.154` BFOS), `wgpu 30` (`Vulkan`) `66.19` dB parity, 4-pass `0 B` Z-buf, `4/4` `INV-SPLAT`. |
| **7 Backends** | `proofs/renders/manifest.json` | `7 / 7` | `PASS` | **`ACCEPTED`** | *(per-artifact SHA)* | All 7 classes (`0`, `1A`, `1B`, `2×3`, `3`) rendered with `0 B` Z-buffer and `js_banlist_clean: true`. |
| **ARMv6-M** | `proofs/cross_isa/thumbv6m_elf_audit.json` | `15 / 15` | `ACCEPTED` | **`ACCEPTED`** | `b17d13f632cfb3fc` | All 5 linked ELF32 profiles verified (`0` unsafe blocks, `0` float/alloc in all 4 Q16 profiles). |
| **WASM32** | `proofs/cross_isa/wasm32_parity.json` | `9 / 9` | `ACCEPTED` | **`ACCEPTED`** | `3a031ec051ae5853` | `100.0%` bit-exact SHA-256 across `x86_64 -O0/-O3` & zero-import `wasm32 -O3` (`4,853,210 B`) on all 4 workloads. |
| **Studio E2E** | `proofs/renders/studio_wasm32_webgl2_e2e.json` | `16 / 16` | `ACCEPTED` | **`ACCEPTED`** | `578fc252bc859d08` | `0` HTML/CSS DOM UI, `0`-bit Z-buf, `0` WASM imports, `0 B` leak / 120 frames, `+13,016` X-Ray hidden px, `14,124` `vux-font` tris. |
| **Studio App F** | `proofs/renders/studio_appendix_f_audit.json` | `8 / 8` | `PASS` | **`ACCEPTED (QUALIFIED)`** | `7a1b30f667d50208` | `0` native widgets (`DIR-07`), `33/33` unobstructed, `chg=0.5345`, `L1=13.15`, `trackSpread=0.9957`, `24x24` audit `33/33` (`DIR-04` honest). |
<!-- /VUX_LIVING_BLOCK:TABLE_6_4_LEDGER -->

<!-- N1_LIVING_BLOCK:SOR_GOVERNANCE -->
### Number One System of Record (SoR) Governance Ledger (seq `#1560`, `781d78d791b0`)

| Governance Metric | Verified Value |
|---|---:|
| **Governance Stream Watermark** | `seq #1560` (`781d78d791b0`) |
| **Active Authoritative Directives (L2)** | `15` |
| **Active Architectural Decisions (ADRs)** | `31` |
| **Institutional Lessons Learned** | `37` (`27` verified) |
| **Unresolved Execution Crashes** | `32` |
| **Bridge Crew KPI Scores** | Eng `22.7/100` · Sec `85/100` · Bridge `40.9/100` |

| Seq | Severity | Active Directive |
|---:|:---:|---|
| `#6` | `MANDATORY` | **DIR-04: Empirical Burden of Proof & Honest Constraint Disclosure** — No ADR, whitepaper metric, or benchmark claim may be accepted without a deterministic machine-readable receipt in proofs/ sealed by proofs/ledger_manifest.json. Never hide theoretical or empirical ceilings (Shannon noise floor, A1 VQ coherence ceiling, high-freq photo PSNR). |
| `#37` | `BLOCKING` | **Crew Remediation Gate: VectorUXFramework v1.0 Empirical Release & Knowledge Base Readiness** — HOLD (Avg KPI 26.9/100, 1 blocker(s)): Release blocked on "VectorUXFramework v1.0 Empirical Release & Knowledge Base Readiness" until resolved: [security] Dynamic code execution via eval() or new Function() (crates/vux-math/src/curve.rs) (high); Dynamic code execution via eval()… |
| `#41` | `BLOCKING` | **DIR-05: Pure-Vector Zero-HTML/CSS Screen Invariant, Full UI Wireframe & Tessellation Occlusion** — Nothing shown on screen may be non-vectorized. Rendering visible UI chrome, text, buttons, panels, or controls with HTML/CSS violates this invariant. The entire VectorUX UI and 3D scene MUST support full wireframe visualization, and analytical tessellation (BSP-ordered with 0-by… |
| `#42` | `MANDATORY` | **DIR-06: Continuous Living Whitepaper Synchronization** — Keep docs/whitepaper/VECTORUX_WHITEPAPER.md continuously synchronized with every new empirical receipt, ADR, milestone, and proof ledger update via automated deterministic binding and drift verification against proofs/. |
| `#124` | `MANDATORY` | **DIR-07: Dual-Tier Conformance (VectorUX Certified 100% Full Vector vs Opt-In Runtime Compat Mode)** — VectorUX Certified builds MUST remain 100% Full Vector (zero native widgets, zero HTML/CSS UI chrome, zero SVG <text>, zero raster assets per DIR-01/DIR-05). Compat Mode is an explicit opt-in, non-certified host-adapter layer strictly restricted to native runtime capabilities Ve… |
| `#401` | `MANDATORY` | **[Tenant: shadow-software-platform] Host KAGE Hardware Power/Thermal Concurrency Guard** — On host KAGE (Ryzen 9 7900X3D + RTX 4080 SUPER), prevent recurring Kernel-Power 41 (BugcheckCode=0) instant hardware power-offs: do NOT run unbounded all-core builds (cargo build/test, C++/MSVC, multi-agent test swarms) concurrently with live 3D games (StreetFighter6.exe) or hea… |
| `#606` | `BLOCKING` | **Crew Remediation Gate: BMAD Architecture Review: Unreal Engine 5.8 VectorUX UI Editor, ArtCraft Asset Pipeline, 14-Spec Comprehensive UI Library & Multi-Hardware Simulator (Flipper Zero minimum to VectorUX Linux/Windows/VR/AR)** — HOLD (Avg KPI 52.6/100, 1 blocker(s)): Release blocked on "BMAD Architecture Review: Unreal Engine 5.8 VectorUX UI Editor, ArtCraft Asset Pipeline, 14-Spec Comprehensive UI Library & Multi-Hardware Simulator (Flipper Zero minimum to VectorUX Linux/Windows/VR/AR)" until resolved:… |
| `#897` | `BLOCKING` | **Crew Remediation Gate: BMAD Phase 1-4 Architectural Review: VUX-SPEC-08 Comprehensive VectorUX DSL, Real-Time Entity Runtime, Non-Blocking Correlation Event System, Global Navigation FSM + 5-Tier Scopes, Headless Equation Testing VM & Pure-Vector Live VSCode-Grade IDE** — HOLD (Avg KPI 52.6/100, 1 blocker(s)): Release blocked on "BMAD Phase 1-4 Architectural Review: VUX-SPEC-08 Comprehensive VectorUX DSL, Real-Time Entity Runtime, Non-Blocking Correlation Event System, Global Navigation FSM + 5-Tier Scopes, Headless Equation Testing VM & Pure-Vec… |
| `#1100` | `BLOCKING` | **Crew Remediation Gate: Whole-Workspace Adversarial Production-Readiness Audit vs 2026 SOTA (Vello, Slug, Taffy, Parley, AccessKit, Slint, GPUI, A2UI/AG-UI/MCP Apps): Verifying if VectorUXFramework is truly usable or research theatrics** — HOLD (Avg KPI 52.6/100, 1 blocker(s)): Release blocked on "Whole-Workspace Adversarial Production-Readiness Audit vs 2026 SOTA (Vello, Slug, Taffy, Parley, AccessKit, Slint, GPUI, A2UI/AG-UI/MCP Apps): Verifying if VectorUXFramework is truly usable or research theatrics" until r… |
| `#1205` | `BLOCKING` | **Crew Remediation Gate: Adversarial Production-Readiness Audit Round 1 of VectorUX v2.0 (commit c33459c)** — HOLD (Avg KPI 52.6/100, 1 blocker(s)): Release blocked on "Adversarial Production-Readiness Audit Round 1 of VectorUX v2.0 (commit c33459c)" until resolved: [security] Dynamic code execution via eval() or new Function() (crates/vux-math/src/curve.rs) (high); Dynamic code executi… |
| `#1360` | `BLOCKING` | **Crew Remediation Gate: External Adversarial Whitepaper Review Remediation & Hardening Sprint (WS1-WS4: 199-spec compliance matrix & host boundaries, Q16 camera-relative rebasing & eps conditioning, ADR-04 135/136 gate resolution, WebGL2 Studio <=16ms p99 & rgb_raster <1000ms opt…** — HOLD (Avg KPI 49.5/100, 1 blocker(s)): Release blocked on "External Adversarial Whitepaper Review Remediation & Hardening Sprint (WS1-WS4: 199-spec compliance matrix & host boundaries, Q16 camera-relative rebasing & eps conditioning, ADR-04 135/136 gate resolution, WebGL2 Studio… |
| `#1546` | `ADVISORY` | **Beware V: Drive Free-Space & NVMe Disconnect Guardrail** — Check V: free space before heavy builds, renders, or >5 GB writes (caution <100 GB, hard stop <50 GB free); avoid concurrent heavy write storms on V:; clean up temp/build outputs; verify git fsck --full before committing if active on 2026-12-08; if V: vanishes, halt I/O and requ… |

| Seq | Decision (ADR) | Rationale |
|---:|---|---|
| `#315` | **ADR-16: VectorUX OS 2.1 Zero-Jitter Diff-Blit Compositor, Kernel vtcon Unbind & Full HTML5/SVG/Form Pure-Vector Browser** | 4/4 vux-desktop tests PASS (including script/style non-leak, entity decoding, relative URLs, tables, forms, inline SVG ops), 0 clippy warnings, 247 MB vectorux-os-2.1.0-amd64.iso built with 0 Xorg/Wayland/GTK/Qt/FreeType/Fontconfig packages, and live-verified inside VirtualBox V… |
| `#403` | **[Tenant: shadow-software-platform \| Host KAGE] Applied Software Mitigation Baseline (CARGO_BUILD_JOBS=8 + Balanced Power Plan)** | Mitigates transient CPU+GPU power/thermal cutoff risk on KAGE (Ryzen 9 7900X3D + RTX 4080 SUPER) following the 2026-12-02 11:43:23-27 EST Kernel-Power 41 incident. Hardware-level items still pending operator execution: disable NVIDIA App Auto-OC (+102/+200 MHz), enable HWiNFO64… |
| `#866` | **ADR-17: UE 5.8 Comprehensive VectorUX Editor, ArtCraft Foundry & 13-Hardware Simulator** | Zero external Rust crates, 0 B hardware Z-buffer, exact 25,891 B ARMv6-M Flash floor preserved, 302 Rust + 3 UE5 C++ automation tests passing, 8 live UE5 GPU screenshots visually verified. |
| `#900` | **ADR-18: VUX-DSL Compiler, jQuery/Unity Entity Runtime, Non-Blocking Correlation-ID Events, Global Navigation FSM, Headless Equation Testing VM & Pure-Vector VSCode-Grade Live IDE** | Implemented zero-dependency no_std vux-dsl crate, vux dsl CLI + JSON-RPC 2.0 LSP server, zero-import wasm32-unknown-unknown shim (100% bit-exact x86_64 == wasm32 SHA-256 parity), and zero-DOM WebGL2 Live DSL IDE verified 11/11 in Playwright Chromium with 0-byte arena leak and 0-… |
| `#1192` | **Completed VectorUX v2.0 Production Re-Architecture (VUX-SPEC-09)** | Completed VectorUX v2.0 Production Re-Architecture (VUX-SPEC-09) |
| `#1216` | **Shipped VectorUXFramework v0.1.0 Anywhere-Runtime 3D GitHub Pages documentation portal (Three.js GLSL shaders, 5 Archify blueprints, rustdoc API, KaTeX whitepaper + Lean 4 + proof ledger, live WASM32 Studio/IDE) via PR #49 (4b1c2eb8) and published Release v0.1.0 with 7 signed as…** | Shipped VectorUXFramework v0.1.0 Anywhere-Runtime 3D GitHub Pages documentation portal (Three.js GLSL shaders, 5 Archify blueprints, rustdoc API, KaTeX whitepaper + Lean 4 + proof ledger, live WASM32 Studio/IDE) via PR #49 (4b1c2eb8) and published Release v0.1.0 with 7 signed as… |
| `#1345` | **Merged PR #52 (7a8a9170) and deployed VectorUX docs portal with live Web Hatari v2.6.1 Atari 520STfm emulator (Shadow Dojo OS v2.5.0), live Flipper Zero Q16.16 Rust WASM emulator, 7 fresh Shadow Dojo OS captures, and full zero-presentron / zero-3rd-party-IP scrubbing verified ac…** | Merged PR #52 (7a8a9170) and deployed VectorUX docs portal with live Web Hatari v2.6.1 Atari 520STfm emulator (Shadow Dojo OS v2.5.0), live Flipper Zero Q16.16 Rust WASM emulator, 7 fresh Shadow Dojo OS captures, and full zero-presentron / zero-3rd-party-IP scrubbing verified ac… |
| `#1364` | **Merged PR #53 (d350bcde) and deployed updated VectorUX docs portal: removed internal whitepaper harnesses (vux-thumb-harness, vux-wasm-shim) and internal vux-cli audit modules (whitepaper, verify_adrs, elf_audit, datasets) from public docs/API (now 10 public crates, 8 CLI comman…** | Merged PR #53 (d350bcde) and deployed updated VectorUX docs portal: removed internal whitepaper harnesses (vux-thumb-harness, vux-wasm-shim) and internal vux-cli audit modules (whitepaper, verify_adrs, elf_audit, datasets) from public docs/API (now 10 public crates, 8 CLI comman… |
| `#1368` | **Merged PR #54 (1b31c8d8) and deployed GitHub Pages: replaced all 13 javadoc occurrences with document reference / Document Reference across scripts/build_docs_site.py and .github/workflows/pages.yml, added javadoc to automated _site/ compliance guards, and verified 0 live occurr…** | Merged PR #54 (1b31c8d8) and deployed GitHub Pages: replaced all 13 javadoc occurrences with document reference / Document Reference across scripts/build_docs_site.py and .github/workflows/pages.yml, added javadoc to automated _site/ compliance guards, and verified 0 live occurr… |
| `#1372` | **Deployed phone-friendly responsive VectorUX documentation portal (PR #55, merge aeb9aca6, Pages run 47930528804) with zero lost content across 360x800, 390x844, and 1440x900 viewports.** | Deployed phone-friendly responsive VectorUX documentation portal (PR #55, merge aeb9aca6, Pages run 47930528804) with zero lost content across 360x800, 390x844, and 1440x900 viewports. |
| `#1404` | **Adversarial Whitepaper Review Remediation & Hardening Sprint (WS1-WS4)** | WS1: 199-spec 3-tier compliance matrix (163 Tier A / 32 Tier B / 4 Tier C), multiscript BiDi/CJK and ear-clipping tests; WS2: Q16 camera-relative rebasing, 30-case eps_grad/eps_reg conditioning, WebGL2 Studio 9.9 ms med / 11.8 ms p99 (0-bit Z-buf, 120 static UI cache hits, 0 B l… |
| `#1558` | **VectorUX v0.2.0 Stress-Test Baseline, 12-Dimension Maturity Matrix & 4-Wave Remediation Roadmap** | Grounded in 44 verified M1-M3 empirical findings (16/16 claims CLM-01..CLM-15 incl. CLM-08B, Gate 1 & Gate 2 PASS, 0 workspace mutations). Prioritizes surgical safety/trust fixes (Wave 1: GenUI Gate closure, CONTRA-04 blur, Flipper deadlock, WASM OOM, DSL bridge parity) ahead of… |

| Seq | Verified | Institutional Lesson | Prevention Rule |
|---:|:---:|---|---|
| `#385` | `NO` | **Pass-5 Adversarial Remediation: Exact IEEE-754 fmod_f64 in HCI & INV-CONTAIN Clamping in NRE BBox2D (BUG-ADV5-01..02)** | Use bit-exact IEEE-754 integer-mantissa fmod_f64 instead of a - trunc(a/b)*b in no_std f64 modulo, normalize -0.0 in Min/Max, and clamp BBox2D::inset and BBox2D::intersect origins inside parent/clip bounds so INV-CONTAIN holds even on disjoint or over-padded boxes. |
| `#400` | `YES` | **[Tenant: shadow-software-platform \| Host KAGE] Instant Hardware Power-Off (Kernel-Power 41, BugcheckCode=0) Under Concurrent All-Core Build + Live GPU Load** | On host KAGE (tenant shadow-software-platform), NEVER run unbounded all-core compilations (cargo build/test, MSBuild, Playwright/agent swarms) concurrently with live GPU workloads (StreetFighter6.exe, ollama, 3D engines). Close GPU workloads before release builds or cap parallel… |
| `#867` | `YES` | **UE 5.8 OBJ Scaling, Linear-vs-sRGB Slate & Screenshot Sequencing** | Always log GetBoundingBox() on imported ArtCraft meshes, always convert hex UI colors with FromSRGBColor, and always separate state changes from FScreenshotRequest across distinct timer ticks. |
| `#956` | `YES` | **VUX-DSL Adversarial Review: 12 Defects Caught Regression-First** | VUX-DSL Adversarial Review: 12 Defects Caught Regression-First |
| `#986` | `NO` | **Whole-Repo Adversarial Pass: 53 Defects Hardened Across 9 Crates + WebGL2 Studio IDE** | Enforce regression-first adversarial testing across all 9 crates plus browser E2E for 6 systemic invariant classes: (1) UTF-8 char-boundary truncation & indexing (never slice by byte offset or rfind()+1), (2) IEEE-754 NaN/Inf/overflow/underflow prescaling before clamp or matrix… |
| `#1102` | `YES` | **Whole-Workspace Adversarial Audit (2026-12-06): VectorUXFramework Rated 2.1/10 Usability — Purge Verification Theatrics & Zero-Dep Dogma Above Kernel** | Whole-Workspace Adversarial Audit (2026-12-06): VectorUXFramework Rated 2.1/10 Usability — Purge Verification Theatrics & Zero-Dep Dogma Above Kernel |
| `#1393` | `YES` | **Resolved failure in `cargo clippy --workspace --all-targets -j 8 -- -D warnings`: error: manually filling a slice** | When encountering "error: manually filling a slice" on `cargo clippy --workspace --all-targets -j 8 -- -D warnings`, inspect recent changes and avoid previously failed approaches. |
| `#1545` | `NO` | **V: Drive (Samsung 990 PRO 4TB) NVMe Disconnect & Full-Disk Risk** | Check (Get-PSDrive V).Free/1GB before heavy builds or >5 GB writes (caution <100 GB, hard stop <50 GB, target >=350 GB free); avoid concurrent multi-repo write storms on V:; prune build/temp artifacts; run git fsck --full before committing in repos active on 2026-12-08 (especial… |
| `#1547` | `NO` | **Tier 0 Stress-Test Breaks: BSP/OIT Occlusion Inversion, Dropped CONTRA-04 Blur, Mode 1 ROM Script Gaps & Q16 Non-Rigid Collapse (M1)** | 1) Never claim universal 0-byte Z-buffer 3D occlusion/OIT for interlocking non-convex curved SDFs or intersecting extruded slabs without analytical ray-interval/CSG merging or explicit convex-planar scope guards. 2) Verify every perceptual material parameter (including sdf_feath… |
| `#1548` | `NO` | **Tier 1 vux-runtime Stress-Test Breaks: Missing Desktop Text Editing/IME/Widgets & CPU vello_cpu Frame-Pacing Collapse (M2)** | 1) Benchmark vux-runtime frame pacing continuously on live_dashboard_1000 and 10k-item ScrollView; never claim 120 FPS until Taffy/Parley caching, viewport virtualization, and GPU vello rendering empirically measure <8.33 ms warm. 2) Treat IME, selection ranges, Parley x-offset… |
| `#1549` | `NO` | **Tier 2 GenUI Stress-Test Breaks: Verification Gate Bypasses (Overflow/Occlusion/Drift/Trap Modal) & AG-UI Split-Brain (M3)** | 1) Enforce Parley text-vs-inner-box overflow checks, opaque non-leaf overlap checks, WCAG 3:1 non-text contrast, and open-Modal >=1 focusable dismiss-control checks inside GenUiVerificationGate. 2) Bind VerifiedSurfaceReceipt to (surface_id, revision, viewport_w, viewport_h) and… |
| `#1550` | `NO` | **Cross-Tier & Edition Fractures: DSL-to-Runtime Divergence, WASM Arena Trap, Flipper Deadlock & Uncompiled Lean 4 (M1-M3)** | 1) Maintain differential parity tests between VectorUxTestVm and UiTree::from_dsl_world so layout geometry, modal contents, and event bindings cannot silently diverge. 2) Never emit blocking FuriWaitForever calls inside Flipper GUI input callbacks (use timeout 0). 3) Enforce gra… |
<!-- /N1_LIVING_BLOCK:SOR_GOVERNANCE -->

---

## 7. Capabilities, Proven Constraints & Failure Modes

Scientific integrity demands equal rigor in reporting architectural limits and falsified hypotheses:

1. **Shannon Incompressibility Floor on High-Entropy Noise (Theorem 4.2):** On i.i.d. uniform (`B1`, 16D) and isotropic Gaussian (`B2`, 64D) white noise, no spatial tree can break the Shannon source-coding bound ($R_{\text{Gauss}} = N\log_2(1/\varepsilon)$ bits/vec). Empirically, `VUXB` lossless `f32` reaches `1.057×` on `B1` (`0.977×` vs `zlib`) and triggers `0x04 IncompressibleRawFallbackLeaf` on `B2` at `0.999×` (`1.0011×` header/framing overhead, `0.925×` vs `zlib`), while lossy centroid quantization suffers `66.0%` (`B1`) and `85.8%` (`B2`) relative RMSE. `VUXB` provides major lossless/lossy gains **exclusively** on structured, clustered, quantized, or low-intrinsic-dimension manifolds ($d_{\text{eff}} \ll N$).
2. **Coordinate-Coherence VQ Ceiling on Rotated Clustered Data (`A1` vs `A5`):** As proven in Section 4.5, oblique PCA splits yield only **`+1.496%`** matched-rate MSE gain (`0.00%` at $K=8, 16$) on `A1` because random 32D orthonormal embedding leaves a single coordinate aligned at $|r_{\text{loc}}| = 0.997093$ with each cluster's dominant curve, whereas exact 32D Sylvester-Hadamard embedding (`A5`) yields **`+39.376%`** matched-rate MSE gain. Practitioners should expect $\ge 15\%$ oblique MSE wins only when principal eigenvectors are genuinely spread across coordinates (`A2` `+16.38%`, `A5` `+39.38%`), NOT uniformly on every rotated dataset.
3. **High-Frequency Natural Photography Vectorization Limit:** Offline BFOS/OKLab polygonization excels on smooth gradients (`38.09 dB`, `306 B`), technical CAD schematics (`55.30 dB`, `3,686 B`), and UI cards (`57.33 dB`, `15,386 B`), but degrades sharply on stochastic high-frequency textures (`synthetic_high_freq_texture`: **`18.154 dB` PSNR**, **`0.3152` SSIM**, `66,606 B > 65,536 B` raw RGBA). Natural photographic imagery remains fundamentally band-limited by pixel/frequency entropy rather than piecewise-smooth vector contours.
4. **Discrete Lattice Nyquist Floor & Degenerate Viewports:** Per Theorem 3.2, readable printable ASCII requires a minimum **$5 \times 7$ addressable pixels** ($3 \times 2$ Unicode Braille cells $= 6 \times 8$ sub-dots); below `3×5 px`, symbolic Braille fallback is mandatory (`NyquistBrailleFallback`). Viewports with `width == 0 || height == 0` return empty frames, and `1×1` / `10000×1` viewports suppress optical geometry while preserving semantic ARIA trees.
5. **Fixed-Point Local Domain Bound ($\mathcal{D}_Q = [-128, +128]$):** Class 0/1A integer Q16.16 arithmetic requires local coordinates strictly inside $[-128, +128]$ (`OutOfDomainQ16` rejected unless preprocessed by the verified camera-relative rebasing pass); global $1000\times$ zooming is supported on Class 1B–3 via `det_f64` camera-relative rebasing and on rebased Class 1A tiles.
6. **V8 JIT Scalar Float Parity (`ADR-01` Qualification):** On tight scalar `Float64Array` math loops lacking 64-bit integer precision requirements, Node.js `v24.16.0` TurboFan emits SSE2 code matching native Rust `f64` (`8.527 ms` vs `9.241 ms`, `0.923×`). Rust's decisive empirical advantages lie in exact Q32.32/Q46 fixed-point throughput (**`52.364×`** over Node `BigInt`), bare-metal ARMv6-M deployment (`25,896 B` Flash, `0` heap), zero-import WASM32, and bit-exact cross-ISA `det_f64` determinism.
7. **Browser Sandboxes, Pixel Convolution Filters & Offline Oracle Latency:** Browser `<input type="file">` permissions require an invisible host file trigger; cross-origin `<iframe>` sandboxes restrict remote DOM inspection; SVG raster convolution filters (`feGaussianBlur`, `feConvolveMatrix`, `feDisplacementMap`, `feTurbulence`) emit structured `UnsupportedPixelFilter` diagnostics alongside opt-in bounded SDF fallbacks; and the single-threaded CPU `rgb_raster` backend (`327.703 ms` at `640×360` after tile/scanline culling) serves as a deterministic golden CI oracle while interactive UI rendering uses Class 3 `webgl2_sdf` (`11.8 ms` p99 at `1280×720`, `DEPTH_BITS = 0`) or Class 2 `canvas2d_js`.
8. **Adversarial Query Selectivity Degradation (`C1`–`C4`, `d_eff -> N`):** When data lacks compressible spatial structure (`C1`, `0x04` fallback) or intrinsic dimensionality approaches ambient dimension (`C3`, 16D noisy), hyperplane pruning degrades to **`99.96%`** scan (`C1`) and **`78.97%`–`99.95%`** range/k-NN scan (`C3`), though exact oracle parity (`0` mismatches) is unconditionally preserved.
9. **Formal Verification Toolchain Gate (`ADR-12 p6`):** Lean 4 `lake` is absent on the build host, so `61` theorems across `9` `.lean` files undergo source/syntax auditing only and `p6_nre_parity_and_formal_lean_corpus_audit` remains explicitly failed/unwaived (`UNVERIFIED_TOOLCHAIN_MISSING`, `ADR-12` `6/7`) until `lake` is installed and executed cleanly.
10. **Gaussian Splatting Honest Boundaries (`DIR-04`, `ADR-13` & `ADR-14`):**
    - *Order-Dependent 3D Alpha Blending vs. Analytical Volumetric Integration:* Centroid-sorted 3D ellipsoids in `Radiance3D` and `DataFieldOit` approximate radiative transfer rather than exact analytical overlap integration; mitigated by StopThePop per-tile depth sorting (Radl et al., 2024), oriented `PlanarDisk2D` surface splats (Huang et al., 2024), and commutative order-independent `DataFieldAdditive` for quantitative density fields.
    - *Cross-Vendor GPU `f32` Variance & Quantitative SH Prohibition:* GPU WGSL `exp()` and blend units differ by 1–4 ULPs (`65.37–69.86 dB` parity on RTX 4080 SUPER Vulkan) relative to the cross-ISA bit-exact Tier 0 `det_f64` golden oracle. Quantitative `DataFieldAdditive` and `DataFieldOit` strictly disable view-dependent SH degrees 1–3 (`OKLCH_CYLINDER_C0 = 0.08`, `sh_degree = 0`).
    - *`.spz` v4 ZSTD Boundary & `DIR-05` Wireframe Cap:* Clean-room `vux-splat` decodes `.spz` v1–v3 (RFC 1951/1952 gzip) with zero third-party crates and explicitly rejects `.spz` v4 (ZSTD) with `SpzUnsupportedVersion(4)`. `DIR-05` wireframe overlays cap at `wireframe_budget = 2_048` by default to prevent stroke saturation on large clouds, while 2DGS image fitting (`encode_vux_gs2d`) runs offline/at import time rather than on Class 1A MCUs. All benchmark clouds are procedurally generated (`0 B` binary fixtures in Git).

---

## 8. References & Reproducibility Protocol

### 8.1 Primary Scientific & Standards References

1. Barr, A. H. (1981). *Superquadrics and Angle-Preserving Transformations*. IEEE Computer Graphics and Applications, 1(1), 11–23.
2. Bentley, J. L. (1975). *Multidimensional Binary Search Trees Used for Associative Searching*. Communications of the ACM, 18(9), 509–517.
3. Breiman, L., Friedman, J., Olshen, R., & Stone, C. (1984). *Classification and Regression Trees*. Wadsworth.
4. Chlumský, V. (2015). *Shape Decomposition for Multi-Channel Distance Fields*. Master's Thesis, Czech Technical University in Prague.
5. Chou, P. A., Lookabaugh, T., & Gray, R. M. (1989). *Optimal Pruning with Applications to Tree-Structured Source Coding and Modeling*. IEEE Trans. Information Theory, 35(2), 299–315.
6. Dasgupta, S., & Freund, Y. (2008). *Random Projection Trees and Low Dimensional Manifolds*. Proc. ACM STOC, 537–546.
7. Dekker, T. J. (1971). *A Floating-Point Technique for Extending the Available Precision*. Numerische Mathematik, 18(3), 224–242.
8. Edelman, A., Arias, T. A., & Smith, S. T. (1998). *The Geometry of Algorithms with Orthogonality Constraints*. SIAM J. Matrix Analysis and Applications, 20(2), 303–353.
9. Fuchs, H., Kedem, Z. M., & Naylor, B. F. (1980). *On Visible Surface Generation by A Priori Tree Structures*. Proc. ACM SIGGRAPH, 124–133.
10. Guttman, A. (1984). *R-Trees: A Dynamic Index Structure for Spatial Searching*. Proc. ACM SIGMOD, 47–57.
11. Higham, N. J. (2005). *The Scaling and Squaring Method for the Matrix Exponential Revisited*. SIAM J. Matrix Analysis and Applications, 26(4), 1179–1193.
12. Lengyel, E. (2017). *GPU-Centered Font Rendering Directly from Glyph Outlines*. Journal of Computer Graphics Techniques (JCGT), 6(2), 31–47. (US Patent `10,373,352` dedicated to the public domain March 17, 2026 via USPTO Form SB/43.)
13. Linde, Y., Buzo, A., & Gray, R. M. (1980). *An Algorithm for Vector Quantizer Design*. IEEE Trans. Communications, 28(1), 84–95.
14. Loop, C., & Blinn, J. (2005). *Resolution Independent Curve Rendering using Programmable Graphics Hardware*. ACM TOG (SIGGRAPH), 24(3), 1000–1009.
15. McInnes, L., Healy, J., & Melville, J. (2018). *UMAP: Uniform Manifold Approximation and Projection for Dimension Reduction*. arXiv:1802.03426.
16. Ottosson, B. (2020). *A Perceptual Color Space for Image Processing (Oklab)*. https://bottosson.github.io/posts/oklab/
17. Paterson, M. S., & Yao, F. F. (1990). *Efficient Binary Space Partitions for Hidden-Surface Removal and Solid Modeling*. Discrete & Computational Geometry, 5(1), 485–503.
18. Payne, M. H., & Hanek, R. N. (1983). *Radian Reduction for Trigonometric Functions*. ACM SIGNUM Newsletter, 18(1), 19–24.
19. Shannon, C. E. (1959). *Coding Theorems for a Discrete Source with a Fidelity Criterion*. IRE National Convention Record, 7(4), 142–163.
20. van der Maaten, L., & Hinton, G. (2008). *Visualizing Data using t-SNE*. JMLR, 9, 2579–2605.
21. Venna, J., & Kaski, S. (2006). *Local Multidimensional Scaling*. Neural Networks, 19(6–7), 889–899.
22. Verma, N., Kpotufe, S., & Dasgupta, S. (2009). *Which Spatial Partition Trees Are Adaptive to Intrinsic Dimension?* Proc. UAI, 565–574.
23. Standards: WHATWG HTML Living Standard (pinned `2026-11-27`, `docs/specs/whatwg_html_elements.json`), IETF RFC 8949 (CBOR), IETF RFC 8746 (Typed Arrays for CBOR), W3C WCAG 2.1, Unicode UAX #9 & UAX #29.
24. Zwicker, M., Pfister, H., van Baar, J., & Gross, M. (2001). *Surface Splatting*. Proc. ACM SIGGRAPH, 371–378.
25. Zwicker, M., Pfister, H., van Baar, J., & Gross, M. (2002). *EWA Splatting*. IEEE Trans. Visualization and Computer Graphics, 8(3), 223–238.
26. Kerbl, B., Kopanas, G., Leimkühler, T., & Drettakis, G. (2023). *3D Gaussian Splatting for Real-Time Radiance Field Rendering*. ACM Trans. Graphics (SIGGRAPH), 42(4), 139:1–139:14.
27. Radl, L., Steiner, M., Parger, M., Weinrauch, A., Kerbl, B., & Steinberger, M. (2024). *StopThePop: Sorted Gaussian Splatting for View-Consistent Real-Time Rendering*. ACM Trans. Graphics (SIGGRAPH), 43(4), 64:1–64:17.
28. Huang, B., Yu, Z., Chen, A., Geiger, A., & Gao, S. (2024). *2D Gaussian Splatting for Geometrically Accurate Radiance Fields*. Proc. ACM SIGGRAPH (`arXiv:2403.17888`).
29. Zhang, X., Ge, X., Xu, T., He, D., Wang, Y., Qin, H., Lu, G., Geng, J., & Zhang, J. (2024). *GaussianImage: 1000 FPS Image Representation and Compression by 2D Gaussian Splatting*. Proc. ECCV (`arXiv:2403.08551`).
30. Khronos Group (2026). *glTF 2.0 `KHR_gaussian_splatting` Extension Specification* (ratified September 3, 2026; `https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_gaussian_splatting`).
31. Niantic Labs (2024–2026). *`.spz` Compressed Gaussian Splat Format Specification (v1–v4)* (`https://github.com/nianticlabs/spz`).

### 8.2 Deterministic Reproducibility Protocol

Every metric, SHA-256 digest, ELF32 section audit, cross-ISA WASM32 parity check, Gaussian Splat benchmark, and rendered showcase artifact can be reproduced cleanly offline with zero external crate downloads:

```powershell
# 1. Build full release workspace & run all unit/integration tests (cap jobs on host KAGE)
$env:CARGO_BUILD_JOBS = "8"
cargo test --workspace --release

# 2. Reproduce Gaussian Splat CLI benchmarks & 2DGS fitting (`vux-splat` zero external crates)
cargo run --release -p vux-cli -- splat bench --splats 1024 --width 320 --height 240
cargo run --release -p vux-cli -- splat fit2d --synthetic --width 64 --height 64 --max-splats 1024 --iters 90 -o fit2d.vuxb

# 3. Rebuild bare-metal ARMv6-M ELF32 profiles & audit (thumbv6m-none-eabi)
cargo rustc --manifest-path crates/vux-thumb-harness/Cargo.toml --target thumbv6m-none-eabi --release --no-default-features --features q16_class1a_core -- -C link-arg=-Tcrates/vux-thumb-harness/link.x -C link-arg=--gc-sections
cargo run --release -p vux-cli -- audit-elf crates/vux-thumb-harness/target/thumbv6m-none-eabi/release/audit_elves/vux_thumb_q16_class1a_core.elf

# 4. Rebuild zero-import WASM32 cdylib for Node.js v24 cross-ISA parity
cargo build --manifest-path crates/vux-wasm-shim/Cargo.toml --target wasm32-unknown-unknown --release

# 5. Regenerate ALL ADR-01..ADR-14 receipts, 7-backend showcase renders, and clean-room diff
cargo run --release -p vux-cli -- verify-adrs --out-dir proofs/adr --adr 01,02,03,04,05,06,07,08,09,10,11,12,13,14
cargo run --release -p vux-cli -- verify-all --out-dir proofs
cargo run --release -p vux-cli -- verify-all --out-dir target\cleanroom_proofs --diff-against proofs

# 6. Peer-review audit, governance check, IEEEtran LaTeX/PDF, and dual-ledger verification
python scripts/audit_workflows.py
python scripts/verify_gaussian_splats_peer_review.py
python docs/whitepaper/build_ieee_whitepaper.py --regen-figures
python docs/whitepaper/build_ieee_whitepaper.py --verify
cargo run --release -p vux-cli -- whitepaper verify
n1 whitepaper verify --json
```
