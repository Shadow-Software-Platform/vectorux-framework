# VectorUXFramework — BMAD Phase 1: Domain Analysis, SOTA Audit & Formal Mathematical Foundations

**Document ID:** `VUX-SPEC-01`  
**Document Status:** BMAD Phase 1 Finalized Deliverable (Post-Red-Team Harmonized & Empirically Verified)  
**Authoring Party:** BMAD Core Architecture & Domain Analysis Party (PM, BA, Systems Architect, UX/UI Lead, Computational Geometry SME)  
**Normative HTML Snapshot:** Pinned `2026-11-27` WHATWG HTML Living Standard (`whatwg_html_elements.json`: 115 concrete named elements + 1 `autonomous-custom-element` = 116 elements; 22 `<input>` type states; **138 element/control specifications**, plus normative 2025/2026 non-tag interactive APIs & explicit SVG 2.0 / MathML Core analytical subsets)  
**Empirical Proof Receipt:** `verify_phase1_fixes.py` (14 verification suites, 100% pass across all Phase 1A and Phase 1B adversarial red-team counterexamples, exit code `0`)  
**Governance Rule:** Every mathematical equation, error bound, complexity claim, and hardware budget in this specification is either formally derived or explicitly tagged as a falsifiable hypothesis (**H1–H6**) scheduled for empirical measurement in Phase 5. Zero raster assets, zero OS/bitmap fonts, zero ungrounded claims.

---

## Global Notation & Numeric Conventions

| Symbol | Formal Definition |
|---|---|
| $\mathbb{R}, \mathbb{R}_{>0}, \mathbb{R}_{\ge 0}$ | Real numbers, strictly positive reals, non-negative reals |
| $\|\mathbf{v}\|_2, \|\mathbf{v}\|_1, \|\mathbf{v}\|_\infty, \|\mathbf{v}\|_0$ | Euclidean, Manhattan, supremum, and support-cardinality ($\#\{i : v_i \neq 0\}$) norms |
| $\|M\|_\infty, \|M\|_2, \|M\|_F$ | Induced $\ell_\infty$ row-sum norm ($\max_i \sum_j |M_{ij}|$), spectral norm ($\sigma_{\max}$), Frobenius norm |
| $\langle \mathbf{u}, \mathbf{v} \rangle = \mathbf{u}\cdot\mathbf{v} = \mathbf{u}^\top \mathbf{v}$ | Standard Euclidean inner product |
| $\operatorname{clamp}(x, a, b)$ | $\min(\max(x, a), b)$ for $a \le b$ |
| $\operatorname{sgn}(x), \operatorname{sgn}_+(x)$ | $\operatorname{sgn}(x) \in \{-1, 0, +1\}$; $\operatorname{sgn}_+(x) = +1$ if $x \ge 0$ else $-1$ |
| $\operatorname{spow}(x, e)$ | Signed power $\operatorname{sgn}(x)\,|x|^e$ for $e > 0$, with $\operatorname{spow}(0, e) \triangleq 0$ |
| $\Delta_Q = 2^{-16}, \; \epsilon_q = 2^{-17}$ | Q16.16 fixed-point ULP ($\approx 1.5258789 \times 10^{-5}$) and half-ULP rounding bound ($\approx 7.6293945 \times 10^{-6}$) |
| $\mathcal{D}_Q = [-128.0, +128.0]$ | Canonical pre-clipped Q16.16 local coordinate domain (raw `i32` $\in [-2^{23}, +2^{23}]$) for Class 0/1A vector & SDF math |
| $\epsilon_{\text{f64}} = 2^{-53}$ | IEEE-754 binary64 unit roundoff ($\approx 1.1102230 \times 10^{-16}$) |

---

## 1. Executive Problem Statement, Universal Display Formalism & The "Vector Law" Axiom

### 1.1 Structural Failure Modes of Contemporary UI & Data Visualization Stacks

Contemporary graphical UI and high-dimensional data visualization stacks exhibit four structural architectural defects:

1. **Resolution-Bound Raster Entrapment:** Browser engines, game UI toolkits, and OS widget stacks terminate in fixed-resolution pixel grids at multiple layers—pre-rasterized font atlases (FreeType, DirectWrite, CoreText, MSDF textures), rasterized DOM compositor tiles (CSS 3D transforms), fixed-DPI bitmap assets (`PNG`, `JPEG`, `WebP`, `H.264`), and opaque OS-drawn widgets (`<select>`, `<input type="date|color|file">`). Under arbitrary 3D perspective foreshortening or $10\times$–$1000\times$ magnification, raster intermediates exhibit stair-stepping, blur, or $O(z^2)$ texture-memory explosion.
2. **Hardware Stratification & Z-Buffer Lock-In:** Conventional 3D UI frameworks presuppose hardware floating-point units (FP32/FP64), multi-megabyte RGBA framebuffers, hardware Z-buffers, and programmable GPU shaders (WebGL2/WebGPU/Vulkan/Metal). This categorically excludes deterministic execution on character/Braille TTYs, integer-only microcontrollers (ARM Cortex-M0+, RV32IM) driving 1-bit OLED/E-Ink displays, and continuous physical vector output hardware (HPGL plotters, laser galvos, XY oscilloscopes) where a Z-buffer is either SRAM-prohibitive or physically impossible.
3. **The Semantic-Visual Schism in Multi-Dimensional Data:** High-dimensional structured datasets ($N \ge 4$ attributes across $M$ records) force engineers into mutually exclusive encodings:
   - *Raw structured text* (JSON, CSV) preserves machine readability but requires $O(M)$ full scans without external indexes and carries zero native geometry.
   - *General-purpose lossless entropy codecs* (DEFLATE/gzip, Brotli, LZ4, Zstd) compress byte streams effectively but destroy spatial locality, demanding sequential decompression before random-access queries.
   - *Non-linear manifold embeddings* (t-SNE, UMAP) produce evocative 2D/3D scatter plots for human inspection but are non-invertible, hyperparameter-sensitive, stochastic, and incapable of exact machine querying.
4. **Fragmented Specification Parity:** Existing 3D UI toolkits implement ad-hoc widget subsets covering $<15\%$ of the WHATWG HTML Living Standard, forcing 2D "DOM Overlay" hacks that break 3D occlusion, accessibility, and cross-device portability.

---

### 1.2 Formal Display Tuple & Vector-Law Admissibility Axioms

> **Axiom 1 (The Vector Law):** *"If a device has a display satisfying minimal physical separability, contrast, temporal realizability, and deterministic addressability axioms, it can render any finite VectorUX Equation Graph with deterministically bounded geometric error and zero raster assets."*

A physical or virtual display apparatus is formally defined as a 4-tuple $D = (\Omega, \Phi, \Gamma, \kappa)$:

1. **Addressable Spatial Domain ($\Omega$):** A compact metric space $(\Omega, d_\Omega) \subset \mathbb{R}^2$ (or $\mathbb{R}^2 \times \{L, R\}$ for stereoscopic Class 3 displays), operating in one of two topological modes:
   - *Discrete Lattice ($\Omega_{\text{lat}}$):* Finite $W \times H$ grid of addressable sites $\{\mathbf{q}_{i,j}\}$ with pitch $\Delta x, \Delta y > 0$, fundamental spatial quantum $\delta_D \triangleq \min(\Delta x, \Delta y) > 0$, and lattice covering radius $\rho_D = \frac{1}{2}\sqrt{\Delta x^2 + \Delta y^2}$ ($\frac{\sqrt{2}}{2}\delta_D$ for square pixels).
   - *Continuous Stroke / Beam Domain ($\Omega_{\text{cont}}$):* Compact rectangle $[0, W_{\text{phys}}] \times [0, H_{\text{phys}}]$ (pen plotter, galvo laser, XY vector CRT) with minimum addressable spatial quantum $\delta_D \triangleq \max(\Delta_{\text{DAC}}, \frac{1}{2}\text{FWHM}_{\text{spot}}) > 0$.
2. **Temporal Refresh Capability ($\Phi$):** $\Phi = (f_{\min}, f_{\max}, \tau_{\text{lat}}, \mu_{\text{sync}})$, where $f_{\min} \in [0, f_{\max}]$ ($f_{\min} = 0\text{ Hz}$ permits bistable E-Ink, Braille, and static plotters), $f_{\max} \in (0, \infty)\text{ Hz}$, actuation latency $\tau_{\text{lat}} \in [0, \infty)\text{ s}$, and synchronization mode $\mu_{\text{sync}} \in \{\text{continuous}, \text{vsync}, \text{partial-dirty}, \text{stroke-sequential}\}$.
3. **Chromatic / Luminance Quantization Space ($\Gamma$):** $\Gamma = (\mathcal{C}_D, b_L, \mathbf{Q}_\Gamma)$, where $\mathcal{C}_D \subseteq \mathcal{C}_{\text{OKLCH}}$ is the physically realizable gamut (or 1-bit luminance/tactile set on Class 0/1A), $b_L \in \mathbb{Z}_{\ge 1}$ is effective luminance/channel bit depth, and $\mathbf{Q}_\Gamma: \mathcal{C}_{\text{OKLCH}} \to \Gamma$ is a total deterministic gamut-mapping and quantization operator (exact multi-level ordered Bayer dithering on Class 0/1A; OKLCH $\to$ linear sRGB on Class 1B/2/3).
4. **Compute & Execution Class ($\kappa$):** $\kappa = (\text{class}, M_{\text{sram}}, M_{\text{flash}}, \text{arith}, \text{raster\_mode})$ mapped onto the five canonical display classes defined in Section 2 (`Class 0`, `Class 1A`, `Class 1B`, `Class 2`, `Class 3`).

**Vector-Law Admissibility Axioms (A1–A4):** A display $D$ is Vector-Law Admissible iff:
- **Axiom A1 (Spatial Separability):** $\Omega$ spans two linearly independent axes with $\operatorname{diam}_x(\Omega) \ge \delta_D > 0$, $\operatorname{diam}_y(\Omega) \ge \delta_D > 0$, and for discrete lattices $|\Omega| \ge 4$ (minimum **$2 \times 2$ addressable dots/pixels**).
  - *Degenerate Viewport Boundary Contract:* A $0 \times 0$ headless/minimized viewport is a mandatory safe no-op returning an empty command frame with zero division by zero; a $1 \times 1$ single-bit indicator is information-theoretically incapable of preserving 2D layout topology or occlusion order and preserves strictly the semantic DOM/ARIA state graph. Optical fidelity is bounded monotonically by display capacity $|\Omega|$; alphanumeric textual legibility enforces the stricter $5 \times 7$ Nyquist bound of Section 5.3.
- **Axiom A2 (State Contrast):** $|\Gamma| \ge 2$ with at least two physically distinguishable states $s_0, s_1 \in \Gamma$ satisfying $L(s_1) > L(s_0)$ (optical contrast ratio $\frac{L(s_1)+0.05}{L(s_0)+0.05} > 1$ or tactile pin elevation $h(s_1) > h(s_0)$).
- **Axiom A3 (Finite Temporal Realizability):** Any finite polyline of arc length $\ell < \infty$ or lattice update of $|\Omega| < \infty$ sites completes in finite time $T_{\text{frame}} < \infty$.
- **Axiom A4 (Deterministic Spatial Addressability):** There exists a total, computable, deterministic viewport map $\mathcal{V}_D: [-1, 1]^2 \to \Omega$ with spatial quantization error $\le \frac{1}{2}\delta_D$ per axis (Euclidean $\le \rho_D$).

---

### 1.3 VectorUX Equation Graph & Computability Theorem

A VectorUX scene is a tuple $\mathcal{S} = (\mathcal{G}_{\text{DOM}}, \mathcal{G}_{\text{EQ}}, \mathcal{T}_{N}, \mathcal{T}_{3\text{D}}, \mathcal{P}_{\text{arith}})$, where $\mathcal{G}_{\text{DOM}}$ conforms to the 138-spec 2026 WHATWG HTML Living Standard, $\mathcal{T}_N$ and $\mathcal{T}_{3\text{D}}$ are the Two-Tier BSP trees (Section 6), $\mathcal{P}_{\text{arith}}$ is the class-appropriate arithmetic kernel (Section 4.4), and $\mathcal{G}_{\text{EQ}} = (V, E, \mathcal{E})$ is a finite **VectorUX Equation Graph** (DAG):
- Each node $v \in V$ ($|V| < \infty$) carries an affine transform $T_v \in \operatorname{Aff}(3)$ ($\kappa_2(T_v) < \infty$), a convex bounding volume $B_v \subset \mathbb{R}^3$, semantic descriptor $\sigma_v$, and optical descriptor $\mu_v \in \mathcal{C}_{\text{OKLCH}} \times [0, 1]^m$.
- Every equation $e_v \in \mathcal{E}$ belongs strictly to VUX-EQ (Section 4): either (i) a $C^2$-piecewise parametric curve $\gamma_v: [0, 1] \to \mathbb{R}^3$ with $\sup_t \|\gamma_v''(t)\|_2 < \infty$, or (ii) a Lipschitz-continuous Signed Distance Field $f_v: \mathbb{R}^3 \to \mathbb{R}$ ($|\nabla f_v| \le L_v < \infty$ a.e.) with compact zero-level set $\partial \mathcal{S}_v = f_v^{-1}(0) \subset B_v$.
- **Mandatory API Finite-Input Sanitization Contract:** Every VUX-EQ, VUX-FONT, VUX-BSP, and kinematics entry point enforces strict input validation at the API boundary: any `NaN` or `±Inf` coordinate, control point, weight, or transform entry is rejected with deterministic error code `VUX_ERR_NONFINITE_INPUT` (never propagated silently into rendering or arithmetic loops); IEEE-754 subnormals $|x| < 10^{-300}$ are flushed cleanly where denominator guards apply.

#### Theorem 1.1 (Vector Law Computability & Bounded Chordal Projection Theorem)
*Let $D = (\Omega, \Phi, \Gamma, \kappa)$ satisfy Axioms A1–A4 with spatial quantum $\delta_D > 0$, and let $\Pi: \mathbb{R}^3 \cap \{z \ge z_{\text{near}}\} \to [-1, 1]^2 \times \mathbb{R}$ be an orthographic or perspective projection with $z_{\text{near}} > 0$ and finite focal lengths $f_x, f_y > 0$. Let $\mathcal{G}_{\text{EQ}} = (V, E, \mathcal{E})$ be any finite Equation Graph whose primitives are clipped and subdivided in view space until **every** parametric control point satisfies $z_i \ge z_{\text{near}} > 0$ (and rational weights $w_i \ge w_{\min} > 0$), operating under an arithmetic profile with evaluation rounding error $\epsilon_{\text{arith}} < \frac{1}{2}\delta_D$. Then there exists a deterministic, terminating projection operator $\Phi_c(\mathcal{S}, \Pi)$ such that:*

1. *Every projected parametric curve $\tilde{\gamma}_v = (\Pi_{xy} \circ \gamma_v): [0, 1] \to \Omega_{\text{phys}}$ is approximated by a finite polyline $\hat{\gamma}_v$ of $N_v < \infty$ segments with total Hausdorff chordal error strictly bounded by $\epsilon_{\text{total}}(\tilde{\gamma}_v, \hat{\gamma}_v) \le \frac{1}{2}\delta_D$ (subject on fixed-stack Class 0/1A hardware to the control-hull bound $\|\Delta^2\mathbf{P}\|_2 \le \frac{4}{3}\cdot 4^{D_{\max}}\epsilon_{\text{geom}}$ of Section 4.2, or unlimited via host chunking on Class 1B/2/3).*
2. *Every projected implicit SDF primitive $f_v$ localizes its boundary $\partial \mathcal{S}_v$ on $\Omega_{\text{lat}}$ to within $\le \frac{1}{2}\delta_D$ per axis: via exact adjacent-site sign detection for $b_L = 1$, or via **screen-space gradient-normalized analytical coverage** for $b_L > 1$:*
   $$\alpha(\mathbf{q}) = \operatorname{clamp}\!\left(\frac{1}{2} - \frac{f_v(\mathbf{q})}{\max\!\big(\delta_D \|\nabla_{\text{screen}} f_v(\mathbf{q})\|_2,\; \varepsilon_{\text{grad}}\big)},\; 0,\; 1\right), \qquad \varepsilon_{\text{grad}} = 10^{-12}$$
   *(ensuring exact $1.0\text{ px}$ anti-aliasing transition width independent of Lipschitz constant $L_v$ or $75^\circ$ perspective foreshortening).*
3. *Global 3D visibility is resolved deterministically with **$0\text{ bytes}$ of Z-buffer memory** via Tier 2 Render BSP traversal $\mathcal{T}_{3\text{D}}$ (Theorem 4.4) in $\Theta(|\mathcal{T}_{3\text{D}}|)$ node visits and bounded stack depth $h_{\text{render}} \le 64$.*

**Proof Outline:**
1. *Positive-Weight Frustum Compactness:* For a 3D cubic Bézier in view space, requiring $\min_t z(t) \ge z_{\text{near}}$ alone does **not** guarantee positive control weights (counterexample: $z_{\text{ctrl}} = [1.0, -0.5, 1.0, 1.0]$ has $\min_t z(t) = 1/3 \ge 0.25$ yet negative homogeneous weight $w_1 = -0.5$). Applying view-space De Casteljau midpoint subdivision until $\min_i z_i \ge z_{\text{near}}$ terminates in finite depth (by convergence of the control polygon to the curve) and yields strictly positive rational weights $w_i = z_i \ge z_{\text{near}} > 0$ on every sub-segment, ensuring strong convex-hull containment and bounded Jacobian/Hessian norms $\|J_{\Pi_{xy}}\|_2 \le C_1, \|H_{\Pi_{xy}}\|_2 \le C_2$. By the chain rule, $\tilde{\gamma}_v''(t) = J_{\Pi_{xy}}\gamma_v''(t) + H_{\Pi_{xy}}[\gamma_v'(t), \gamma_v'(t)]$, so $M_v^{\text{proj}} = \sup_{t\in[0,1]} \|\tilde{\gamma}_v''(t)\|_2 < \infty$ holds even at geometric cusps ($\gamma_v'(t) = \mathbf{0}$).
2. *Peano/Rolle Chordal Bound:* Partitioning $[0, 1]$ into $N$ subintervals of length $h = 1/N$ and applying Rolle's Theorem twice along unit error direction $\mathbf{u} = \mathbf{e}(t)/\|\mathbf{e}(t)\|_2$ gives $\|\mathbf{e}(t)\|_2 \le \frac{h^2}{8}M_v^{\text{proj}} = \frac{M_v^{\text{proj}}}{8 N^2}$. Setting $\epsilon_{\text{geom}} = \frac{1}{2}\delta_D - \epsilon_{\text{arith}} > 0$ and $N_v = \max(1, \lceil\sqrt{M_v^{\text{proj}} / (8\epsilon_{\text{geom}})}\rceil)$ gives $\epsilon_{\text{total}} \le \epsilon_{\text{geom}} + \epsilon_{\text{arith}} = \frac{1}{2}\delta_D$.
3. *Gradient-Normalized SDF Localization & Sub-Pixel Guard:* Dividing $f_v(\mathbf{q})$ by $\delta_D \|\nabla_{\text{screen}} f_v(\mathbf{q})\|_2$ converts arbitrary SDF units (including non-unit Lipschitz fields $L_v \neq 1$ and 3D perspective foreshortening $1/\cos\theta$) into exact signed screen-pixel distance; by Taylor expansion near $\partial\mathcal{S}_v$, $\alpha(\mathbf{q})$ transitions smoothly from $1$ to $0$ over exact width $\delta_D$. For sub-pixel primitives ($\operatorname{diam} < \delta_D$): on $b_L > 1$ apply energy-conserving coverage clamping (rendered width $\leftarrow \delta_D$, opacity $\alpha \leftarrow \operatorname{diam}/\delta_D$); on $b_L = 1$ apply deterministic sub-pixel cull threshold $\tau_{\text{cull}} \triangleq 0.5\,\delta_D$ (or minimum 1-px kernel for UI borders/strokes).
4. *Visibility & Termination:* Ordering convex polytope cells and slab-bounded curved SDFs via $\mathcal{T}_{3\text{D}}$ (Section 6.6) completes in finite time by Axioms A3–A4 with zero Z-buffer memory. $\blacksquare$

---

### 1.4 Canonical Two-Tier Dual-Duty BSP Overview

VectorUX deploys Binary Space Partitioning across **two strictly separated, mathematically sound tiers** (eliminating the geometric fallacy of directly painter-sorting $N$-D oblique projections):

- **Canonical Oriented Plane Convention (Unified Across Both Tiers):**
  $$H_v = \{\mathbf{p} : \mathbf{n}_v^\top \mathbf{p} - d_v = 0\}, \qquad \|\mathbf{n}_v\|_2 = 1, \qquad s_v(\mathbf{p}) \triangleq \mathbf{n}_v^\top \mathbf{p} - d_v$$
- **Tier 1 — Data BSP ($\mathcal{T}_N$ in $\mathbb{R}^N$):** Hierarchical Axis-Aligned / Sparse-$k$ / Oblique-PCA space partitioning over $M$ records in $\mathbb{R}^N$, pruned via exact closed-loop **BFOS Lagrangian Dynamic Programming** using the direct cost test $J_{\text{leaf}}(v) \le J_{\text{split}}(v)$ (Section 6.2). Supports lossless local residual decoding and $O(h)$ machine-readable point/range queries directly on the compressed tree without decompressing unvisited subtrees, with depth bounded by $h(\mathcal{T}_N^*) \le \min(K - 1, \lfloor \log_{1/(1-\alpha)} M \rfloor)$ ($O(\log K)$ on balanced pruned trees).
- **Tier 2 — 3D Render BSP ($\mathcal{T}_{3\text{D}}$ in $\mathbb{R}^3$):** Doom-style Z-buffer-free visibility tree (Fuchs, Kedem & Naylor, 1980) with iterative bounded-stack traversal ($h_{\text{render}} \le 64$), explicit coplanar emission when $s_v(\mathbf{e}) = 0$, two-level static-backdrop + dynamic-object per-frame insertion for 60 FPS animation, and non-capped convex bounding slab/portal cells for curved 3D SDFs (Section 6.6). For native 3D UI scenes ($N = 3$), $\mathcal{T}_{3\text{D}}$ operates directly; for $N > 3$ datasets projected via Stiefel frame $\mathbf{U}_3$, $\mathcal{T}_{3\text{D}}$ partitions the $K$ projected 3D leaf superquadrics/polytopes independently in $O(K\log K)$ time.

---

## 2. Canonical Display Hardware Taxonomy (Class 0 – Class 3)

VectorUX defines **one canonical 5-class display hardware taxonomy** governing all projection operators $\Phi_c$, arithmetic profiles, memory budgets, and Phase 5 verification gates.

### 2.1 Quantitative Hardware Constraint Matrix

| Attribute | **Class 0 (`braille_tty`)** | **Class 1A (`mono_1bit`)** | **Class 1B (`rgb_raster`)** | **Class 2 (`svg_path`, `plotter_hpgl`, `canvas2d_js`)** | **Class 3 (`webgl2_sdf`)** |
|---|---|---|---|---|---|
| **Representative Hardware** | VT100/xterm/Kitty TTY ($80{\times}24$–$240{\times}80$), Unicode Braille (`U+2800`–`U+28FF`), Refreshable Braille, HD44780 LCD | FPU-less MCUs: ARM Cortex-M0/M0+ (ARMv6-M, no `SMULL`/`SDIV`), Cortex-M3/M4, RV32IM(C); SSD1306 ($128{\times}64$ 1-bit = $1\text{ KB}$ VRAM), Sharp MemLCD ($400{\times}240$ = $12\text{ KB}$), E-Ink ($800{\times}480$ 1–4 bit) | Headless CI Golden Oracle, SBC `/dev/fb0` / KMS dumb buffer, CPU-only WASM, Server-side verifier | SVG 2.0, HPGL/HPGL-2 pen plotters ($0.025\text{ mm} = 1016\text{ DPI}$), AxiDraw/G-code, ILDA laser galvos, DAC XY scopes ($12\text{-bit}$), Canvas2D JS | WebGL2 (GLSL 300 es) / WebGPU / Vulkan / Metal / DX12 discrete & mobile GPUs, XR HMDs ($90$–$120\text{ Hz}$) |
| **Memory Budget (SRAM vs. Flash)** | $4\text{ KB}$–$64\text{ KB}$ working buffer; monochrome $80{\times}24$ Braille $= 5,784\text{ B} \le 8\text{ KB}$ UTF-8 | Strict `no_std`, zero heap. **SRAM working set:** $\le 16\text{ KB}$ ($128{\times}64$ OLED: $1\text{ KB}$ VRAM + $512\text{ B}$ BSP stack + bounded local scene $n \le 64$ / visible table window $R_{\text{vis}} \le 8$). **Flash/ROM:** $\le 64\text{ KB}$ immutable glyph & static IR tables. | $64\text{ MB}$–$64\text{ GB}$ host RAM | $4\text{ KB}$ plotter FIFO to host RAM | $512\text{ MB}$–$24\text{ GB+}$ VRAM |
| **Canonical Arithmetic Kernel** | Integer-only Q16.16 on clipped $\mathcal{D}_Q = [-128, +128]$ + `i64` Q32.32 widened intermediates | **100% Integer-only Q16.16** on clipped $\mathcal{D}_Q = [-128, +128]$ (**ZERO floats**); `i64` Q32.32 setup + 16/32-bit integer DDA inner loop | **IEEE-754 `f64`** with CPU `f64` camera-relative rebasing (+ Q16.16 bit-parity test mode) | **IEEE-754 `f64`** on host CPU (optional Q16.16 MCU step-gen) | **CPU `f64` camera-relative rebasing $\to$ GPU `f32`** (eliminates $1000\times$ FP32 world jitter!) |
| **Curve & SDF Evaluation Mode** | Q32.32 De Casteljau polyline + integer $2W \times 4H$ sub-dot winding / DDA | **Polyline De Casteljau + 8-connected DDA / scanline active-edge ONLY** (**NO** per-pixel Cardano/Viète or Slug root finding!) | Analytical `f64` SDF + exact Cardano/Viète quadratic Bézier SDF + 3D perspective shading | Continuous analytical curves (`M/L/Q/C/Z`, `PU/PD/PA`) + BSP hidden-line clip | WebGL2 GLSL 300 es Lengyel/Slug banded ray-winding + analytical 3D SDF sphere tracing |
| **Color / Luminance Space** | Monochrome Braille default; ANSI 4/8/24-bit SGR **explicitly gated & run-length budgeted** | 1-bit monochrome or 2-bit/4-bit grayscale via exact multi-level $4\times 4$ Bayer dithering | Canonical **OKLCH** $\to$ linear sRGB $\to$ RGBA8 | Canonical **OKLCH** $\to$ SVG paint servers / $k$ physical pens / continuous RGB laser | Canonical **OKLCH** $\to$ linear sRGB / HDR ($8$–$16\text{ bpc}$) |
| **Hardware Z-Buffer Status** | **0 bytes** (absent; BSP BTF order) | **0 bytes** (RAM-prohibitive; BSP BTF order) | **0 bytes** (eliminated by BSP exact AA Porter-Duff compositing) | **0 bytes** (physically impossible; BSP FTB hidden-line clipping) | **Superseded by BSP** for artifact-free OIT & zero Z-fighting |
| **High-Zoom Envelope ($z \in [0.25, 1000]$, $75^\circ$ tilt)** | Not targeted (clipped local viewport $z \in [0.5, 4]$) | Not targeted (clipped local viewport $z \in [0.5, 8]$) | **Full H5 Support** (IEEE-754 `f64` rebasing) | **Full H5 Support** (IEEE-754 `f64` analytical export) | **Full H5 Support** (CPU `f64` $\to$ GPU `f32` camera-relative rebasing) |

---

### 2.2 First-Principles Proofs of Z-Buffer Non-Viability

1. **Class 1A SRAM Feasibility Proof:** On a $400 \times 240$ 1-bit Sharp Memory LCD driven by a Cortex-M0+ MCU with $32\text{ KB}$ total SRAM, the packed 1-bit display framebuffer consumes $\frac{400 \times 240}{8} = 12,000\text{ B}$ ($11.7\text{ KB}$). A standard 16-bit Z-buffer demands $400 \times 240 \times 2 = 192,000\text{ B}$ ($187.5\text{ KB}$)—exceeding total device SRAM by **$6\times$**. On a $128 \times 64$ SSD1306 ($1\text{ KB}$ VRAM), a 16-bit Z-buffer requires $16\text{ KB}$ ($8\times$ the SRAM of $2\text{ KB}$ MCUs). Tier 2 Render BSP traversal requires **$0\text{ bytes}$ of depth buffer** and $\le 512\text{ B}$ of iterative traversal stack ($h_{\text{render}} \le 64$).
2. **Class 2 Physical Irreversibility Proof:** Ink deposition on paper (HPGL pen plotters) is non-idempotent and irreversible; phosphor excitation on an analog XY CRT oscilloscope is additive. Painting an occluded line first and attempting to "overpaint" it with foreground fill fails physically. Therefore, **front-to-back BSP analytical hidden-line clipping** prior to path emission is a necessary mathematical condition for Class 2 correctness.

---

### 2.3 Formal Projection Operators $\Phi_c : \mathcal{S} \to \mathcal{O}_c$

- **$\Phi_0$ (Class 0 — `braille_tty`):** Traverses $\mathcal{T}_{3\text{D}}$ back-to-front. Evaluates De Casteljau polylines and integer winding on a $2W \times 4H$ sub-cell grid, packing each $2 \times 4$ block into an 8-bit Braille offset $b \in [0, 255] \mapsto \text{U+2800} + b$ (ISO/IEC 10646 bit layout: dots 1–3 left column, dots 4–6 right column, dot 7 bottom-left, dot 8 bottom-right). Default monochrome $80 \times 24$ full frame $= 1,920 \times 3 + 24 = \mathbf{5,784\text{ B}} \le 8\text{ KB}$ UTF-8.
  - *ANSI Color Payload Governance:* Enabling unrun-length 24-bit fg+bg ANSI SGR on every cell of $80 \times 24$ reaches $78,720\text{ B}$ ($9.61\times$ above $8\text{ KB}$). Therefore, ANSI color on Class 0 is **explicitly opt-in, run-length delta-encoded, and byte-budgeted**: when operating under the $8\text{ KB}$ PTY frame cap, the emitter suppresses redundant SGR sequences across horizontal spans and degrades automatically from 24-bit SGR $\to$ 8-bit xterm-256 $\to$ 4-bit SGR $\to$ monochrome whenever estimated frame bytes exceed $8,192\text{ B}$.
- **$\Phi_{1\text{A}}$ (Class 1A — `mono_1bit`):** Pure integer Q16.16 (`no_std`, zero heap, zero floats). Traverses $\mathcal{T}_{3\text{D}}$ iteratively back-to-front. All Bézier curves are flattened via `i64` Q32.32 De Casteljau midpoint shifts (`>> 1`, zero multiplies) and rasterized via **8-connected Bresenham/DDA strokes and integer active-edge scanline winding spans ONLY**—strictly prohibiting per-pixel Cardano/Viète or Slug root-finding (which would exceed ARMv6-M Cortex-M0+ cycle budgets lacking hardware `SMULL`/`SDIV`).
  - *Exact Multi-Level Bayer Ordered Dithering ($b_L \in \{1, 2, 4\}$):* Given quantized luminance $L \in [0, 65535]$, max output level $L_{\max} = 2^{b_L} - 1$, and $4 \times 4$ Bayer rank $r(x,y) \in \{0,\dots,15\}$: if $L = 0$ output $0$; if $L = 65535$ output $L_{\max}$; otherwise set $u = L \cdot L_{\max}$, $q = \lfloor u / 65535 \rfloor$, $\text{rem} = u \bmod 65535$, threshold $T(x,y) = \lfloor (2r(x,y) + 1) \cdot 65535 / 32 \rfloor \in [2047, 63487]$, and output $\min(L_{\max}, q + \mathbb{I}[\text{rem} > T(x,y)])$. Guarantees exact black ($0 \mapsto 0$), exact white ($65535 \mapsto L_{\max}$), and exact $2^{b_L}$ levels across all $b_L \ge 1$.
- **$\Phi_{1\text{B}}$ (Class 1B — `rgb_raster`):** Host CPU IEEE-754 `f64` software RGBA8 renderer with camera-relative rebasing. Evaluates exact analytical SDFs, origin-shifted quadratic Bézier distance + strict half-open winding, and screen-space gradient-normalized AA (Theorem 1.1), compositing strictly back-to-front via exact Porter-Duff `source-over` with zero Z-buffer. Serves as the deterministic headless CI golden oracle.
- **$\Phi_2$ (Class 2 — `svg_path` / `plotter_hpgl` / `canvas2d_js`):** Traverses $\mathcal{T}_{3\text{D}}$ front-to-back (for irreversible plotters/scopes) or back-to-front (for painter-order SVG/Canvas2D), maintaining a 2D projected occluder clipper in `f64`. Planar polygonal/Bézier occluders clip background curves analytically; silhouettes of curved 3D implicit SDFs (which have no closed-form rational algebraic clipping solution in general) are extracted via chord-bounded silhouette polylines/splines with error strictly $\le \frac{1}{2}\delta_D$ prior to Boolean interval clipping, guaranteeing zero overlapping occluded strokes within device quantum $\delta_D$.
- **$\Phi_3$ (Class 3 — `webgl2_sdf`):** Uploads compact equation buffers and linearized BSP schedules to WebGL2 (GLSL 300 es) / WebGPU uniform/storage buffers. Prior to upload, the CPU executes **camera-relative local-origin rebasing in `f64` (`p_rel_f32 = f32(p_world_f64 - cam_pos_f64)`)**, keeping shader NDC/view coordinates near zero so FP32 ULP precision remains $\le 2.3 \times 10^{-4}\text{ px}$ at $1920 \times 1080$ even under $z = 1000\times$ magnification and $75^\circ$ tilt. Fragment shaders execute Lengyel/Slug public-domain banded quadratic Bézier ray-winding (closed outlines) and analytical 3D SDF sphere-tracing/analytic intersection ordered via $\mathcal{T}_{3\text{D}}$ for artifact-free OIT.

---

## 3. State-of-the-Art (SOTA) Comparative Audit

> **Anti-Hallucination Provenance Boundary:** Tables 3.1–3.3 record strictly verified published architectural properties from primary literature. Zero unmeasured VectorUX throughput, FPS, RAM, or compression ratios are asserted; all quantitative performance claims are isolated as falsifiable hypotheses (**H1–H6**) in Section 9.

### 3.1 Vector & Text Rendering SOTA

| Technology / Primary Reference | Core Mathematical Mechanism | Zero Raster Assets / Atlases? | Resolution Independent ($1000\times$ Zoom & $75^\circ$ Tilt)? | Native 3D Volumetric SDF UI? | Hardware Class Reach | Structural Limitations Relative to VectorUX |
|---|---|---|---|---|---|---|
| **FreeType Bitmap / Glyph Atlas** | CPU hinting + scanline rasterization into fixed-ppem alpha textures | **No** (`.ttf`/`.otf` + raster atlases) | **No** (blur or $O(z^2)$ atlas re-baking) | **No** | Class 1B, Class 3 (textured quad) | Pixelates under 3D perspective/zoom; OS/font-file dependent. |
| **MSDF** (Chlumský, 2015) | Edge-colored 3-channel RGB distance texture; $\text{median}(r, g, b)$ corner reconstruction | **No** (pre-baked RGB bitmap texture atlas) | Partial (bounded by atlas texel Nyquist frequency) | **No** (2D plane texture) | Class 3 (GPU bilinear sampling) | Still a pre-baked raster texture; artifacts on thin/self-intersecting contours; excludes Class 0/1A/2. |
| **Loop-Blinn** (Loop & Blinn, 2005) | Implicitization inside control-hull triangles: $u^2 - v \le 0$ (quadratic), $k^3 - lm \le 0$ (**integral** cubics; rational cubics require $k^3 - lmn \le 0$ with curve-class sign flips) + `fwidth` AA | Partial (analytical curves, requires CPU triangulation) | **Yes** (analytic per fragment) | **No** (planar 2D curves on meshes) | Class 3 (GPU fragment shaders) | Requires constrained CPU triangulation + inflection/double-point subdivision; no Class 0–2 support. |
| **Slug** (Lengyel, 2017; US Patent `10,373,352` dedicated to public domain March 17, 2026 via USPTO Form SB/43; MIT shaders) | Direct GPU fragment-shader exact quadratic Bézier ray-winding across spatial bands with dynamic dilation | **Yes** (curve control points in GPU buffers, zero bitmap/SDF atlases) | **Yes** (exact analytic coverage under extreme perspective) | **No** (planar outlines on quads) | Class 3 (GPU fragment shaders) | GPU FP32 pipeline only; no Class 0/1A/2 support, no 3D volumetric SDF solids, no HTML semantics. *(Adopted cleanly in VectorUX Class 3 Mode 2 typography.)* |
| **Pathfinder 3** (Walton, Rust) | Hybrid CPU/GPU $16\times 16$ spatial tiling, opaque-tile culling, intermediate alpha mask textures | **No** (intermediate alpha mask buffers; curve flattening) | Partial (re-tiled per scale) | **No** (2D planar vector) | Class 3 (GL3+/WebGL2/Metal) | 2D-only painter relying on intermediate tile masks; no Class 0/1A/2 support. |
| **Vello / Sparse Strips** (Linebender / Levien, Rust/`wgpu`) | Multi-pass WGSL compute pipeline (scene encode $\to$ flattening $\to$ $16\times 16$ binning $\to$ coarse/fine rasterization) + CPU/Hybrid Sparse Strips | **No** (rasterizes into pixel framebuffer via flattened spans) | Partial (re-evaluated per frame scale) | **No** (2D planar vector) | Class 3 (WebGPU/Vulkan/Metal/DX12), Class 1B (CPU SIMD) | 2D compute rasterizer; no 3D BSP occlusion, no 3D volumetric SDF UI, no Class 0/1A MCU or Class 2 plotter support. |
| **SVG 2.0 / Skia Graphite** (Google/Chromium) | Multi-threaded GPU path tessellation & compute path expansion targeting Vulkan/Metal/D3D12/WebGPU | **No** (triangle tessellation + OS/FreeType text atlases) | Partial (re-tessellates on scale change) | **No** (2D vector + flat 3D compositor quads) | Class 1B, Class 3 | Split HTML/SVG/MathML pipelines; raster text atlases; no Class 0/1A/2 reach. |

### 3.2 3D UI Frameworks SOTA

| Framework / Ecosystem | Architecture | 100% Unrasterized Equation Purity? | Full 2026 HTML Parity (138 Specs)? | Class 0–3 Hardware Portability? | Exact Architectural Gap |
|---|---|---|---|---|---|
| **HTML/CSS 3D Transforms** (`matrix3d`, `preserve-3d`) | Browser engine rasterizes DOM subtrees into 2D GPU textures and warps quads in 3D | **No** (raster compositor tiles + OS fonts + OS widgets) | **Yes** (2D reference standard, broken in 3D) | **No** (browser compositor only) | Text/borders blur under 3D zoom; `<select>`/`<input>` popups escape to 2D OS chrome; zero 3D volumetric depth. |
| **WebXR DOM Overlays** (W3C Immersive Web WG) | Single flat 2D screen/head-locked HTML overlay composited over WebGL | **No** (rasterized 2D DOM) | Partial (2D overlay; restricted cross-origin `<iframe>`) | **No** (WebXR Class 3 only) | No arbitrary 3D surface placement; zero depth occlusion by 3D geometry; input duplication (`beforexrselect`). |
| **Three.js / Babylon.js UI** (`three-mesh-ui`, `troika-3d-text`, `@react-three/uikit`, `AdvancedDynamicTexture`) | 2D Canvas textures mapped to 3D quads or MSDF glyph atlases + triangulated rounded rects | **No** (dynamic bitmaps or MSDF atlases) | **No** ($<10\%$ of HTML elements) | **No** (WebGL/WebGPU Class 3 only) | Violates zero-raster invariant; lacks 138-spec HTML parity; requires GPU + Z-buffer. |
| **Dear ImGui** | Immediate-mode CPU triangle vertex buffer + `ImFontAtlas` bitmap font texture | **No** (bitmap font atlas) | **No** (immediate-mode tool widgets) | **No** (2D raster viewport) | Screen-space 2D triangles; bitmap fonts; no declarative HTML/ARIA semantics; no Class 0/1A/2 outputs. |
| **Rive (PLS Renderer) / Lottie** | Lottie: JSON keyframes over Skia/Canvas2D. Rive: single-pass GPU Pixel Local Storage analytic winding | Rive: **High** (analytic GPU winding); Lottie: **No** | **No** (motion graphics runtime, not HTML) | **No** (Rive requires GPU PLS/compute; Class 3) | Strictly 2D animation/HUD; no 3D volumetric SDF/BSP engine, no HTML 138-spec parity, no Class 0/1A/2 reach. |

**Three-Way Structural Gap Synthesis:** No existing production or research stack simultaneously satisfies: (1) **100% Unrasterized Equation Purity** (zero pixel textures, zero bitmap/MSDF atlases, zero OS widgets); (2) **Universal Display Law Portability (Class 0–3)** with zero Z-buffer and deterministic arithmetic parity; and (3) **100% WHATWG 2026 HTML Living Standard Parity** across all 138 element/control specs.

### 3.3 Multi-Dimensional Data Compression & Spatial Visualization SOTA

| Method / Literature Reference | Compression Mechanism | Machine Queryability Without Full Decompression? | Deterministic Exact / $\varepsilon$-Bounded Reconstruction? | Native 3D Human-Visual & Z-Buffer-Free Visibility? | Architectural Trade-Off |
|---|---|---|---|---|---|
| **Raw JSON / CSV** | Uncompressed UTF-8 text | **No** ($O(M)$ full scan without external index) | **Yes** (exact) | **No** | High byte bloat; zero spatial structure. |
| **Columnar Binary (Parquet / Arrow)** | Dictionary/RLE/delta + row-group min/max zone maps | Partial (1D column pruning, not multi-D spatial) | **Yes** (exact) | **No** | Strong tabular analytics; zero 3D geometry or BSP visibility. |
| **General Entropy Codecs** (DEFLATE RFC 1951, gzip RFC 1952, Brotli RFC 7932, LZ4, Zstd) | LZ77 sliding window + Huffman / ANS entropy coding on 1D byte streams | **No** (sequential stream/block decompression required) | **Yes** (lossless) | **No** | Destroys multi-D geometric locality; opaque binary until decompressed. |
| **PCA** (Pearson, 1901; Hotelling, 1933) | Orthogonal linear projection onto top-$k$ covariance eigenvectors | **No** (flat transformed matrix) | Linear subspace only | 3D point cloud only (no convex cell hierarchy) | Deterministic and fast, but no adaptive spatial index or rate-distortion tree. |
| **t-SNE** (van der Maaten & Hinton, 2008) / **UMAP** (McInnes et al., 2018) | Non-linear neighborhood probability / fuzzy simplicial set optimization | **No** (non-invertible embedding) | **No** (non-invertible, stochastic SGD) | 2D/3D scatter only | Visual cluster discovery only; destroys exact $N$-D querying and cross-device determinism. |
| **KD-Trees** (Bentley, 1975) | Axis-aligned hyperplane binary tree | **Yes** ($O(\log M)$ balanced lookup) | **Yes** (exact leaf storage) | Axis-aligned 3D cells only | Splits restricted to coordinate axes ($w = \mathbf{e}_j$); poor fit on correlated rotated manifolds. |
| **R-Trees** (Guttman, 1984) | Overlapping hierarchical Minimum Bounding Rectangles (MBRs) | **Yes** (spatial range queries) | **Yes** | **No** (overlapping MBRs prohibit acyclic painter's order!) | Overlap violates Z-buffer-free visibility invariant. |
| **TSVQ + BFOS Optimal Pruning** (Linde, Buzo & Gray, 1980; Breiman et al., 1984; Chou, Lookabaugh & Gray, 1989) | Variable-rate Tree-Structured Vector Quantization pruned on $D(\mathcal{T}) + \lambda R(\mathcal{T})$ | **Yes** ($O(h)$ codeword traversal) | Rate-distortion optimal ($\varepsilon$-bounded; exact with leaf residuals) | Not coupled to 3D visibility rendering in classical signal coding | Direct mathematical foundation for VectorUX Tier 1 Data BSP $\mathcal{T}_N$. |
| **VectorUX Two-Tier BSP Codec** *(Proposed)* | Tier 1 Oblique/Sparse/Axis BSP $\mathcal{T}_N$ + closed-loop BFOS + local residuals; Tier 2 3D Render BSP $\mathcal{T}_{3\text{D}}$ over Stiefel-projected leaf superquadrics | **Yes** ($O(h)$ point & bounded-subspace range queries directly on compressed tree) | **Yes** (lossless via leaf residuals; $\varepsilon$-bounded via $\lambda$-pruning; honest Shannon floor on noise) | **Yes** (disjoint 3D convex cells in $\mathcal{T}_{3\text{D}}$ directly traversable without Z-buffer) | *Quantitative performance strictly subject to falsification under stratified **Hypothesis H4**.* |

### 3.4 Published Properties vs. Phase 5 Empirical Measurement Boundary

- **Established Analytical / Published Facts:** Hardware VRAM/ALU specifications; Paterson & Yao (1990) $\Theta(n^2)$ 3D BSP worst-case bound; Fuchs, Kedem & Naylor (1980) exact painter's order; Chou, Lookabaugh & Gray (1989) BFOS optimality; Shannon (1959) R-D lower bounds; Lengyel (2017) Slug & March 17, 2026 USPTO SB/43 public-domain dedication; Chlumský (2015) MSDF median; Loop & Blinn (2005) implicitization; Edelman, Arias & Smith (1998) Stiefel geodesics; Ottosson (2020) OKLab matrices; all 14 mathematical remediation proofs verified in `verify_phase1_fixes.py`.
- **Explicitly Unproven / Deferred to Phase 5 Empirical Harnesses:** Actual compression ratios vs. JSON/gzip/brotli/lz4 across structured and adversarial corpora (**H4**); actual BSP split expansion $\rho$ on real 3D UI DOMs (**H3**); end-to-end 138-spec implementation conformance (**H2**); multi-scale contour Hausdorff error vs. re-rasterized DOM/MSDF/Slug (**H5**); actual Class 0–3 end-to-end frame latencies, cycle counts, and SRAM footprints (**H6**).

---

## 4. Dual-Representation Equation Kernel (VUX-EQ) & Deterministic Arithmetic Contracts

Every VUX-EQ primitive supports **both** parametric evaluation (Class 0/1A/2 polyline/stroke output) and exact/Lipschitz-bounded implicit SDF evaluation (Class 1B/2/3 analytical shading, hit-testing, CSG, and 3D raymarching).

### 4.1 Parametric Curves & Surfaces in $\mathbb{R}^3$

All curves are parameterized on $t \in [0, 1]$ unless stated otherwise.

1. **Line Segment:** $\mathbf{L}(t) = (1-t)\mathbf{P}_0 + t\mathbf{P}_1$, $\mathbf{L}'(t) = \mathbf{P}_1 - \mathbf{P}_0$, $\mathbf{L}''(t) = \mathbf{0}$. Degenerate guard: if $\|\mathbf{P}_1 - \mathbf{P}_0\|_2 \le \varepsilon_0$, emit 0D point $\mathbf{P}_0$.
2. **Quadratic Bézier:** $\mathbf{B}_2(t) = (1-t)^2\mathbf{P}_0 + 2(1-t)t\mathbf{P}_1 + t^2\mathbf{P}_2$, $\mathbf{B}_2''(t) \equiv 2(\mathbf{P}_0 - 2\mathbf{P}_1 + \mathbf{P}_2) = 2\Delta^2\mathbf{P}_0$.
3. **Cubic Bézier:** $\mathbf{B}_3(t) = (1-t)^3\mathbf{P}_0 + 3(1-t)^2 t\mathbf{P}_1 + 3(1-t)t^2\mathbf{P}_2 + t^3\mathbf{P}_3$, with exact second-derivative supremum attained at an endpoint:
   $$\sup_{t \in [0, 1]} \|\mathbf{B}_3''(t)\|_2 = 6 \max\big(\|\Delta^2\mathbf{P}_0\|_2,\; \|\Delta^2\mathbf{P}_1\|_2\big)$$
   where $\Delta^2\mathbf{P}_0 = \mathbf{P}_0 - 2\mathbf{P}_1 + \mathbf{P}_2$ and $\Delta^2\mathbf{P}_1 = \mathbf{P}_1 - 2\mathbf{P}_2 + \mathbf{P}_3$.
4. **Rational Conic & Clamped NURBS (Degree $p \ge 1$):**
   - *Rational Quadratic Conic:* $\mathbf{R}_2(t) = \frac{(1-t)^2 w_0 \mathbf{P}_0 + 2(1-t)t w_1 \mathbf{P}_1 + t^2 w_2 \mathbf{P}_2}{(1-t)^2 w_0 + 2(1-t)t w_1 + t^2 w_2}$ with $w_i \ge w_{\min} > 0$. Circular arcs of sweep $\theta > \frac{\pi}{2}$ MUST be subdivided into $\lceil 2\theta/\pi \rceil$ sub-arcs of sweep $\le \frac{\pi}{2}$ so $w_1 = \cos(\theta/2) \ge \frac{\sqrt{2}}{2}$. Conic invariant $\sigma = w_1^2/(w_0 w_2)$ classifies ellipses ($<1$), parabolas ($=1$), and hyperbolas ($>1$).
   - *Clamped NURBS:* Over non-decreasing clamped knot vector $U = (u_0, \dots, u_{n+p+1})$ satisfying the strict knot-multiplicity precondition $u_0 = \dots = u_p < u_{p+1} \le \dots \le u_n < u_{n+1} = \dots = u_{n+p+1}$ (every interior knot multiplicity $\le p$, ensuring $u_p < u_{n+1}$ and at least one non-empty knot span):
     $$\mathbf{C}(u) = \frac{\sum_{i=0}^{n} N_{i,p}(u)\, w_i \mathbf{P}_i}{\sum_{i=0}^{n} N_{i,p}(u)\, w_i}, \qquad u \in [u_p, u_{n+1}], \quad w_i \ge w_{\min} > 0$$
     with exact Cox-de Boor basis (**remediated $N_{i+1,k-1}(u)$ second factor**, verified partition of unity $\sum_{i=0}^{n} N_{i,p}(u) \equiv 1$ to $2.22 \times 10^{-16}$):
     $$N_{i,0}(u) = \begin{cases} 1 & \text{if } u_i \le u < u_{i+1}, \text{ or } (u = u_{n+1} \text{ and } u_i < u_{i+1} = u_{n+1}) \\ 0 & \text{otherwise} \end{cases}$$
     $$N_{i,k}(u) = \frac{u - u_i}{u_{i+k} - u_i} N_{i,k-1}(u) + \frac{u_{i+k+1} - u}{u_{i+k+1} - u_{i+1}} N_{i+1,k-1}(u), \qquad \frac{0}{0} \triangleq 0$$
5. **Superellipse & Superquadric (Barr, 1981):**
   - *3D-Embedded Superellipse Curve* in orthonormal frame $(\mathbf{c}, \mathbf{e}_1, \mathbf{e}_2)$ with semi-axes $a, b > 0$ and exponent $\varepsilon \in (0, \infty)$:
     $$\mathbf{S}_{2\text{D}}(\theta) = \mathbf{c} + a\,\operatorname{spow}(\cos\theta, \varepsilon)\mathbf{e}_1 + b\,\operatorname{spow}(\sin\theta, \varepsilon)\mathbf{e}_2, \qquad \theta \in [0, 2\pi]$$
     - *Bounded-Derivative Parameterization Guard (All $\varepsilon > 0$):* For non-convex star curves ($\varepsilon > 2$), angular parameterization $\theta \in [0, 2\pi]$ has $C^1$-bounded derivative $|\frac{d}{d\theta}\operatorname{spow}(\cos\theta, \varepsilon)| = \varepsilon|\cos\theta|^{\varepsilon-1}|\sin\theta| \le \varepsilon$ everywhere. For convex curves ($\varepsilon \in (0, 2]$, where angular derivatives diverge at $\cos\theta = 0$ for $\varepsilon < 1$), re-parameterize each symmetric half-octant over **$u \in [0, 2^{-\varepsilon/2}]$** with $x = a u, \; y = b(1 - u^{2/\varepsilon})^{\varepsilon/2}$ (swapping $x \leftrightarrow y$ on the complementary half-octant). On $[0, 2^{-\varepsilon/2}]$, $|dy/du| = \frac{b}{a} u^{\frac{2}{\varepsilon}-1}(1 - u^{2/\varepsilon})^{\frac{\varepsilon}{2}-1} \le \frac{b}{a}$ uniformly for **all** $\varepsilon \in (0, 2]$ (empirically verified: $\max |dy/du|/(b/a) = 1.000000$).
   - *Superellipsoid (Superquadric Surface — Class 1B/2/3 `f64`/`f32`; tessellated hull on Class 0/1A):* Semi-axes $a_1, a_2, a_3 > 0$, exponents $\varepsilon_1, \varepsilon_2 > 0$, $q_1 = 2/\varepsilon_1$, $q_2 = 2/\varepsilon_2$. No closed-form exact Euclidean SDF exists for general $(\varepsilon_1, \varepsilon_2) \neq (1, 1)$. VUX-EQ evaluates the regularized, **max-normalized**, degree-1 positively homogeneous implicit function $G_{\text{reg}}(\mathbf{p})$ with $\varepsilon_{\text{reg}} = 10^{-12}$:
     $$\tilde{u}_i = \sqrt{(p_i/a_i)^2 + \varepsilon_{\text{reg}}^2}, \quad r_{xy} = \max(\tilde{u}_x, \tilde{u}_y), \quad \tilde{s}_{xy} = r_{xy}\!\left[\left(\frac{\tilde{u}_x}{r_{xy}}\right)^{q_2} + \left(\frac{\tilde{u}_y}{r_{xy}}\right)^{q_2}\right]^{1/q_2}$$
     $$M = \max(\tilde{s}_{xy}, \tilde{u}_z), \quad \tilde{R} = M\!\left[\left(\frac{\tilde{s}_{xy}}{M}\right)^{q_1} + \left(\frac{\tilde{u}_z}{M}\right)^{q_1}\right]^{1/q_1}, \quad G_{\text{reg}}(\mathbf{p}) = \tilde{R} - 1$$
     Because every base ratio lies strictly in $(0, 1]$, overflow is impossible even at $\varepsilon_i = 0.2, \|\mathbf{p}\| = 10^{10}$. Its regularized gradient eliminates axis singularities ($0^{-0.67} = \text{Inf/NaN}$ on $p_x = p_y = 0$):
     $$\frac{\partial G_{\text{reg}}}{\partial p_x} = \frac{p_x}{a_1^2 \tilde{u}_x}\left(\frac{\tilde{u}_x}{\tilde{s}_{xy}}\right)^{q_2-1}\left(\frac{\tilde{s}_{xy}}{\tilde{R}}\right)^{q_1-1}, \quad \frac{\partial G_{\text{reg}}}{\partial p_y} = \frac{p_y}{a_2^2 \tilde{u}_y}\left(\frac{\tilde{u}_y}{\tilde{s}_{xy}}\right)^{q_2-1}\left(\frac{\tilde{s}_{xy}}{\tilde{R}}\right)^{q_1-1}, \quad \frac{\partial G_{\text{reg}}}{\partial p_z} = \frac{p_z}{a_3^2 \tilde{u}_z}\left(\frac{\tilde{u}_z}{\tilde{R}}\right)^{q_1-1}$$
     For the entire convex family $\varepsilon_1, \varepsilon_2 \in (0, 2]$ ($q_1, q_2 \ge 1$), $\tilde{R}(\mathbf{p})$ is globally convex, so $\tilde{f}_{\text{SQ}}(\mathbf{p}) = \frac{G_{\text{reg}}(\mathbf{p})}{\max(\|\nabla G_{\text{reg}}(\mathbf{p})\|_2, \varepsilon_n)} \le d_{\text{exact}}(\mathbf{p})$ outside the surface, guaranteeing zero-overshoot sphere tracing. (Non-convex star superquadrics $\varepsilon_i > 2$ require damped stepping inside $[-\mathbf{a}, \mathbf{a}]$.)
6. **Tapered Circular Helix:** $\mathbf{H}(t) = \mathbf{c} + r(t)(\cos(\omega t+\phi_0)\mathbf{u} + \sin(\omega t+\phi_0)\mathbf{v}) + (h_0 + pt)\mathbf{w}$ with $r(t) = r_0 + (r_1 - r_0)t \ge 0$ and exact bound $\sup_t \|\mathbf{H}''(t)\|_2 = \sqrt{(\max(r_0,r_1)\omega^2)^2 + (2|r_1-r_0|\omega)^2}$.
7. **Centripetal Catmull-Rom Spline ($\alpha = \frac{1}{2}$, Yuksel et al., 2011):** Given $(\mathbf{P}_0, \mathbf{P}_1, \mathbf{P}_2, \mathbf{P}_3)$, let $d_i = \|\mathbf{P}_i - \mathbf{P}_{i-1}\|_2^{1/2}$ ($i = 1, 2, 3$).
   - **Coincident-Point Guard (Zero `0/0 = NaN`):** First check if $d_2 \le \varepsilon_0$ ($\mathbf{P}_1 = \mathbf{P}_2$); if so, return constant degenerate cubic $(\mathbf{P}_1, \mathbf{P}_1, \mathbf{P}_1, \mathbf{P}_1)$ immediately. Otherwise ($d_2 > \varepsilon_0$), if $d_1 \le \varepsilon_0$ reflect $\mathbf{P}_0 \leftarrow 2\mathbf{P}_1 - \mathbf{P}_2$ (setting $d_1 = d_2 > \varepsilon_0$); if $d_3 \le \varepsilon_0$ reflect $\mathbf{P}_3 \leftarrow 2\mathbf{P}_2 - \mathbf{P}_1$ (setting $d_3 = d_2 > \varepsilon_0$). Both denominators $3 d_1(d_1+d_2)$ and $3 d_3(d_3+d_2)$ are strictly $\ge 6\varepsilon_0^2 > 0$, yielding exact cubic Bézier control points:
     $$\mathbf{Q}_0 = \mathbf{P}_1, \quad \mathbf{Q}_3 = \mathbf{P}_2, \quad \mathbf{Q}_1 = \frac{d_1^2\mathbf{P}_2 - d_2^2\mathbf{P}_0 + (2d_1^2+3d_1 d_2+d_2^2)\mathbf{P}_1}{3d_1(d_1+d_2)}, \quad \mathbf{Q}_2 = \frac{d_3^2\mathbf{P}_1 - d_2^2\mathbf{P}_3 + (2d_3^2+3d_3 d_2+d_2^2)\mathbf{P}_2}{3d_3(d_3+d_2)}$$

---

### 4.2 Exact Wang's Formula & De Casteljau Midpoint Subdivision

#### Theorem 2.1 (Exact Wang's Formula for Quadratic & Cubic Béziers)
For chordal tolerance $\epsilon > 0$, the exact uniform parameter segment counts guaranteeing $\sup_{t\in[0,1]} \|\mathbf{B}_n(t) - \hat{\mathbf{B}}_n(t)\|_2 \le \epsilon$ are:
$$N_2(\epsilon) = \max\!\left(1,\; \left\lceil\sqrt{\frac{\|\mathbf{P}_0 - 2\mathbf{P}_1 + \mathbf{P}_2\|_2}{4\epsilon}}\right\rceil\right), \qquad N_3(\epsilon) = \max\!\left(1,\; \left\lceil\sqrt{\frac{3}{4\epsilon}\max\big(\|\Delta^2\mathbf{P}_0\|_2,\; \|\Delta^2\mathbf{P}_1\|_2\big)}\right\rceil\right)$$

#### Theorem 2.2 (De Casteljau Parametric Flatness, `i64` Overflow Safety & Wang Depth Ceiling)
For cubic $(\mathbf{P}_0, \mathbf{P}_1, \mathbf{P}_2, \mathbf{P}_3)$, let $\mathbf{u} = 3\mathbf{P}_1 - 2\mathbf{P}_0 - \mathbf{P}_3$ and $\mathbf{v} = 3\mathbf{P}_2 - \mathbf{P}_0 - 2\mathbf{P}_3$. Then $\mathbf{B}_3(t) - \mathbf{L}(t) = t(1-t)[(1-t)\mathbf{u} + t\mathbf{v}]$, hence $\sup_{t\in[0,1]} \|\mathbf{B}_3(t) - \mathbf{L}(t)\|_2 \le \frac{1}{4}\max(\|\mathbf{u}\|_2, \|\mathbf{v}\|_2)$ (detecting all collinear fold-backs and cusps).

1. **Stopping Predicate (Overflow-Free on $\mathcal{D}_Q = [-128, +128]$):**
   - *Exact Squared-Norm Predicate (`f64` or `i64` Q32.32):* Stop iff $\max(\|\mathbf{u}\|_2^2, \|\mathbf{v}\|_2^2) \le 16\epsilon^2$ (quadratic: $\|\Delta^2\mathbf{P}_0\|_2^2 \le 16\epsilon^2$). On clipped $\mathcal{D}_Q = [-128, +128]$, $\|\mathbf{u}\|_\infty \le 768$, so in **mandatory `i64` Q32.32 widened intermediates**, $\|\mathbf{u}\|_2^2 \le 3 \cdot (768 \cdot 2^{16})^2 = 7.60 \times 10^{15} \ll 2^{63} - 1 = 9.22 \times 10^{18}$ (**10 bits of headroom, zero overflow!**).
   - *Multiply-Free Class 1A ARMv6-M Fast-Path:* Since $\|\mathbf{u}\|_2 \le \|\mathbf{u}\|_1$, stop safely iff $\max(\|\mathbf{u}\|_1, \|\mathbf{v}\|_1) \le 4\epsilon$ (zero squaring, zero 64-bit multiplies on Cortex-M0+!).
2. **Contraction & Wang Depth Ceiling with Explicit Fallback Flag:** Under midpoint subdivision at $t = \frac{1}{2}$, $\operatorname{spec}(S_L) = \{\frac{1}{4}, \frac{1}{8}\}$ and $\max(\|\mathbf{u}^{(k)}\|_2, \|\mathbf{v}^{(k)}\|_2) \le 3 \cdot 4^{-k}\max(\|\Delta^2\mathbf{P}_0\|_2, \|\Delta^2\mathbf{P}_1\|_2)$. Required adaptive depth is strictly bounded by Wang's ceiling $D_{\text{req}} = \lceil \log_2 N_3(\epsilon) \rceil$.
   - *Safety Cap Contract ($D_{\max} = 16$):* Bounding-box frustum culling discards off-screen halves at every split. Whenever $\|\Delta^2\mathbf{P}\|_2 \le \frac{4}{3}\cdot 4^{16}\epsilon_{\text{geom}}$, $D_{\text{req}} \le 16$ holds unconditionally. If a pathological input yields $D_{\text{req}} > D_{\max}$ (e.g., control coordinates $\pm 10^{10}$ requiring $D_{\text{req}} = 19$):
     - **Class 1B / 2 / 3 (Host `f64`):** Pre-split parametrically into $\lceil N_3(\epsilon) / 2^{D_{\max}} \rceil$ uniform Wang chunks, each guaranteed $\le D_{\max}$ and strictly satisfying $\epsilon_{\text{total}} \le \frac{1}{2}\delta_D$.
     - **Class 0 / 1A (Strict Fixed-Stack MCU):** Cap recursion at $D_{\max} = 16$, assert explicit diagnostic flag `VUX_WARN_DEPTH_CAP_EXCEEDED`, and report residual error bound $\epsilon_{\text{res}} = \frac{3}{4} \cdot 4^{-D_{\max}} \max(\|\Delta^2\mathbf{P}_0\|_2, \|\Delta^2\mathbf{P}_1\|_2)$—never silently violating Theorem 1.1!

---

### 4.3 Exact 2D & 3D Signed Distance Fields (SDFs), Winding Rule & Optimal-Transport Morphing

Convention: $f(\mathbf{p}) < 0$ interior, $f(\mathbf{p}) = 0$ boundary, $f(\mathbf{p}) > 0$ exterior.

1. **Sphere / Circle:** $f_{\text{sphere}}(\mathbf{p}; r) = \|\mathbf{p}\|_2 - r$ ($r > 0$; globally exact).
2. **Rounded Box (2D/3D):** Clamp $r \leftarrow \min(r, b_x, b_y, b_z)$; $\mathbf{q} = |\mathbf{p}| - (\mathbf{b} - r\mathbf{1})$; $f_{\text{rbox}}(\mathbf{p}; \mathbf{b}, r) = \|\max(\mathbf{q}, \mathbf{0})\|_2 + \min(\max_i q_i, 0) - r$ (globally exact).
3. **Capsule / Segment (2D/3D):** $\mathbf{p}_a = \mathbf{p} - \mathbf{a}$, $\mathbf{b}_a = \mathbf{b} - \mathbf{a}$; $h = 0$ if $\|\mathbf{b}_a\|_2^2 \le \varepsilon_0^2$ else $\operatorname{clamp}(\frac{\mathbf{p}_a\cdot\mathbf{b}_a}{\mathbf{b}_a\cdot\mathbf{b}_a}, 0, 1)$; $f_{\text{capsule}} = \|\mathbf{p}_a - h\mathbf{b}_a\|_2 - r$ (globally exact).
4. **Torus (3D, $0 < r \le R$):** $\mathbf{q}(\mathbf{p}) = (\sqrt{p_x^2 + p_y^2} - R, p_z)$, $f_{\text{torus}} = \|\mathbf{q}(\mathbf{p})\|_2 - r$ (globally exact on ring/horn tori $r \le R$; spindle tori $r > R$ excluded from exactness).
5. **Extruded 2D SDF to 3D Beveled Prism ($h > 0, 0 \le r \le h$):** Inset-core form $\mathbf{w} = (f_{2\text{D}}(p_x, p_y) + r, |p_z| - (h - r))$; $f_{\text{extrude}} = \min(\max(w_x, w_y), 0) + \|\max(\mathbf{w}, \mathbf{0})\|_2 - r$ (globally exact whenever $f_{2\text{D}}$ is globally exact and local medial radius $\ge r$).
6. **Exact Quadratic Bézier SDF & Strict Half-Open Winding Rule (Class 1B / 2 / 3 `f64` / Rebased `f32` ONLY):**
   *Never executed per-pixel on Class 0/1A integer MCUs (which use De Casteljau polylines + 8-connected DDA).*
   Given $(\mathbf{P}_0, \mathbf{P}_1, \mathbf{P}_2)$ and query $\mathbf{p}$:
   - **Step 1 — Origin-Shift & Scale Normalization (Eliminates $10^6$-Shift Cancellation & $10^{110}$ Overflow):** Compute intrinsic curve differences and origin-shifted query BEFORE forming quadratic coefficients:
     $$\tilde{\mathbf{P}}_i = \mathbf{P}_i - \mathbf{p}, \qquad \mathbf{b} = \mathbf{P}_1 - \mathbf{P}_0, \qquad \mathbf{b}_2 = \mathbf{P}_2 - \mathbf{P}_1, \qquad \mathbf{a} = \mathbf{b}_2 - \mathbf{b}, \qquad \mathbf{c} = \tilde{\mathbf{P}}_0 = \mathbf{P}_0 - \mathbf{p}$$
     Let $L = \max(\|\mathbf{a}\|_\infty, \|\mathbf{b}\|_\infty, \|\mathbf{b}_2\|_\infty, \|\mathbf{c}\|_\infty)$. If $L = 0$, return $0$. Divide $(\mathbf{a}, \mathbf{b}, \mathbf{b}_2, \mathbf{c})$ by $L$ so $\bar{\mathbf{B}}(t) - \mathbf{0} = (\mathbf{a} t + 2\mathbf{b})t + \mathbf{c}$ has unit scale, solve for $\bar{d}$, and return $L \cdot \bar{d}$.
   - **Step 2 — Strictly Intrinsic Curvature-Only Near-Linear Guard (Independent of Query Distance $\|\mathbf{c}\|_2$!):**
     Let $k_3 = \|\mathbf{a}\|_2^2$ and intrinsic curve scale $S_{\text{curve}} = \max(\|\mathbf{b}\|_2^2, \|\mathbf{b}_2\|_2^2, \varepsilon_0^2)$ (note: **zero dependence on $\mathbf{c} = \mathbf{P}_0 - \mathbf{p}$**, eliminating the far-query cusp trap!).
     - **Branch 0 ($k_3 \le \varepsilon_{\text{lin}} S_{\text{curve}}$, $\varepsilon_{\text{lin}} = 10^{-10}$ in `f64`):** True collinear/near-linear curve or degenerate point. Project onto chord $\mathbf{b} + \mathbf{b}_2$ and apply up to 3 safeguarded convex-only Newton steps on $E(t) = \frac{1}{2}\|(\mathbf{a}t+2\mathbf{b})t+\mathbf{c}\|_2^2$, always testing endpoints $t \in \{0, 1\}$.
     - **Branch 1 ($k_3 > \varepsilon_{\text{lin}} S_{\text{curve}}$):** Solve the depressed cubic $u^3 + p u + q = 0$ where $\alpha = (\mathbf{b}\cdot\mathbf{a})/k_3$, $\beta = (2\mathbf{b}\cdot\mathbf{b} + \mathbf{a}\cdot\mathbf{c})/k_3$, $\gamma = (\mathbf{b}\cdot\mathbf{c})/k_3$, $p = \beta - 3\alpha^2$, $q = 2\alpha^3 - \alpha\beta + \gamma$, $\Delta = (q/2)^2 + (p/3)^3$:
       - $\Delta \ge 0$: Cancellation-free Cardano $s = \operatorname{cbrt}(-q/2 - \operatorname{sgn}_+(q)\sqrt{\Delta})$; $u_1 = 0$ if $s=0$, $s - p/(3s)$ if $p \le 0$, or $-q/(s^2 + p/3 + p^2/(9s^2))$ if $p > 0$.
       - $\Delta < 0$: Viète *Casus Irreducibilis* $r = \sqrt{-p/3}$, $\theta = \frac{1}{3}\arccos(\operatorname{clamp}(-q/(2r^3), -1, 1))$, retaining the two local-minimum roots $u_0 = 2r\cos\theta$, $u_2 = 2r\cos(\theta - 4\pi/3)$.
       Clamp candidates to $[0, 1]$, apply 2 safeguarded convex-only Newton polish steps, and take the minimum over candidates $\cup \{0, 1\}$. *(Empirically verified: `0.000e+00` error on $10^9$-far cusp trap and $10^6$-shifted Branch 1 vs. 60-digit oracle; max relative error $6.84 \times 10^{-16}$ across 2,000 adversarial 5-regime fuzz cases including $10^{50}$-scaled curves.)*
   - **Step 3 — Strict Half-Open Vertical-Interval Ray-Crossing Winding Rule & Cancellation-Free Monotonic Root (Eliminates V-Tip Streaks & Endpoint Root Flips):**
     For closed 2D contours of line segments or $y$-monotonic-split quadratic Béziers (split at $t_y = (P_{0,y}-P_{1,y})/(P_{0,y}-2P_{1,y}+P_{2,y}) \in (0, 1)$ when applicable, or evaluated identically via Lengyel/Slug's closed-form 2-root half-open bitmask on Class 3), cast a horizontal $+x$ ray from $(p_x, p_y)$ across directed spans $(x_0, y_0) \to (x_1, y_1)$:
     - **Upward crossing ($s_y = +1$):** `(y0 <= py && y1 > py)` and $x_{\text{cross}}(p_y) > p_x \implies W \mathrel{+}= 1$.
     - **Downward crossing ($s_y = -1$):** `(y1 <= py && y0 > py)` and $x_{\text{cross}}(p_y) > p_x \implies W \mathrel{-}= 1$.
     - **Deterministic Sign-Selected Monotonic Quadratic Root:** On each crossing $y$-monotonic quadratic span $(P_0, P_1, P_2)$ with $a_y = P_{0,y} - 2 P_{1,y} + P_{2,y}$, $b_y = P_{1,y} - P_{0,y}$, $c_y = P_{0,y} - p_y$, $s_y = \operatorname{sgn}(y_2 - y_0) \in \{-1, +1\}$, and $D = \sqrt{\max(0, b_y^2 - a_y c_y)}$, compute the unique root in $[0, 1]$ without root-branch jumping or subtractive cancellation:
       $$t = \operatorname{clamp}\!\left(\begin{cases} \dfrac{-c_y}{b_y + s_y D} & \text{if } s_y b_y \ge 0 \quad (\text{returning } 0 \text{ if } b_y + s_y D = 0) \\ \dfrac{-b_y + s_y D}{a_y} & \text{if } s_y b_y < 0 \end{cases},\; 0,\; 1\right)$$
       *(Eliminates floating-point endpoint overshoot flips such as $P_0=(0,0), P_1=(5,0.9437), P_2=(10,9.437)$ at $p_y = \operatorname{nextafter}(9.437, 0)$ where naive `0 <= r1 <= 1` falls through to the spurious root!)*
     - Horizontal spans (`y0 == y1`) satisfy neither predicate and contribute $0$. Interior iff $W \neq 0$ (non-zero rule) or $W \bmod 2 \neq 0$ (even-odd rule). At any V-tip $(1, 0)$ or inverted V-tip $(1, 1)$, incoming and outgoing edges either cancel ($-1 + 1 = 0$) or both fail the strict upper inequality ($0 + 0 = 0$), completely eliminating horizontal scanline streaks.
7. **CSG Boolean Operations & Guarded Polynomial Smooth-Min (Theorem 2.3):**
   - Exact Boolean bounds: Union $\min(f_A, f_B)$ (exact outside, conservative interior upper bound), Intersection $\max(f_A, f_B)$ (exact inside, conservative exterior lower bound), Difference $\max(f_A, -f_B)$ (exact inside, conservative exterior lower bound).
   - **Non-Finite & `i64` Guarded Smooth-Min ($C^1$ quadratic / $C^2$ cubic):**
     - Guard 1 (`f64`): if `isnan(a) || isnan(b) || isnan(k)` reject per API contract; if `!isfinite(a) || !isfinite(b)` return $\min(a, b)$ (eliminates `|Inf - Inf| = NaN`!).
     - Guard 2 (`k <= eps_k`): return $\min(a, b)$.
     - Guard 3 (Q16.16): compute `diff64 = abs(i64(a) - i64(b))` in signed 64-bit (eliminates 32-bit `INT32_MIN` wraparound/UB on boundary `(a=+16384, b=-16384)`!).
     - Formula: $h = \max(k - |a - b|, 0)/k \in [0, 1]$; $s_{\min}^{(2)} = \min(a, b) - \frac{1}{4}k h^2$, $s_{\min}^{(3)} = \min(a, b) - \frac{1}{6}k h^3$. Because $\frac{\partial s}{\partial a}, \frac{\partial s}{\partial b} \ge 0$ and $\frac{\partial s}{\partial a} + \frac{\partial s}{\partial b} = 1$, $\|\nabla s_{\min}\|_2 \le 1$ holds everywhere (**Theorem 2.3**).
8. **Parametric Control-Point & Optimal-Transport Centroid-Aligned Morphing (Replaces Broken Linear SDF Blending):**
   Raw linear SDF blending $(1-\alpha)d_0(\mathbf{p}) + \alpha d_1(\mathbf{p})$ is **prohibited** (it violates $\|\nabla d\| = 1$ and causes disjoint shapes such as $|x+2|-1$ and $|x-2|-1$ to vanish completely at $\alpha = 0.5$). VectorUX specifies two mathematically sound morph operators:
   - *Parametric Curve/Glyph Morph:* Degree-elevated / arc-length-matched control-point interpolation $\mathbf{P}_i(\alpha) = (1-\alpha)\mathbf{P}_{i,0} + \alpha\mathbf{P}_{i,1}$.
   - *Optimal-Transport Centroid-Aligned SDF Morph:* Given shapes $(f_0, f_1)$ with centroids $(\mathbf{c}_0, \mathbf{c}_1)$, transport both shapes into the interpolated Wasserstein-2 frame $\mathbf{c}(\alpha) = (1-\alpha)\mathbf{c}_0 + \alpha\mathbf{c}_1$ prior to blending:
     $$f_{\text{morph}}(\mathbf{p}; \alpha) = (1-\alpha)\, f_0\big(\mathbf{p} - \mathbf{c}(\alpha) + \mathbf{c}_0\big) + \alpha\, f_1\big(\mathbf{p} - \mathbf{c}(\alpha) + \mathbf{c}_1\big)$$
     For translated congruent shapes (e.g., $|x+2|-1 \to |x-2|-1$), $f_{\text{morph}}$ recovers the **exact** 1-Lipschitz SDF $|x - c(\alpha)| - 1$ for all $\alpha \in [0, 1]$; for arbitrary aligned centered shapes containing $\mathbf{0}$, $f_{\text{morph}}$ remains 1-Lipschitz ($\|\nabla f_{\text{morph}}\|_2 \le 1$) with guaranteed non-empty zero-set!
9. **Safe Regularized Normal & 4-Tap Tetrahedral Gradient:** $\mathbf{n}(\mathbf{p}) = \nabla f / \max(\|\nabla f\|_2, \varepsilon_n)$ if $\|\nabla f\|_2 \ge \varepsilon_n$ else $\mathbf{n}_{\text{fallback}}$ ($\mathbf{0}$ for field queries, $(0,0,1)^\top$ for shading). 4-tap $O(h^2)$ tetrahedral gradient: $\nabla_{\text{tet}} f(\mathbf{p}) = \frac{1}{4h}\sum_{i=1}^4 \mathbf{k}_i f(\mathbf{p} + h\mathbf{k}_i)$ with $\mathbf{k}_i \in \{(1,-1,-1), (-1,-1,1), (-1,1,-1), (1,1,1)\}$.

---

### 4.4 Deterministic Dual-Arithmetic Parity Contract ($\mathbb{Z}_{Q16.16} \leftrightarrow \mathbb{F}_{64}$)

#### Strict Domain & Class Scoping
1. **Q16.16 Scope (Class 0 & Class 1A ONLY):** Q16.16 fixed-point arithmetic (`i32` with `i64` Q32.32 widened intermediates) is strictly restricted to **pre-clipped local viewport coordinates** inside $\mathcal{D}_Q = [-128.0, +128.0]$ (`|X_i| <= 2^{23}`) for all vector, transform, flatness, and SDF math, scaling linearly to integer screen pixels $[0, W] \times [0, H]$ at rasterization.
2. **High-Zoom & Perspective Scope (Class 1B, Class 2, Class 3 ONLY):** High-magnification ($z \in [0.25, 1000]$) and oblique 3D tilt ($\theta \le 75^\circ$, Hypothesis H5) execute strictly in **IEEE-754 `f64`** (Class 1B/2) and **CPU `f64` camera-relative rebasing $\to$ GPU `f32`** (Class 3)—**NEVER** raw Q16.16!
3. **Projective $1/w$ Near-Plane Clamping & Error Bound:** On view-frustum-clipped camera-relative homogeneous coordinates $(x, y, z, w)$ with $w \ge z_{\text{near}} > 0$ and $|x/w|, |y/w| \le 1$, any perturbation $(\delta x, \delta w)$ with $|\delta w| < w/2$ satisfies:
   $$\left|\frac{x + \delta x}{w + \delta w} - \frac{x}{w}\right| \le \frac{|\delta x| + |x/w|\cdot|\delta w|}{w - |\delta w|} \le \frac{|\delta x| + |\delta w|}{z_{\text{near}} - |\delta w|}$$
   In `f64` (Class 1B/2), projective drift is $\le O(\frac{z_{\text{far}}}{z_{\text{near}}}\epsilon_{\text{f64}}) \ll 10^{-9}\text{ px}$. In Class 3 after CPU `f64` camera-relative subtraction (`p_rel_f32 = f32(p_world_f64 - cam_pos_f64)`), projected NDC coordinates stay in $[-2, 2]$ independent of world position or zoom $z$, bounding FP32 rounding to $\le 2^{-23} \cdot 960 \approx 1.14 \times 10^{-4}\text{ px}$ at 1080p (empirically verified: $6.05 \times 10^{-7}\text{ px}$ at $x = 1024, z = 1000\times, \theta = 75^\circ$, eliminating the $30.52\text{ px}$ unrebased FP32 jitter!).

#### Portable Signed-Safe Round-to-Nearest-Even (RNE) & `i64` Widened Primitives
ISO C/C++ signed right-shift on negative integers is implementation-defined, and `(x + (1LL<<15)) >> 16` is round-half-toward-$+\infty$ (NOT RNE) with signed overflow UB near `INT64_MAX`. VUX-Q16 mandates **pure unsigned-magnitude portable RNE**:

```text
round_rne_shift(x: i64, s: u32) -> i64:
  neg = (x < 0)
  mag: u64 = neg ? (0u64 - (u64)x) : (u64)x          // Safe even at INT64_MIN (zero signed UB)
  q:   u64 = mag >> s
  rem: u64 = mag & ((1u64 << s) - 1u64)
  half: u64 = 1u64 << (s - 1u32)
  if (rem > half) || (rem == half && (q & 1u64) != 0u64): q += 1u64
  return neg ? -(i64)q : (i64)q                       // Saturated to [INT32_MIN, INT32_MAX] on Q16 store
```

| Primitive Operation | Exact `i64`/`u64` Definition | Max Intermediate Magnitude on $\mathcal{D}_Q = [-128, 128]$ | Per-Op Rounding Error |
|---|---|---|---|
| **Add / Sub** | $\operatorname{sat}_{i32}(\text{i64}(A) \pm \text{i64}(B))$ | $2^{24} \ll 2^{63}-1$ | $0$ (exact if unsaturated) |
| **Multiply (`q16_mul`)** | $\operatorname{sat}_{i32}(\operatorname{round\_rne\_shift}(\text{i64}(A)\cdot\text{i64}(B), 16))$ | $2^{46} \ll 2^{63}-1$ | $\le \epsilon_q = 2^{-17}$ |
| **Divide (`round_div_q16`)** | $B=0 \to \operatorname{sgn}_+(A)\cdot\text{INT32\_MAX}$; else UB-free unsigned negation `ua = A < 0 ? (0u64 - (u64)(i64)A) : (u64)(i64)A`, `den = B < 0 ? (0u64 - (u64)(i64)B) : (u64)(i64)B`, `num = ua << 16`, `q, rem = divmod(num, den)`, RNE tie test `2*rem > den \|\| (2*rem == den && (q&1))` | `num` $\le 2^{47}$, `2*rem` $< 2^{32} \ll 2^{64}-1$ | $\le \epsilon_q = 2^{-17}$ |
| **Widened Dot (`dot64_q32`)** | $\sum_{i=1}^3 \text{i64}(U_i)\cdot\text{i64}(V_i)$ (**remains unshifted `i64` Q32.32!**) | $3 \cdot 2^{46} < 2^{48} \ll 2^{63}-1$ (**zero `181.02` cliff!**) | **$0$ (exact!)** |
| **Widened Cross (`cross64_q32`)** | $(\text{i64}(U_y)V_z - \text{i64}(U_z)V_y, \dots)$ in `i64` Q32.32 | $2 \cdot 2^{46} = 2^{47} \ll 2^{63}-1$ | **$0$ (exact!)** |
| **Exact Norm (`norm_q16`)** | $S = \text{u64}(\operatorname{dot64\_q32}(\mathbf{p}, \mathbf{p}))$, $q = \operatorname{isqrt}_{u64}(S)$, return $\operatorname{sat}_{i32}(q + \mathbb{I}[S - q^2 > q])$ | $3 \cdot 2^{46} < 2^{48} \ll 2^{64}-1$ (**no `<<2` needed!**) | $< \epsilon_q = 2^{-17}$ $\forall \mathbf{p} \in \mathcal{D}_Q$ (down to $1\text{ ULP}$!) |
| **Q2.30 Affine (`mat3_q30_vec`)** | Linear/rotation matrix $M$ stored in `i32` **Q2.30** ($[-2, 2)$, $\epsilon_M = 2^{-31}$): $\operatorname{sat}_{i32}(\operatorname{round\_rne\_shift}(\sum_b \text{i64}(M_{ab})p_b + (\text{i64}(t_a) \ll 30), 30))$ | $3 \cdot 2^{31}\cdot 2^{23} + 2^{53} < 2^{57} \ll 2^{63}-1$ | $\le \epsilon_q + 3 R_{\max}\cdot 2^{-31}$ |
| **Q2.30 BSP Predicate** | Unit normal $\mathbf{n}_v$ in **Q2.30**, $d_v, \mathbf{p}$ in Q16.16: $s_{Q46} = \sum_i \text{i64}(n_i)p_i - (\text{i64}(d_v) \ll 30)$ in un-truncated `i64` | $< 2^{57} \ll 2^{63}-1$ | Input quant only ($\le 2.09 \times 10^{-5} < 2^{-15}$!) |

#### Theorem 2.4 (Exact Worst-Case Q16.16-vs-`f64` Parity Bounds on $\mathcal{D}_Q = [-128, +128]$)
1. **Single Affine Transform (including $\Delta M\mathbf{p} + \Delta\mathbf{t}$ and Induced $\|M\|_\infty$):** Given $\|\mathbf{p}\|_\infty \le R_{\max}$, input error $e_{\text{in}}$, matrix quantization bound $\epsilon_M$, and translation/rounding bound $\epsilon_q = 2^{-17}$:
   $$\|\hat{\mathbf{p}}' - \mathbf{p}'\|_\infty \le \|M\|_\infty e_{\text{in}} + 3\epsilon_M R_{\max} + 3\epsilon_M e_{\text{in}} + 2\epsilon_q$$
2. **Depth-$K$ Rigid-Body Transform Chain ($M_j \in SO(3)$, $\|\mathbf{p}^{(j)}\|_2 \le R_{\max} \le 128$):**
   $$\|\hat{\mathbf{p}}^{(K)} - \mathbf{p}^{(K)}\|_2 \le \frac{\sqrt{3}}{2}\Delta_Q + K\big(\sqrt{3}\Delta_Q + 3\epsilon_M R_{\max}\big) + O(K\epsilon_M^2 R_{\max})$$
   - With canonical **Q2.30** rotation matrices ($\epsilon_M = 2^{-31}$, same 32-bit `i32` width): at $K = 16, R_{\max} = 128.0$, worst-case bound $= \mathbf{4.3894 \times 10^{-4} < 1.0 \times 10^{-3}}$ (empirically verified over 500 random chains including $\theta = 0.37\text{ rad}$: max error $= 9.22 \times 10^{-5}$).
   - *(Note: If legacy Q16.16 matrices $\epsilon_M = 2^{-17}$ are used, $3\epsilon_M R_{\max}$ dominates and requires $R_{\max} \le 2.0$ to stay under $10^{-3}$; hence Q2.30 is mandatory for 3D transforms.)*
3. **De Casteljau Evaluation:**
   - *Midpoint subdivision ($t = \frac{1}{2}$, exact dyadic $\delta_t = 0$) in `i64` Q32.32:* $\epsilon_{\text{DC,Q32.32}}(n, D) \le \epsilon_q + n D \cdot 2^{-33} \approx 7.63 \times 10^{-6}$ for all $D \le 16$.
   - *Arbitrary quantized parameter $\hat{t} \in [0, 1]$ ($|\delta_t| \le \epsilon_q$):* $\|\hat{\mathbf{B}}_2(\hat{t}) - \mathbf{B}_2(t)\|_\infty \le \big(3 + 2\max(\|\mathbf{P}_1-\mathbf{P}_0\|_\infty, \|\mathbf{P}_2-\mathbf{P}_1\|_\infty)\big)\epsilon_q + O(\epsilon_q^2)$ (verified on $\mathbf{P}=[-16,16,-16], t=1/3$: actual $15.11\,\epsilon_q \le 67\,\epsilon_q$).
4. **Core SDF Parity Envelope (Sphere, Capsule, Rounded Box, Torus across ALL of $\mathcal{D}_Q = [-128, +128]$):**
   Using unshifted `dot64_q32` and exact `norm_q16` (zero small-vector underflow, zero `181.02` saturation cliff), Capsule projection parameter $h \in [0, 1]$ is computed from unshifted `i64` Q32.32 dot products `num = dot64_q32(pa, ba)` and `den = dot64_q32(ba, ba)` ($0 < \text{num} < \text{den} < 3 \cdot 2^{48} < 2^{50}$) via an **overflow-free 30-step `u64` binary restoring division** producing **Q2.30 `h_q30`** (`rem <<= 1` remains strictly $< 2^{51} \ll 2^{64}$, zero `u64` overflow, zero `u128` required, followed by exact RNE bit-31 rounding and `diff_i = pa_i - round_rne_shift(i64(h_q30) * i64(ba_i), 30)` with $|h_{q30} \cdot ba_i| \le 2^{54} \ll 2^{63}-1$):
   $$|f_{\text{Q16.16}}(\mathbf{p}) - f_{\text{f64}}(\mathbf{p})| \le 3\Delta_Q \approx 4.58 \times 10^{-5} \ll 5.0 \times 10^{-4}$$
   *(Verified with explicit `< 2^64` / `< 2^63` hardware width assertions across 10,000 random $\mathcal{D}_Q$ queries, 1,000 full-span near-axis capsules including `a=(-128,-128,-128), b=(128,128,128), p=(127,128,128)` and `a=(-120,-120,-120), b=(120,120,120), p=(-40,-40,-40)`, plus small `0.00275` sphere/capsule & large `(150, 150, 0)` torus counterexamples: max error $= 3.33 \times 10^{-5}$.)*
5. **Q2.30 BSP Half-Space Sign Agreement:** Across all $\mathbf{p} \in \mathcal{D}_Q = [-128, +128]$, $|\hat{s}_{Q46} - s_{\text{f64}}| \le (\sqrt{3}+1)\epsilon_q + 3 R_{\max}\cdot 2^{-31} \approx 2.09 \times 10^{-5} < 2^{-15}$, guaranteeing **100.000% sign agreement** outside coplanar slab $|s_v(\mathbf{p})| < 2^{-14}$ (verified: `0 / 37,329` sign flips!).

---

## 5. Dual-Mode Analytical Vector Typography (VUX-FONT)

VectorUX prohibits OS font engines, TrueType/OpenType rasterizers, and bitmap/MSDF glyph atlases. Every glyph is stored in a compact deterministic equation table supporting **two unified analytical modes**.

### 5.1 Dual-Mode Analytical Glyph Architecture

1. **Mode 1 — Single-Stroke Minkowski Centerline Capsules (Class 0, Class 1A, Class 2 Pen Plotters, Monoline Faces):**
   Each glyph $g$ in normalized em-coordinates $[0, A_g] \times [y_{\text{desc}}, y_{\text{asc}}]$ ($y_{\text{asc}} = 0.80, y_{\text{desc}} = -0.20$) is a union of $M_g$ centerline primitives $\Gamma_{g,m} = (\gamma_{g,m}(t), \rho_{g,m}(t))_{t\in[0,1]}$ (Lines, Quadratic Béziers, Circular Arcs).
   - *Plotter/Class 1A Mode:* Flattens $\gamma_{g,m}(t)$ via De Casteljau + 8-connected DDA (zero outline triangulation).
   - *Minkowski 2D SDF Mode ($r > 0$):* $f_{g,2\text{D}}^{\text{Mink}}(\mathbf{p}; r) = \min_{m=1,\dots,M_g} d(\mathbf{p}, \gamma_{g,m}) - r$.
   - **Exactness Truthfulness Invariant:** By Section 4.3 CSG union rules, $f_{g,2\text{D}}^{\text{Mink}}$ is an **exact exterior Euclidean SDF** ($|\nabla f| = 1$ outside, producing clean analytical round caps and joins without miter spikes) and a **1-Lipschitz interior upper bound** ($f_{\text{true}} \le f_{g,2\text{D}}^{\text{Mink}} < 0$ inside multi-stroke joins such as `L`, `T`, `E`; e.g., at `L` corner $(0.05, 0.05), r=0.1$, $f_{\text{Mink}} = -0.050$ vs. $f_{\text{true}} = -0.070711$). Variable width $\rho(t)$ enforces the non-engulfing precondition $|\rho'(t)| < \|\gamma'(t)\|_2$.
2. **Mode 2 — Closed-Contour Non-Zero Winding Analytical Bézier Outlines (Class 1B, Class 2 SVG, Class 3 GPU Typography & Crisp 3D Extrusion):**
   Each glyph is encoded as directed closed contours of quadratic/cubic Bézier curves with exact interior/exterior classification via the strict half-open winding rule (Section 4.3.6).
   - Evaluated via **public-domain Lengyel/Slug banded ray-winding** on Class 3 WebGL2/WebGPU, exact `f64` winding + origin-shifted closest-curve distance on Class 1B (yielding exact interior & exterior SDFs for crisp sharp-cornered 3D beveled extrusion!), and exact vector curves on Class 2.
   - **Variable Weight Algebra (Eliminating the Parallel-Offset Fallacy):** Because the parallel offset of a polynomial Bézier curve involves $\sqrt{x'(t)^2 + y'(t)^2}$ and is **not** a closed-form polynomial/rational Bézier, Mode 2 NEVER applies algebraic parallel offsetting. Instead:
     - Mode 1 monoline uses isotropic Minkowski radius dilation $r(s, w) = s\rho_0(w/400)^{\beta_w}$ ($\rho_0 \in [0.035, 0.055]\text{ em}, \beta_w = 0.75$).
     - Mode 2 closed outlines use **Multi-Master Variable-Axis Control-Point Interpolation** across topologically matched light/regular/bold masters: $\mathbf{P}_i(w) = (1 - \mu(w))\mathbf{P}_{i,\text{M0}} + \mu(w)\mathbf{P}_{i,\text{M1}}$, preserving exact sharp corners (`E`, `L`, `M`, `T`, `V`) and exact quadratic/cubic Bézier closure!

---

### 5.2 Typographic Transform Matrix, Fixed Invariant B & Collision-Safe Bandwise Kerning

#### Typographic Affine Matrix & Fixed 3D Lipschitz Pullback Scale
Given size $s > 0$, slant $\psi \in (-\frac{\pi}{3}, \frac{\pi}{3})$, 3D extrusion depth $d = 2h \ge 0$, and shear matrix $S_\psi = \begin{pmatrix} 1 & \tan\psi \\ 0 & 1 \end{pmatrix}$ with exact singular values $\sigma_{\max/\min}(S_\psi) = \frac{1}{2}(\sqrt{4 + \tan^2\psi} \pm |\tan\psi|)$:
- **3D Extruded Case ($d > 0$):** $M_{\text{typo}} = \begin{pmatrix} s S_\psi & \mathbf{0} & \mathbf{p}_{\text{pen},xy} \\ \mathbf{0}^\top & d & z_{\text{pen}} \\ \mathbf{0}^\top & 0 & 1 \end{pmatrix}$ ($\det = s^2 d > 0$).
  - *Invariant A (Exact Euclidean SDF):* Apply $M_{\text{typo}}$ to centerline/outline control points BEFORE SDF evaluation.
  - *Invariant B (Instanced Inverse-Transform Raymarching — FIXED):* When evaluating a cached upright 3D glyph SDF via pullback $\mathbf{p}' = M_{\text{typo}}^{-1}\mathbf{p}$, scale the returned distance by the true 3D minimum singular value:
    $$\sigma_{\min}(M_{\text{typo}}) = \min\!\big(s\,\sigma_{\min}(S_\psi),\; d\big)$$
    *(Fixes $10\times$ sphere-trace overshoot at $s = 10, \psi = 0, d = 1$: guarantees $\|\nabla f_{\text{world}}\|_2 \le 1.0$ along all 3 axes!)*
- **Planar 2D Case ($d = 0$ Guard):** Restrict strictly to the invertible $2 \times 2$ planar transform $M_{2\text{D}} = s S_\psi$ on $z = z_{\text{pen}}$ with inverse pullback scale $s\,\sigma_{\min}(S_\psi)$ (zero singular $4 \times 4$ inversion!).

#### Fixed Bandwise Analytical Kerning Function (Zero $O(|\mathcal{U}|^2)$ Tables)
Each glyph precomputes $K = 8$ horizontal contour envelope bands spanning $[y_{\text{desc}}, y_{\text{asc}}]$ storing $(x_L(g, k), x_R(g, k))$ (or sentinel `EMPTY` if the glyph does not occupy band $k$). For adjacent pair $(g_L, g_R)$ with stroke radius $r_{\text{em}}(w) = r(s, w)/s$, define the **jointly occupied band set**:
$$\mathcal{O}(g_L, g_R) = \big\{k \in \{1,\dots,K\} : g_L \text{ occupies band } k \;\land\; g_R \text{ occupies band } k\big\}$$
1. **Zero-Overlap Guard ($\mathcal{O} = \emptyset$, e.g., `.` followed by `'`):** Bypass $\ln$ completely and return $\mathcal{K}(g_L, g_R; s, w, \tau) = s\tau$ (eliminates `ln(0)` crash / `-Inf` pen teleport!).
2. **Non-Empty Occupied Bands ($\mathcal{O} \neq \emptyset$):** Compute band clearances $\Delta_k = (A_{g_L} + x_L(g_R, k) - r_{\text{em}}) - (x_R(g_L, k) + r_{\text{em}})$ and $g_{\min} = \min_{k \in \mathcal{O}} \Delta_k$. Normalize visual salience weights $v_k > 0$ **strictly over $\mathcal{O}$** with log-sum-exp stabilization (eliminating both the $+69.3\%$ empty-band bias and large-$\beta$ underflow!):
   $$g_{\text{opt}}(g_L, g_R; r_{\text{em}}) = g_{\min} - \frac{1}{\beta}\ln\!\left(\frac{\sum_{k \in \mathcal{O}} v_k \exp\big(-\beta(\Delta_k - g_{\min})\big)}{\sum_{k \in \mathcal{O}} v_k}\right)$$
   *(Class 0 / 1A Integer Q16.16 Kernel: eliminates `exp`/`ln` completely by using exact piecewise minimum $g_{\text{opt}} \leftarrow g_{\min}$ over $\mathcal{O}$!)*
3. **Collision-Safe Non-Inverting Clamp (Fixes Bold `w = 900` Clamp Inversion):**
   $$\mathcal{K}(g_L, g_R; s, w, \tau) = s \cdot \left[\max\!\Big(d_{\text{coll}} - g_{\min},\; \min\big(d_0(w) - g_{\text{opt}},\; +\kappa_{\max}\big)\Big) + \tau\right]$$
   Because the outer $\max(d_{\text{coll}} - g_{\min}, \cdot)$ dominates even when $d_{\text{coll}} - g_{\min} > \kappa_{\max}$, non-collision $g_{\min} + \mathcal{K}/s \ge d_{\text{coll}}$ holds unconditionally for all $\tau \ge 0$ and all weights $w \in [100, 900]$!
4. **Explicit Pen Advance & Edge-Case Contracts:** Define $\Delta r_{\text{em}} \triangleq r_{\text{em}}(w) - r_{\text{em}}(400)$ and weight-advance factor $\alpha_w \triangleq 2.0$ (compensating both left and right stroke expansion). For glyph run $(g_0, \dots, g_{m-1})$:
   - $m = 0$ (empty string): zero operations, total advance $= 0$.
   - $m = 1$ (single glyph): no kerning call, advance $= s(A_{g_0} + \alpha_w \Delta r_{\text{em}})$.
   - $m \ge 2$ (LTR): $x_{\text{pen}}^{(i+1)} = x_{\text{pen}}^{(i)} + s(A_{g_i} + \alpha_w \Delta r_{\text{em}}) + \mathcal{K}(g_i, g_{i+1}; s, w, \tau)$ for $i < m - 1$; final glyph advances by $s(A_{g_{m-1}} + \alpha_w \Delta r_{\text{em}})$.
   - **RTL / BiDi (UAX #9):** Visual RTL runs decrement $x_{\text{pen}}$ using mirrored pair order $(g_{i+1}, g_i)$.
   - **Combining Marks (UAX #29):** Zero advance ($A_g = 0$), anchor-attached to base grapheme cluster; `.notdef` fallback renders a parametric crossed box; degenerate Bézier segments ($\mathbf{P}_0 = \mathbf{P}_1 = \mathbf{P}_2$) are pruned at table load.

---

### 5.3 Nyquist Legibility Limits, Normative Tier-1 Script Pack & A11y/IME Contracts

- **Theorem 3.2 (Discrete Lattice Typographic Nyquist & Zero-Dropout Bounds):** Resolving $N_s$ alternating parallel strokes requires $\ge 2 N_s - 1$ samples. For full printable ASCII (`E`, `B`, `8`, `M`, `W`, plus ascenders/descenders), the strict unambiguous lower bound is **$5 \times 7$ addressable pixels** ($3 \times 2$ Unicode Braille cells $= 6 \times 8$ sub-dots; below $3 \times 5\text{ px}$ degraded uppercase floor, switch to direct symbolic Braille). On 1-bit SDF point-sampling ($b_L = 1$), zero dropout requires $r_{\text{px}} \ge \rho_D = \frac{\sqrt{2}}{2}\delta_D \approx 0.7071\,\delta_D$ (or $r_{\text{px}} \ge 0.5\,\delta_D$ via 8-connected DDA strokes).
- **Tier-1 Normative Script Pack (Resolves Phase 1A H3 Contradiction):** To test `<bdi>`, `<bdo>`, `<ruby>`/`<rt>`/`<rp>`, and `<math>` authentically in H2 without Latin-only theatrics, Tier 1 includes: ASCII, Latin-1 Supplement, Mathematical Operators & Greek, UI/Box-Drawing Symbols, **plus minimal normative RTL (Arabic isolated/contextual base + Hebrew block) and CJK (Hiragana/Katakana + representative Kanji & Ruby phonetic symbols)** glyph equation packs. Tier 2 scales to full CJK radical composition and Indic shaping via identical VUX-FONT IR.
- **Accessibility & IME Bridge Contract (WCAG 2.1 AA/AAA):** VectorUX projects $\mathcal{G}_{\text{DOM}}$'s semantic ARIA tree deterministically onto host assistive bridges (`UIA` on Windows, `AXUIElement` on macOS, `AT-SPI` on Linux, or a lightweight synchronized offscreen semantic ARIA DOM mirror in Class 3 browsers) and accepts host IME composition events (`compositionstart`/`compositionupdate`/`compositionend`) and clipboard byte streams directly into the UTF-8 piece-table vector text engine.

---

## 6. Two-Tier Hierarchical BSP Engine (VUX-BSP)

### 6.1 Tier 1 Data BSP ($\mathcal{T}_N$): Hyperplane Families & Closed-Loop Quantization Guards

At each internal node $v \in \mathcal{I}(\mathcal{T}_N)$ over $X = \{\mathbf{x}_1, \dots, \mathbf{x}_M\} \subset \mathbb{R}^N$, an oriented hyperplane $H_v = (\hat{\mathbf{n}}_v, \hat{d}_v)$ ($\|\hat{\mathbf{n}}_v\|_2 = 1$) partitions $S_v = S_v^- \sqcup S_v^+$ via $S_v^- = \{\mathbf{x} \in S_v : \hat{\mathbf{n}}_v^\top\mathbf{x} < \hat{d}_v\}$ and $S_v^+ = \{\mathbf{x} \in S_v : \hat{\mathbf{n}}_v^\top\mathbf{x} \ge \hat{d}_v\}$.

| Family ($B_{\text{type}} = 2\text{ b}$) | Normal Constraint | Practical Fixed-Width Cost $B(H_v)$ | Combinatorial Tight Bound $B^{\text{opt}}(H_v)$ | Point Eval Cost |
|---|---|---|---|---|
| **(a) Axis-Aligned** | $\mathbf{n}_v = \mathbf{e}_j$ ($\|\mathbf{n}_v\|_0 = 1$) | $\lceil \log_2 N \rceil + b_d$ | $\lceil \log_2 N \rceil + b_d$ | $O(1)$ |
| **(b) Sparse $k$-Axis** | $\|\mathbf{n}_v\|_0 = k, \; 2 \le k < N$ | $\lceil \log_2 k_{\max} \rceil + k(\lceil \log_2 N \rceil + b_w) + b_d$ | $\lceil \log_2 \binom{N}{k} \rceil + (k-1)b_w + 1 + b_d$ | $O(k)$ MACs |
| **(c) Full Oblique PCA** | $\mathbf{n}_v \in S^{N-1}$ (top eigenvector of $\operatorname{Cov}(S_v)$) | $N b_w + b_d$ | $(N - 1)b_w + 1 + b_d$ | $O(N)$ MACs |

**Mandatory Closed-Loop Quantization Safety Guards (Zero `NaN`):**
1. *Unit-Sphere Reconstruction Guard:* When encoding $(k - 1)$ components of a unit normal $\hat{\mathbf{n}}_v$, clamp the $k$-th component's squared remainder via $\hat{n}_k = \operatorname{sgn}_+(n_k)\sqrt{\max(0, 1 - \sum_{j=1}^{k-1} \hat{n}_j^2)}$ and re-normalize $\hat{\mathbf{n}}_v \leftarrow \hat{\mathbf{n}}_v / \|\hat{\mathbf{n}}_v\|_2$ (falling back to axis-aligned $\mathbf{e}_{\arg\max |n_j|}$ if $\|\hat{\mathbf{n}}_v\|_2 \le 10^{-12}$). Eliminates $\sqrt{<0} = \text{NaN}$ (verified on $(\frac{1}{\sqrt{2}}, \frac{1}{\sqrt{2}}, 0)$ at 8-bit quantization!).
2. *Closed-Loop Empty-Leaf Guard:* Always partition $S_v$ using the **quantized** hyperplane $(\hat{\mathbf{n}}_v, \hat{d}_v)$. If $|S_v^-| = 0$ or $|S_v^+| = 0$ (or zero-variance duplicate points), abort the split and terminate $v$ as a leaf. Define $0 \log_2(M / 0) \triangleq 0$ everywhere.

---

### 6.2 Exact Closed-Loop BFOS Rate-Distortion Optimal Pruning (Theorem 4.1)

- **Strictly Additive $L_2^2$ Distortion Functional:**
  $$D(\mathcal{T}) = \sum_{\ell \in \mathcal{L}(\mathcal{T})} D(\ell), \qquad D(\ell) \triangleq \sum_{\mathbf{x} \in S_\ell} \|\mathbf{x} - \hat{\boldsymbol{\mu}}_\ell\|_2^2 = \sum_{\mathbf{x} \in S_\ell} \|\mathbf{x} - \boldsymbol{\mu}_\ell\|_2^2 + |S_\ell|\,\|\boldsymbol{\mu}_\ell - \hat{\boldsymbol{\mu}}_\ell\|_2^2$$
  *(Any $L_\infty$ error bound is enforced strictly as a hard pre-pruning leaf-splitting criterion, NEVER inserted into the additive BFOS sum!)*
- **Strictly Additive, 100%-Billed Rate Functional:**
  $$R(\mathcal{T}) = \sum_{v \in \mathcal{I}(\mathcal{T})} \big(1 + B_{\text{type}} + B(H_v) + B_{\text{int\_meta}}(v)\big) + \sum_{\ell \in \mathcal{L}(\mathcal{T})} \big(1 + B_{\text{leaf}}(\ell)\big)$$
  - $B_{\text{int\_meta}}(v)$ explicitly bills **every** internal-node metadata bit stored: $0\text{ bits}$ in compact query-only trees; $+2 N b_{\text{aabb}} + \lceil\log_2 M\rceil$ when internal AABBs and point counts are retained for range pruning; $+N b_\mu$ if closed-loop internal centroids are retained for progressive LOD.
  - $B_{\text{leaf}}(\ell) = N b_\mu + \lceil\log_2 M\rceil + B_{\text{cov}}(\ell) + B_{\text{res}}(\ell)$, where $B_{\text{res}}(\ell)$ is the optional independent per-leaf lossless residual block bit-length (plus $|S_\ell|\log_2(M/|S_\ell|)$ in indexed point-sequence mode).
  - **Bellman Decomposability Prohibition:** Preorder-leaf DPCM ($\boldsymbol{\mu}_k - \hat{\boldsymbol{\mu}}_{k-1}$) and cross-subtree adaptive entropy models are **strictly prohibited** inside BFOS DP (they couple left/right subtrees and invalidate Bellman optimality).
- **Theorem 4.1 (Exact Bottom-Up Optimal Pruning via Direct Cost Test):** Given full tree $\mathcal{T}_0$ and $\lambda > 0$, post-order dynamic programming finds $\mathcal{T}^* = \arg\min_{\mathcal{T} \preceq \mathcal{T}_0} [D(\mathcal{T}) + \lambda R(\mathcal{T})]$ exactly in $O(|\mathcal{T}_0|)$ time. At internal node $v$:
  $$J_{\text{leaf}}(v) = D(v) + \lambda\big(1 + B_{\text{leaf}}(v)\big), \qquad J_{\text{split}}(v) = \lambda\big(1 + B_{\text{type}} + B(H_v) + B_{\text{int\_meta}}(v)\big) + J^*(\mathcal{T}_L^*) + J^*(\mathcal{T}_R^*)$$
  **Prune $v$ into a leaf iff $J_{\text{leaf}}(v) \le J_{\text{split}}(v)$** (NEVER divide by $\Delta R(v)$!). When local lossless residual coding yields $\Delta R(v) \le 0$ alongside $\Delta D(v) > 0$, the direct cost test retains the strictly superior split cleanly with zero sign inversion and zero division by zero. *(Empirically verified against exhaustive brute-force enumeration across all 677 pruned subtrees including negative-$\Delta R$ nodes!)*
- **Exact Query Complexity & $\alpha$-Balance Height Bound:** Enforcing $\min(|S_v^-|, |S_v^+|) \ge \alpha |S_v|$ ($\alpha \in (0, \frac{1}{2}]$) bounds pruned tree height strictly by:
  $$h(\mathcal{T}_N^*) \le \min\!\Big(K - 1,\; \left\lfloor \log_{1/(1-\alpha)} M \right\rfloor\Big)$$
  Yielding worst-case $O(\log M)$ query depth under $\alpha$-balance and $O(\log K)$ on balanced pruned trees, with expected leaf depth $\bar{d} = \sum_{\ell} p_\ell d_\ell$ (note: expected tree depth, NOT Shannon optimal prefix-code length for arbitrary unbalanced geometric splits).

---

### 6.3 Information-Theoretic Incompressibility Floor & Intrinsic-Dimension Scaling (Theorem 4.2)

> **Anti-Hallucination Compression Law:** *VUX-BSP NEVER claims universal compression of arbitrary high-dimensional data. Achievable compression is strictly bounded by Shannon source coding and intrinsic manifold dimensionality $d_{\text{eff}}$ versus ambient dimension $N$.*

Let $\mathbf{X} \in \mathbb{R}^N$ be quantized to total MSE $D_{\text{tot}} = N D_0$ with per-coordinate relative RMS error $\varepsilon = \sqrt{D_0}/\sigma \in (0, 1)$:

1. **Incompressibility Floor for i.i.d. Full-Rank Noise:**
   - *Isotropic Gaussian $\mathcal{N}(\mathbf{0}, \sigma^2 I_N)$:* Exact Shannon R-D function $R_{\text{Gauss}}(D_{\text{tot}}) = \frac{N}{2}\log_2(\sigma^2 / D_0) = N\log_2(1/\varepsilon)\text{ bits/vec}$. At $N = 64, \varepsilon = 0.5$: $R_{\text{Gauss}} = \mathbf{64.00\text{ bits/vec}} \implies K \ge \mathbf{2^{64}} \approx 1.84 \times 10^{19}$ leaves.
   - *i.i.d. Uniform $\operatorname{Unif}([-a, a]^N)$:* Shannon Lower Bound $R_{\text{Unif}}(D_{\text{tot}}) \ge \frac{N}{2}\log_2\!\big(\frac{6}{\pi e}\cdot\frac{\sigma^2}{D_0}\big) \approx N\log_2(1/\varepsilon) - 0.254644 N\text{ bits/vec}$. At $N = 64, \varepsilon = 0.5$: $R_{\text{Unif}} \ge \mathbf{47.7047\text{ bits/vec}} \implies K \ge \mathbf{2^{47.70}} \approx 2.30 \times 10^{14}$ leaves.
   No tree or codec can compress i.i.d. noise below these floors; when empirical entropy approaches full rank, Theorem 4.1 automatically triggers axis-aligned fallback or flags the stream as incompressible.
2. **Intrinsic-Dimension Scaling ($d_{\text{eff}} \ll N$):** On anisotropic covariance spectra (Kolmogorov Reverse Water-Filling) or smooth compact $d_{\text{eff}}$-manifolds $\mathcal{M} \subset \mathbb{R}^N$, oblique PCA / sparse hyperplanes align with local tangent spaces $T_{\boldsymbol{\mu}}\mathcal{M}$ (Dasgupta & Freund, 2008; Verma et al., 2009), yielding covering count $K(\varepsilon) = \Theta(\operatorname{Vol}_{d_{\text{eff}}}(\mathcal{M})\cdot \varepsilon^{-d_{\text{eff}}})$ and per-point rate $r_{\text{pt}} = O(d_{\text{eff}}\log_2(1/\varepsilon))$.
3. **Corrected Net Compression Ratio Condition:** Given uncompressed dataset size $M N b_0$ bits and compressed tree size $R(\mathcal{T}^*) \approx K(B_{\text{node}} + B_{\text{leaf}}) + M r_{\text{pt}}$, net compression $\rho = M N b_0 / R(\mathcal{T}^*) > 1$ holds iff $r_{\text{pt}} < N b_0$ and:
   $$M > K \cdot \frac{B_{\text{node}} + B_{\text{leaf}}}{N b_0 - r_{\text{pt}}}$$

---

### 6.4 Rank-Revealing Stiefel Manifold Geodesic Factorization (Theorem 4.3)

To smoothly rotate hidden dimensions $4\dots N$ into the 3D viewport without metric distortion, evolve the orthonormal 3-frame $Y(t) = \mathbf{U}_3(t)^\top \in V_3(\mathbb{R}^N) = \{Y \in \mathbb{R}^{N \times 3} : Y^\top Y = I_3\}$ along an exact $SO(N)$ geodesic for **ALL $N \ge 3$** (including $N = 3, 4, 5$!) and **ALL tangent ranks $r \in \{0, 1, 2, 3\}$**:

1. **Skew-Symmetrize In-Viewport Spin:** $\mathbf{B} = \frac{1}{2}(Y_0^\top \Delta - \Delta^\top Y_0) \in \mathfrak{so}(3)$.
2. **Kahan-Parlett Twice-Orthogonalized Normal Component (Eliminates FP32/Q16 Drift):**
   $$\Delta_\perp^{(1)} = \Delta - Y_0(Y_0^\top \Delta), \qquad \Delta_\perp = \Delta_\perp^{(1)} - Y_0(Y_0^\top \Delta_\perp^{(1)})$$
3. **Rank-Revealing Thin SVD / Pivoted QR:** Compute thin SVD $\Delta_\perp = U \Sigma V^\top$ and retain strictly the $r \le \min(3, N - 3)$ columns with $\sigma_j > \varepsilon_{\text{rank}} = 10^{-12}\max(10^{-300}, \|\Delta\|_F)$ (preserving tiny slow-motion tangents such as $\|\Delta\|_F = 10^{-13}$ over $t = 10^{13}$ while cleanly collapsing genuine pure-3D spins). Re-orthogonalize $Q_r = U_{:,1:r}$ against $Y_0$ and via reduced QR so $Q_r^\top Y_0 = \mathbf{0}_{r \times 3}$ and $Q_r^\top Q_r = I_r$ unconditionally (zero MGS `0/0 = NaN`!), and set $R_r = Q_r^\top \Delta_\perp \in \mathbb{R}^{r \times 3}$.
4. **$(3+r)\times(3+r)$ Exact Matrix Exponential + Polar Re-Orthonormalization:**
   Form $W = [Y_0, Q_r] \in \mathbb{R}^{N \times (3+r)}$ (satisfying $W^\top W = I_{3+r}$ unconditionally!) and $M = \begin{pmatrix} \mathbf{B} & -R_r^\top \\ R_r & \mathbf{0}_{r \times r} \end{pmatrix} \in \mathfrak{so}(3 + r)$ (collapsing cleanly to $3 \times 3$ `exp(t B)` when $r = 0$, including $N = 3$!). Since $(-W M W^\top)^k W = (-1)^k W M^k$ holds identically for all $k \ge 1$:
   $$Y(t) = W \exp(t M)\begin{pmatrix} I_3 \\ \mathbf{0}_{r \times 3} \end{pmatrix}, \qquad Y(t) \leftarrow Y(t)\big(Y(t)^\top Y(t)\big)^{-1/2} \text{ if } \|Y^\top Y - I_3\|_F > 10^{-14}$$
   Complexity: $O(N)$ vs. $O(N^3)$. *(Empirically verified across $N \in \{3, 4, 5, 6, 16, 32\}$, $r \in \{0, 1, 2, 3\}$, noisy perturbations, and tiny-tangent $\|\Delta\| = 10^{-13}, t = 10^{13}$: $\|W^\top W - I_{3+r}\|_F \le 1.1 \times 10^{-15}$, $\|Y_{\text{fast}} - Y_{\text{full}}\|_F \le 2.3 \times 10^{-15}$, $\|Y^\top Y - I_3\|_F \le 2.5 \times 10^{-15}$.)*

---

### 6.5 Analytical OKLCH Smooth Gamut Cylinder & Non-Saturating Algebraic Bijection

Let $\mathbf{z} = \mathbf{V}_\perp(\mathbf{x} - \bar{\mathbf{x}})$ be residual coordinates orthogonal to $\mathbf{U}_3$.

1. **Non-Saturating Algebraic Bijection (Replaces `tanh`/`artanh`, Q16.16 Invertible):**
   For normalized coordinate $u = (z - \mu)/s \in \mathbb{R}$:
   $$\phi(u) = \frac{1}{2}\left(1 + \frac{u}{1 + |u|}\right) \in (0, 1), \qquad \phi^{-1}(v) = \frac{2v - 1}{1 - |2v - 1|}$$
   Unlike $\tanh(20) \equiv 1.0 \implies \operatorname{artanh}(1) = \text{Inf}$, $\phi(u)$ never saturates to $1.0$ even at $|u| = 10^6$ ($\phi(10^6) = 0.9999995$, round-trip relative error $4.99 \times 10^{-11}$!) and requires zero transcendental functions.
2. **Guaranteed sRGB-Inscribed Analytical OKLCH Gamut Cylinder (Cusp-Free, $C^\infty$, 100% In-Gamut):**
   Because the exact sRGB OKLCH boundary $C_{\max}(L, H)$ has sharp non-smooth ridge cusps (e.g., at the sRGB red primary $L = 0.628, H = 29.23^\circ$, $\partial_H C_{\max}$ jumps from $+0.0487$ to $-0.4482$), VectorUX maps chromatic dimensions $(z_4, z_5, z_6)$ into a **guaranteed strictly interior, $C^\infty$, hue-symmetric sRGB-inscribed analytical cylinder**:
   $$L \in [0.35, 0.80], \qquad C_{\text{env}}(L) = 0.08 \sin\!\left(\frac{\pi(L - 0.15)}{0.80}\right), \qquad C = C_{\text{env}}(L) \cdot \phi(u_5), \qquad H \in [0, 2\pi)$$
   - *Empirical Gamut Proof:* Exhaustive sweep of the Ottosson (2020) OKLCH $\to$ linear sRGB transform across $65,160$ $(L, H)$ pairs proves that the tightest sRGB-inscribed constant for $\sin(\pi(L - 0.15)/0.80)$ over $L \in [0.35, 0.80]$ is $C_0^* = 0.081749$ (at cyan $L = 0.41, R_{\text{lin}} = 0$; an unverified $0.11$ constant escapes sRGB to $R_{\text{lin}} = -0.0308$). Choosing **$C_0 = 0.08 < C_0^*$** guarantees **100% linear sRGB $\in [0.00130, 0.71043] \subset (0, 1)^3$**, $\partial_H C_{\text{env}} \equiv 0$ (zero cusps), and exact invertibility.
   - *Class 0 / 1A Monochrome Fallback:* When $b_L = 1$, chroma collapses cleanly to $C \equiv 0$ and luminance $L$ maps through the exact multi-level Bayer dithering operator (Section 2.3).
   - *Exact OKLCH $\to$ Linear sRGB Matrices (Ottosson, 2020):* $a = C\cos H, \; b = C\sin H$, $(l', m', s')^\top = M_1 (L, a, b)^\top$, $(l, m, s) = ((l')^3, (m')^3, (s')^3)$, $(R_{\text{lin}}, G_{\text{lin}}, B_{\text{lin}})^\top = M_2(l, m, s)^\top$, where $M_1, M_2$ are the canonical Ottosson matrices.
3. **Superquadric Morphological Encoding (Dims 7–9):** Leaf semi-axes $(a_1, a_2, a_3)$ encode projected leaf standard deviations; shape exponents $\varepsilon_1, \varepsilon_2 \in [0.2, 2.0]$ use log-uniform $\varepsilon_i = 0.2 \cdot 10^{\phi(u)}$ (convex zero-overshoot regime). Exact machine queries ALWAYS run on $\mathcal{T}_N$, never by inverting display pixels.

---

### 6.6 Tier 2 3D Render BSP ($\mathcal{T}_{3\text{D}}$): Painter's Order, Coplanar Fix & Dynamic 60 FPS Architecture

#### Theorem 4.4 (Exact Z-Buffer-Free 3D Visibility Ordering in $\Theta(|\mathcal{T}_{3\text{D}}|)$)
Let $\mathcal{T}_{3\text{D}}$ partition 3D scene geometry along planes $P_v = (\mathbf{n}_v, d_v)$ ($s_v(\mathbf{e}) = \mathbf{n}_v^\top \mathbf{e} - d_v$). For any eyepoint $\mathbf{e} \in \mathbb{R}^3$, define **iterative explicit-stack Back-to-Front traversal** (bounded stack depth $h_{\text{render}} \le 64$, consuming $\le 512\text{ B}$ SRAM):
- If $s_v(\mathbf{e}) > 0$: traverse $\mathcal{T}_v^-$, emit $\mathcal{C}_v$, traverse $\mathcal{T}_v^+$.
- If $s_v(\mathbf{e}) < 0$: traverse $\mathcal{T}_v^+$, emit $\mathcal{C}_v$, traverse $\mathcal{T}_v^-$.
- **If $s_v(\mathbf{e}) = 0$ (Coplanar Emission Fix):** traverse $\mathcal{T}_v^-$, **explicitly emit $\mathcal{C}_v$**, traverse $\mathcal{T}_v^+$ (only zero-thickness 2D planar polygons viewed edge-on may opt into edge-on cull; finite-thickness 3D UI slabs, `<hr>` bars, borders, and SDF cells are NEVER dropped!).

Reversing child order yields exact Front-to-Back traversal for Class 2 analytical hidden-line clipping. Proof by ray-plane crossing monotonicity: any ray $R(\tau) = \mathbf{e} + \tau\mathbf{d}$ hitting $A \subset H_v^-$ ($\tau_A$) and $B \subset H_v^+$ ($\tau_B$) when $s_v(\mathbf{e}) > 0$ crosses $P_v$ uniquely at $\tau^* \in [\tau_B, \tau_A]$, guaranteeing $A$ can never occlude $\mathcal{C}_v$ or $B$. $\blacksquare$

**Critical Architectural Guarantees for $\mathcal{T}_{3\text{D}}$:**
1. **Projection Separation Theorem ($N > 3$ vs. $N = 3$):** An $N$-D hyperplane $(\mathbf{n}_v, d_v)$ separates projected 3D polytopes under $\mathbf{U}_3$ **iff** $\mathbf{n}_v \in \operatorname{rowspan}(\mathbf{U}_3)$. For $N > 3$, $\mathcal{T}_N$ handles $N$-D compression/querying while $\mathcal{T}_{3\text{D}}$ independently partitions the $K$ projected 3D leaf superquadrics in $O(K\log K)$ time (providing a surjective 3D-cell-to-$N$-D-leaf LOD map, NOT a false 1-to-1 overlapping projection).
2. **Curved 3D SDF Handling via Convex Bounding Slabs / Portals (Zero False Cap Artifacts):** Curved or $s_{\min}$-blended SDFs (torus hue rings, beveled glyphs, superquadrics) are enclosed in tight convex polytope portal cells. When a splitting plane $P_v$ intersects a curved SDF's bounding polytope, the polytope splits into two open half-space depth intervals $[t_{\text{enter}}, t_{\text{exit}}]$; raymarching evaluates the SDF strictly over each portal interval **without** treating $P_v$ as a solid CSG cap!
3. **Two-Level Static-Backdrop + Dynamic-Object 60 FPS Architecture:** Static layout panels reside in a pre-built Static Render BSP $\mathcal{T}_{3\text{D}}^{\text{static}}$; per-frame animated/dragged widgets (springs, popovers, `<dialog>`) are inserted as convex bounding slabs into their containing static leaf cells each frame in $O(n_{\text{dyn}}\log|\mathcal{T}_{\text{static}}|)$ time (with local mini-BSP sorting when multiple dynamic slabs share a leaf)—eliminating $50\text{ ms}$ full-tree rebuilds and $O(|T_1|\cdot|T_2|)$ Naylor CSG merges during 60 FPS animation!

---

## 7. 3D Native UI Kinematics & Continuous Vector Field Dynamics

### 7.1 Exact 3-Branch Closed-Form Spring-Damper ODE & Smooth Lyapunov $T_{\text{settle}}$ (Theorem 5.1)

Displacement $\mathbf{u}(t) = \mathbf{x}(t) - \mathbf{x}^*$ evolves under $\ddot{\mathbf{u}} + 2\zeta\omega_0 \dot{\mathbf{u}} + \omega_0^2 \mathbf{u} = \mathbf{0}$ ($\omega_0 = \sqrt{k/m} > 0, \; \zeta = c/(2\sqrt{mk}) \ge 0, \; t \ge 0$).

#### Unified $C^\infty$ Lyapunov Settling Time (Continuous Across $\zeta = 1$, $= 0$ at Rest, Bounds Position AND Velocity)
For dimensionless state $\mathbf{y} = (\mathbf{u}, \dot{\mathbf{u}}/\omega_0)^\top$, the Lyapunov quadratic $V(\mathbf{y}) = \mathbf{y}^\top P \mathbf{y}$ with $P = \begin{pmatrix} 1 + 2\zeta\delta & \delta \\ \delta & 1 \end{pmatrix}$ and $\delta(\zeta) = \frac{\zeta}{1 + \zeta^2}$ (evaluated overflow-safely via $\zeta^{-1}/(1 + \zeta^{-2})$ for $\zeta > 10^8$) satisfies the exact identity $-(A^\top P + PA) = 2\omega_0 \operatorname{diag}(\delta, 2\zeta - \delta) \succeq 2\omega_0 \delta I_2$, giving strictly $C^\infty$ guaranteed decay rate $\gamma(\zeta) = \delta / \lambda_{\max}(P) > 0$ for **all** $\zeta \in (0, \infty)$!
Set $\epsilon_{\text{eff}} = \min(\epsilon_{\text{pos}}, \epsilon_{\text{vel}}/\omega_0)$ and $E_0 = \sqrt{V(\mathbf{y}(0))/\lambda_{\min}(P)}$:
- If $\zeta = 0$: $T_{\text{settle}} = +\infty$ (explicit cyclic animation only).
- If $\mathbf{u}_0 = \mathbf{v}_0 = \mathbf{0}$ or $E_0 \le \epsilon_{\text{eff}}$: **$T_{\text{settle}} = 0$** (zero `ln(0)` crash!).
- Otherwise: $T_{\text{settle}} = \frac{1}{\omega_0 \gamma(\zeta)}\ln(E_0 / \epsilon_{\text{eff}})$.
Guarantees BOTH $\|\mathbf{u}(t)\|_2 \le \epsilon_{\text{pos}}$ AND $\|\dot{\mathbf{u}}(t)\|_2 \le \epsilon_{\text{vel}}$ for ALL $t \ge T_{\text{settle}}$ (eliminating the $34.5\times$ stiff-spring velocity snap and the $\zeta \to 1^\pm$ jump!).

#### 3 Mutually Exclusive Closed-Form Branches (Zero Unreachable Dead Branch, Zero $\omega_0^2$ Overflow, Zero Cancellation)
Boundary guards: if $t \le 0$ return $(\mathbf{u}_0, \mathbf{v}_0)$; if $\mathbf{u}_0 = \mathbf{v}_0 = \mathbf{0}$ or ($\zeta > 0$ and $(t = +\infty \lor t \ge T_{\text{settle}})$) return $(\mathbf{0}, \mathbf{0})$. Define dimensionless $\tau = \omega_0 t$, $\alpha t = \zeta\tau$, and overflow-safe $\sigma t^2 = \tau^2(1 - \zeta)(1 + \zeta)$ (or $-(\tau s)^2$ with $s = \zeta\sqrt{(1-\zeta^{-1})(1+\zeta^{-1})}$ for $\zeta > 10^8$):
1. **Branch 1 — Near-Critical & Exact Critical ($|\sigma t^2| \le 10^{-3}$, covers $\zeta = 1$ identically; Dimensionless — Zero $\omega_0^2$ Overflow!):**
   $$c_0 = 1 - \frac{\sigma t^2}{2} + \frac{(\sigma t^2)^2}{24} - \frac{(\sigma t^2)^3}{720}, \qquad \tilde{s}_1 = (\omega_0 t)\!\left(1 - \frac{\sigma t^2}{6} + \frac{(\sigma t^2)^2}{120} - \frac{(\sigma t^2)^3}{5040}\right)$$
   $$\mathbf{u}(t) = e^{-\alpha t}\!\left[\mathbf{u}_0 c_0 + \left(\frac{\mathbf{v}_0}{\omega_0} + \zeta\mathbf{u}_0\right)\tilde{s}_1\right], \qquad \dot{\mathbf{u}}(t) = e^{-\alpha t}\!\left[\mathbf{v}_0 c_0 - \big(\zeta\mathbf{v}_0 + \omega_0\mathbf{u}_0\big)\tilde{s}_1\right]$$
   *(Truncation error $< 2.5 \times 10^{-17}$; zero $\omega_0^2$ factor—verified exact at $\omega_0 = 10^{160}, \zeta = 1.0, t = 10^{-160}$!)*
2. **Branch 2 — Underdamped ($0 \le \zeta < 1$, $|\sigma t^2| > 10^{-3}$):** $\tilde{q} = \sqrt{(1-\zeta)(1+\zeta)}$, $\omega_d t = \tau\tilde{q}$; $\mathbf{u} = e^{-\alpha t}[\mathbf{u}_0\cos(\omega_d t) + \frac{\mathbf{v}_0/\omega_0 + \zeta\mathbf{u}_0}{\tilde{q}}\sin(\omega_d t)]$, $\dot{\mathbf{u}} = e^{-\alpha t}[\mathbf{v}_0\cos(\omega_d t) - \frac{\zeta\mathbf{v}_0 + \omega_0\mathbf{u}_0}{\tilde{q}}\sin(\omega_d t)]$.
3. **Branch 3 — Overdamped (ALL $\zeta > 1$, $|\sigma t^2| > 10^{-3}$ — Overflow-Safe & Cancellation-Free `expm1` Form, No Early-Time Shortcut):**
   Let $s = \sqrt{(\zeta - 1)(\zeta + 1)}$ (for $\zeta \le 10^8$) or $s = \zeta\sqrt{(1 - \zeta^{-1})(1 + \zeta^{-1})}$ (for $\zeta > 10^8$), $z_+ = \zeta + s$, slow exponent $r_1 t = -\tau / z_+$ (**NEVER** $\omega_0^2 / r_2$!), and $\omega_h t = \tau s$. Using $z_+ = 2s + z_+^{-1}$ and $1 + \operatorname{expm1}(-2\omega_h t) = e^{-2\omega_h t}$:
   $$\mathbf{u}(t) = e^{r_1 t}\left[\mathbf{u}_0 - \frac{\operatorname{expm1}(-2\omega_h t)}{2 s}\left(\frac{\mathbf{v}_0}{\omega_0} + \frac{\mathbf{u}_0}{z_+}\right)\right], \qquad \dot{\mathbf{u}}(t) = e^{r_1 t}\left[e^{-2\omega_h t}\mathbf{v}_0 + \frac{\operatorname{expm1}(-2\omega_h t)}{2 s}\left(\omega_0\mathbf{u}_0 + \frac{\mathbf{v}_0}{z_+}\right)\right]$$
   *(Verified vs. 60-digit Decimal oracle across $\zeta = 1 + 10^{-8}, t = 224.7$ [`rel_err` $\le 3.62 \times 10^{-14}$], high-$\zeta$ early transients $\zeta = 10^9, v_0 = 10, t \in \{10^{-12}, 10^{-9}\}$ [`rel_err` $\le 1.64 \times 10^{-16}$], and $\omega_0 = 10^{160}, \zeta = 10^{160}, t = +\infty$!)*
4. **Class 0 / 1A Integer Q16.16 Spring Stepper (Zero Transcendentals & Deterministic Deadband Snap):** Precompute the dimensionless $2 \times 2$ state-transition matrix $\Phi(\Delta t) = \exp(\Delta t A_{\text{dim}})$ in Q2.30 (`i32` entries in $[-1, 1]$) for fixed frame period $\Delta t$; advance $(u_n, y_n = v_n/\omega_0)$ per tick using 4 `i64` multiplies + RNE shift (`>> 30`). To eliminate 1-LSB fixed-point limit-cycle oscillation near rest, enforce an explicit integer tick snap cap $N_{\text{settle}} = \lceil T_{\text{settle}} / \Delta t \rceil$, snapping $(u_n, y_n) \leftarrow (0, 0)$ deterministically for all $n \ge N_{\text{settle}}$. *(Verified over 60 ticks + $N_{\text{settle}}$ snap: max drift $= 3.04 \times 10^{-5}$, exact `(0, 0)` final state.)*

---

### 7.2 Regularized Analytical Vector Fields, Differential Operators & Stagnation-Guarded RK4 (Theorem 5.2)

- **Regularized Primitives:** Plummer spatial gravity well $\mathbf{F}_{\text{grav},i}(\mathbf{p}) = -g_i\mathbf{r}/(\|\mathbf{r}\|_2^2 + r_0^2)^{3/2}$ ($\nabla\times \equiv \mathbf{0}$, $\nabla\cdot = -3g_i r_0^2/(\|\mathbf{r}\|_2^2+r_0^2)^{5/2}$); Lamb-Oseen solenoidal vortex $\mathbf{F}_{\text{vortex}}(\mathbf{p}) = \frac{\Gamma}{2\pi}\frac{\hat{\boldsymbol{\omega}}\times\mathbf{r}}{\|\mathbf{r}_\perp\|_2^2 + r_0^2}$ ($\nabla\cdot \equiv 0$, $\nabla\times = \frac{\Gamma}{\pi}\frac{r_0^2}{(\|\mathbf{r}_\perp\|_2^2 + r_0^2)^2}\hat{\boldsymbol{\omega}}$); compactly supported $C^2$ Wendland cursor focus gravity $\psi(u) = \max(1-u, 0)^3(1+3u)$.
- **Differential Operators ($\nabla\cdot, \nabla\times$) Optimal Finite-Difference Step $h$:**
  - `f64` (relative floating-point spacing): $h = \epsilon_{\text{f64}}^{1/3}\max(1, \|\mathbf{p}\|_\infty) \approx 4.81 \times 10^{-6}\max(1, \|\mathbf{p}\|_\infty)$.
  - **Q16.16 (uniform absolute spacing — FIXED):** Strictly **fixed constant $h = 2^{-6}$** (NO $\max(1, \|\mathbf{p}\|_\infty)$ scaling! Verified at $x = 1000$ on $\sin(x)$: error $= 1.21 \times 10^{-4}$ vs. $0.5594$ broken scaled step!).
- **All-Stage Stagnation-Guarded RK4 & Non-Circular Adaptive Trial-Step Loop (Theorem 5.2):**
  Define safe unit tangent $\mathbf{V}_{\text{safe}}(\mathbf{q}) = \mathbf{F}(\mathbf{q})/\|\mathbf{F}(\mathbf{q})\|_2$ if $\|\mathbf{F}(\mathbf{q})\|_2 \ge \varepsilon_F$ else `STAGNATION_STOP`. Check `STAGNATION_STOP` inside **all four RK4 stages** ($\mathbf{k}_1, \mathbf{k}_2, \mathbf{k}_3, \mathbf{k}_4$): if any intermediate stage lands inside a singular/stagnation well (e.g., Plummer origin at stage 2), terminate the streamline cleanly at that stage position with zero `NaN`!
  - *Non-Circular Adaptive Step Control:* Given trial step $h_{\text{try}}$, compute $\mathbf{k}_1\dots\mathbf{k}_4$, local Lipschitz estimate $L_{\text{loc}} = \max(\frac{\|\mathbf{k}_2-\mathbf{k}_1\|_2}{h_{\text{try}}/2}, \frac{\|\mathbf{k}_4-\mathbf{k}_1\|_2}{h_{\text{try}}})$, and curvature $\|\hat{\mathbf{a}}\|_2 = \|\mathbf{k}_4-\mathbf{k}_1\|_2 / h_{\text{try}}$. Accept iff $h_{\text{try}} L_{\text{loc}} \le 2.5$ (inside RK4 stability boundary $2.78529$ / $2\sqrt{2}$) AND $\frac{h_{\text{try}}^2}{8}\|\hat{\mathbf{a}}\|_2 \le \frac{1}{2}\delta_D$; else halve $h_{\text{try}}$ and retry (max 8 retries). Convert accepted steps into exact $C^1$ Cubic Bézier Hermite spans $\mathbf{Q}_1 = \mathbf{p}_n + \frac{h}{3}\mathbf{v}_n, \; \mathbf{Q}_2 = \mathbf{p}_{n+1} - \frac{h}{3}\mathbf{v}_{n+1}$. *(Verified empirical order $p = 3.9605 \in [3.95, 4.05]$.)*

---

## 8. Complete 2026 WHATWG HTML Living Standard Gap Analysis & Scope Contracts

### 8.1 Normative Inventory & 2025/2026 Interactive API Assignments

- **Pinned Normative Snapshot:** `2026-11-27` WHATWG HTML Living Standard (`whatwg_html_elements.json`): **115 concrete named elements + 1 `autonomous-custom-element` = 116 elements** + **22 `<input>` type states** = **138 element/control specifications**.
- **Explicit Exclusion of Non-Normative WICG Incubating Elements:** Incubating browser proposals not yet normative in WHATWG `#elements-3` (e.g., `<geolocation>`, `<fencedframe>`) are explicitly out of Phase 1/2 core parity scope and may register cleanly via `autonomous-custom-element`.
- **2025/2026 Non-Tag Interactive HTML Specifications (Explicitly Assigned):**
  1. Customized built-in elements (`is="..."`) $\to$ **W1**.
  2. Popover API (`popover`, `popovertarget`, `popovertargetaction`) $\to$ **W4** (Top-Layer BSP slab).
  3. Invoker Commands API (`command`, `commandfor`) $\to$ **W4**.
  4. `contenteditable` (rich inline vector piece-table editing) $\to$ **W3 + W4**.
  5. `<input type="checkbox" switch>` (3D sliding capsule toggle SDF) $\to$ **W4**.
  6. HTML Drag-and-Drop (`draggable`) $\to$ **W4**.
  7. `HTMLMediaElement` playback state machine (+ visual-only fallback on DAC-absent Class 0/1A/1B hosts) $\to$ **W5**.

---

### 8.2 Disjoint 5-Workstream Partition ($\bigsqcup_{k=1}^5 W_k = \text{HTML}_{116}$)

| Workstream | Exact Disjoint Tag Inventory (Verified Count) | Core 3D Vector Equation & BSP Contract |
|---|---|---|
| **W1: Runtime, Styling, Templates & Custom Elements** | `html`, `head`, `title`, `base`, `link`, `meta`, `style`, `script`, `noscript`, `template`, `slot`, `autonomous-custom-element` **(12)** + `is="..."` | Compiles `<style>` to parametric SDF/material constraints; immutable equation-DAG sharing for `<template>`/`<slot>`; deterministic script ticks; author-defined SDF/Bézier custom elements. |
| **W2: Spatial Layout, Landmarks, Lists & Tables** | `body`, `article`, `section`, `nav`, `aside`, `header`, `footer`, `main`, `address`, `hgroup`, `search`, `h1`–`h6`, `div`, `p`, `hr`, `pre`, `blockquote`, `ol`, `ul`, `menu`, `li`, `dl`, `dt`, `dd`, `figure`, `figcaption`, `table`, `caption`, `colgroup`, `col`, `tbody`, `thead`, `tfoot`, `tr`, `td`, `th` **(41)** | 3D volumetric Flexbox/Grid/Flow solver; `sdRoundBox` panels; analytical list markers; decoupled `<table>` Fenwick/prefix-sum virtual layout + optional Tier 1 Duty B data analytics. |
| **W3: Dual-Mode Typography, Inline, BiDi & Ruby** | `a`, `em`, `strong`, `small`, `s`, `cite`, `q`, `dfn`, `abbr`, `data`, `time`, `code`, `var`, `samp`, `kbd`, `sub`, `sup`, `i`, `b`, `u`, `mark`, `span`, `bdi`, `bdo`, `br`, `wbr`, `ruby`, `rt`, `rp`, `ins`, `del` **(31)** + `contenteditable` text engine | Zero OS fonts. Dual-Mode VUX-FONT (single-stroke Minkowski + closed-contour multi-master Bézier outlines), UAX #9 BiDi, UAX #29 graphemes, Tier-1 RTL/CJK packs, Ruby geometry. |
| **W4: Interactive Controls, Forms, Top-Layer & 22 `<input>` States** | `form`, `label`, `input`, `button`, `select`, `selectedcontent`, `datalist`, `optgroup`, `option`, `textarea`, `output`, `progress`, `meter`, `fieldset`, `legend`, `details`, `summary`, `dialog` **(18)** + **22 `<input>` states** (`hidden`, `text`, `search`, `tel`, `url`, `email`, `password`, `date`, `month`, `week`, `time`, `datetime-local`, `number`, `range`, `color`, `checkbox` (+ `switch`), `radio`, `file`, `submit`, `image`, `reset`, `button`) **(40 specs)** + `popover`, `commandfor`, `draggable` | Pure 3D SDF finite-state machines; Top-Layer BSP `<dialog>`/`popover`; WHATWG semantic DOM-cloning `<selectedcontent>`; OKLCH 3D color picker; ISO-8601 parametric calendar/clock; sandboxed `<input type="file">` bridge. |
| **W5: Media, Foreign Vector Namespaces & Portals** | `picture`, `source`, `img`, `iframe`, `embed`, `object`, `video`, `audio`, `track`, `map`, `area`, `canvas`, `svg`, `math` **(14)** + `HTMLMediaElement` | Unified Equation IR for SVG 2.0 Core (26 tags) & MathML Core (28 tags); bounded command-ring `<canvas>`; `.vux-img`/`.vux-vid` + ingestion vectorizer; depth-capped dynamic 3D `<iframe>` portals. |

**Verified Partition Checksum:** $12 + 41 + 31 + 18 + 14 = \mathbf{116}$ unique elements + $\mathbf{22}$ `<input>` states $= \mathbf{138}$ specs (programmatically verified against `whatwg_html_elements.json`: 0 omissions, 0 overlaps).

---

### 8.3 Eliminating the 10 Hardest Raster-Trap & OS-Widget-Trap Constructs (Explicit Boundary Contracts)

1. **`<img>` & `<picture>` (`<source>`, `<map>`, `<area>`):** Native assets use pure vector/SDF `.vux-img` (`<source media>` adapts LOD across display classes; `<map>`/`<area>` compile to analytical hit-test predicates). External legacy raster images are NEVER admitted as runtime pixel textures; an explicit **offline/ingestion Oblique-BSP / Quadtree Region Vectorizer** converts them into convex polygons with affine OKLCH color planes pruned via BFOS.
   - *Honest Photographic Fidelity Boundary:* Natural high-frequency stochastic photography incurs higher equation complexity per bit than AVIF/WebP and exhibits piecewise-polynomial stylization at $1000\times$ zoom; VectorUX optimizes for resolution-independent UI, technical diagrams, schematics, illustrations, and rate-distortion data fields rather than replacing lossy camera photo codecs.
2. **`<video>` (`<source>`, `<track>`):** Native `.vux-vid` encodes temporal parametric control-point splines $\mathbf{P}_i(\tau)$, affine BSP leaf color trajectories, and centroid-aligned OT SDF morphing (Section 4.3.8, NEVER raw linear SDF blending!) with WebVTT `<track>` rendered via W3 typography. Legacy external pixel video passes strictly through an **offline/ingestion temporal BSP/quadtree vectorizer**.
   - *Honest Live-Action Video Boundary:* Identical to `<img>`, VectorUX does not claim online real-time vectorization of HD natural camera video within $16.67\text{ ms}$ or higher perceptual photo-compression than AV1; native `.vux-vid` targets resolution-independent vector motion graphics, UI animations, technical simulations, and scientific visualizations.
3. **`<audio>`:** 100% W4 3D SDF playback deck + live analytical spline waveform scope from PCM/FFT frames; conforms to `HTMLMediaElement` state machine with deterministic silent/visual-only timeline progression on DAC-absent Class 0/1A/1B hosts.
4. **`<canvas>` (`VuxEquationCanvas`):** Implements the vector 2D path/transform/text API backed by a **bounded Command Ring Buffer** (default cap $C_{\max} = 65,536$ primitives). Full-viewport `clearRect` resets the ring head in **$O(1)$ time** (preventing $O(T) \to \infty$ memory leaks!); ring saturation triggers deterministic BSP spatial occlusion compaction. Explicit boundary: arbitrary per-pixel mutation (`putImageData`), raw bitmap `drawImage`, pixel convolution `filter`, and raw `webgl`/`webgl2`/`webgpu` canvas contexts are explicitly outside the zero-raster 2D canvas contract (legacy bitmaps require opt-in ingestion vectorization; `getImageData` samples analytically on demand with zero persistent pixel store).
5. **`<input>` Hardest States (`color`, temporal, `range`, `file`, text, `image`):**
   - `color`: 3D Volumetric **OKLCH** Parametric Picker (torus hue ring + inscribed chroma/lightness slice SDF + numeric hex/OKLCH inputs; degrades to 3 numeric sliders + Bayer swatch on Class 0/1A).
   - `date|month|week|time|datetime-local`: Deterministic ISO-8601 proleptic Gregorian grid + radial 3D clock dial.
   - `file`: Native 3D vector drop-zone + selected-file badge list. On native/WASI virtual-FS hosts, opens a VectorUX `<dialog>` + `<table>` directory picker; on **Class 3 web browsers**, respects the browser filesystem security sandbox via drag-and-drop `DataTransfer` or a thin user-gesture permission bridge to the browser's sandboxed File Picker (`showOpenFilePicker` / hidden native trigger strictly for OS authorization—zero OS-drawn UI inside the VectorUX scene!).
   - Text/Numeric inputs & `<textarea>`: UTF-8 piece-table buffer, exact Q16.16/f64 cumulative glyph advance caret placement, geometric SDF password masks, WHATWG constraint validation.
6. **`<select>`, `<selectedcontent>`, `<optgroup>`, `<option>`, `<datalist>`:** Rendered natively in the Top-Layer BSP slab. **`<selectedcontent>` Semantic Clone Contract:** Conforms strictly to WHATWG by cloning the active `<option>`'s semantic DOM descendants into `<selectedcontent>` and re-executing W1/W2 style & layout resolution within the `<select>` button's coordinate frame and visual state (NOT raw laid-out IR pointer mirroring!).
7. **`<table>` (Decoupled Layout vs. Analytics):** Small/irregular tables use an exact HTML/CSS intrinsic width solver; large tables ($R \ge 10^3$) decouple **2D viewport row-height virtualization** (handling `rowspan`/`colspan` and variable wrapped heights via an $O(\log R)$ **Prefix-Sum / Fenwick Tree**) from **Tier 1 Duty B Data BSP** (used strictly for multi-attribute filtering, sorting, and range queries!).
8. **`<iframe>` (`<object>`, `<embed>`):** Static `<iframe>` aperture bounds reside as convex 3D slab portals in $\mathcal{T}_{3\text{D}}^{\text{static}}$; exact camera-dependent view-frustum portal clipping executes dynamically per frame (NOT baked into static BSP!). Enforces cyclic-portal detection and hard nesting depth cap $D_{\text{iframe}} \le 8$. Cross-origin third-party raster HTML pages remain explicitly outside the zero-raster sandbox.
9. **Typography & Fonts:** Unified Dual-Mode VUX-FONT (Section 5) — zero OS fonts, zero bitmap/MSDF atlases.
10. **Foreign Namespaces `<svg>` & `<math>` (Explicit Core Analytical Subsets):**
    - **SVG 2.0 Core Analytical Subset (26 elements compiled natively to Equation IR):** `svg`, `g`, `defs`, `use`, `symbol`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `text`, `tspan`, `textPath`, `linearGradient`, `radialGradient`, `stop`, `clipPath`, `mask`, `pattern`, `title`, `desc`, `view`, `a`, `style`. *Zero-Raster Policy:* `<image>` routes through the offline/ingestion vectorizer; `<foreignObject>` compiles VectorUX HTML inline with zero rasterization; pixel-convolution `<filter>` primitives (`<feGaussianBlur>`, `<feConvolveMatrix>`, `<feDisplacementMap>`, `<feTurbulence>`, `<feImage>`) are **explicitly excluded from the zero-raster runtime** (analytical SDF feathering replaces drop shadows/glows; arbitrary pixel filters emit a strict diagnostic/no-op).
    - **MathML Core Analytical Subset (28 elements compiled natively to Equation IR):** `math`, `mi`, `mn`, `mo`, `mtext`, `mspace`, `ms`, `mrow`, `mfrac`, `msqrt`, `mroot`, `mstyle`, `merror`, `mpadded`, `mphantom`, `msub`, `msup`, `msubsup`, `munder`, `mover`, `munderover`, `mmultiscripts`, `mprescripts`, `mtable`, `mtr`, `mtd`, `semantics`, `annotation` (stretchy analytical integral/bracket splines, fraction bars, radicals, matrices).

---

## 9. Falsifiable Scientific Hypotheses (H1–H6) & Adversarial Verification Matrix

### 9.1 Falsifiable Phase 5 Scientific Hypotheses (H1–H6)

| ID | Hypothesis Statement | Quantitative Phase 5 Pass Criteria | Explicit Falsification Condition |
|---|---|---|---|
| **H1** | **Deterministic Dual-Arithmetic Parity ($\mathbb{Z}_{Q16.16}/\text{Q2.30} \leftrightarrow \mathbb{F}_{64}$ on $\mathcal{D}_Q = [-128, 128]$):** The integer-only Class 0/1A kernel (portable RNE, `i64` Q32.32 widened intermediates, Q2.30 matrices & normals) reproduces `f64` transforms, Béziers, SDFs, and BSP predicates within proven analytical bounds and 100% cross-ISA determinism. | 1. Depth-16 rigid transform chain drift $\le 1.0 \times 10^{-3}$ across $\mathcal{D}_Q$ (proven ceiling $4.3894 \times 10^{-4}$ at $R_{\max} = 128.0$).<br>2. Core SDF parity $\le 5.0 \times 10^{-4}$ across $N \ge 10^5$ stratified queries on $\mathcal{D}_Q$ (proven ceiling $3\Delta_Q = 4.58 \times 10^{-5}$ via 30-step `u64` Q2.30 capsule division).<br>3. Q2.30+`i64` BSP sign agreement $= \mathbf{100.0\%}$ outside slab $|s_v| < 2^{-14}$ with $0$ occlusion inversions.<br>4. **$100\%$** identical SHA-256 hashes across x86-64, ARM/WASM targets and `-O0` vs `-O3` builds; zero UB/crash on `NaN`/`±Inf`/subnormal, boundary $\pm 128$, degenerate Béziers, and $0\times 0$/$1\times 1$ viewports. | Any integer overflow/UB, drift $> 10^{-3}$, any BSP sign flip outside $2^{-14}$, any cross-compiler/cross-ISA hash mismatch, or unhandled `NaN`/`Inf`. |
| **H2** | **100% WHATWG 2026 HTML Parity with Zero Raster / Zero OS-Widget Dependencies:** All 138 HTML specs + 2025/2026 interactive APIs (`popover`, `commandfor`, `contenteditable`, `is=""`, `switch`) + SVG 2.0 Core (26) + MathML Core (28) execute cleanly across all 5 display classes with zero raster assets, OS fonts, or OS widgets. | 1. **$138/138$ ($100\%$)** HTML + 2025/2026 interactive API + SVG/MathML Core conformance cases pass (including authentic RTL `<bdi>`/`<bdo>` & CJK `<ruby>` on Tier-1 glyph packs).<br>2. Static symbol audit + runtime guard confirm **$0$** runtime bitmap textures, **$0$** OS font API calls, **$0$** OS UI widget calls.<br>3. All 5 backends ($\Phi_0, \Phi_{1\text{A}}, \Phi_{1\text{B}}, \Phi_2, \Phi_3$) emit schema-valid outputs. | Failure of any single spec out of 138, any unauthorized raster/OS fallback, or invalid backend output. |
| **H3** | **Z-Buffer-Free Tier 2 Render BSP Exactness, Bounded Split Expansion & 60 FPS Dynamic Updates:** $\mathcal{T}_{3\text{D}}$ achieves exact 3D occlusion with $0\text{ B}$ Z-buffer, iterative stack depth $\le 64$, bounded splits on canonical UIs, and graceful worst-case handling on adversarial Paterson-Yao scenes. | 1. **$0$** macro-primitive (projected visible area $\ge 1.0\text{ px}^2$) occlusion inversions vs. independent `f64` ray-cast oracle across $\ge 36$ orbital poses (incl. coplanar $s_v(\mathbf{e})=0$ poses).<br>2. Split expansion $\rho \le 2.5$ across 4 canonical 3D UI scenes (Dashboard, Stacked Modals, 3D Data Cube, Nested `<iframe>` Portals); adversarial skewed-grid & rotated-carousel scenes terminate cleanly under explicit split cap with iterative stack depth $\le 64$.<br>3. Static build $\le 50\text{ ms}$ ($n = 2,000$); per-frame dynamic two-level update $\le 2.0\text{ ms}$; traversal $\le 0.5\text{ ms}$ (desktop) / $\le 5\text{ ms}$ (Class 1A). | Any macro-primitive Z-order inversion, stack depth $> 64$, $\rho > 2.5$ on canonical UIs, or dynamic update $> 2\text{ ms}$. |
| **H4** | **Stratified Two-Tier $N$-D $\to$ 3D Rate-Distortion BSP Compression & $O(h)$ Queryability:** Stratified honestly across structured low-intrinsic-dimension manifolds (**Class A**) and adversarial high-entropy/isotropic negative controls (**Class B**), using a pinned compact typed JSON array-of-arrays baseline (`f32`/`f64`). | **Class A ($d_{\text{eff}} \le 6 \ll N \in [8, 64]$, $M \in [10^4, 10^5]$):**<br>1. *Lossless:* $\ge 2.5\times$ smaller than compact typed JSON arrays ($\ge 4.0\times$ vs. object-keyed JSON) and $\le 1.35\times$ monolithic `Binary + LZ4/DEFLATE`.<br>2. *Lossy BFOS:* $\ge 15\%$ lower MSE at matched rate (or $\ge 20\%$ smaller at matched MSE) vs. uniform KD-tree.<br>3. *Queries:* Median point & bounded-subspace ($k \le 4$ axes or intrinsic-manifold) $<1\%$ range query $\le 0.5\text{ ms}$, scanning $\le 5\%$ of bytes.<br>4. *Visual 3D:* Stiefel-projected 3D polytopes achieve $T(15) \ge 0.80$ (Venna & Kaski, 2001/2006) with surjective 3D-to-$N$-D LOD map.<br>**Class B (i.i.d. Uniform/Gaussian noise, isotropic 64D GMMs, zero-variance):** Graceful non-expansion ($\le 1.05\times$ monolithic binary+entropy), automatic axis-aligned/incompressible fallback, $0$ NaNs/crashes, honest reporting of Shannon floor & curse-of-dimensionality visit rates. | Class A fails R-D dominance, byte-scan, or $T(15) \ge 0.80$; or Class B expands $> 1.05\times$ / crashes / violates Theorem 4.2 honesty. |
| **H5** | **Analytical Resolution Independence Under $1000\times$ Magnification & $75^\circ$ Tilt (Class 1B `f64` & Class 3 Rebased `f64->f32`):** Analytical curve + SDF evaluation maintains sub-pixel accuracy and $\Delta\text{RAM} = 0$ across $z \in [0.25, 1000]$ ($4,000\times$ dynamic scale span) and $\theta \in [0^\circ, 75^\circ]$. | 1. Contour Hausdorff error $\le 0.5\text{ px}$ across $z \in \{0.25, 1, 10, 100, 1000\}$ and $\theta \in \{0^\circ, 45^\circ, 75^\circ\}$ in Class 1B (`f64`) and Class 3 (CPU `f64` $\to$ GPU `f32` camera-relative rebasing).<br>2. Geometric scene + glyph $\Delta\text{RAM} = 0\text{ B}$ from $z = 1\times$ to $1000\times$.<br>3. Empirically benchmarked against **re-rasterized browser DOM/Skia, MSDF, AND Slug** measuring both Hausdorff accuracy AND texture/RAM growth. | Hausdorff error $> 0.5\text{ px}$ at any $(z, \theta)$, non-zero geometric $\Delta\text{RAM}$, or FP32 world-space jitter. |
| **H6** | **Sub-100ms Ergonomics & Class 0–3 End-to-End Frame / Memory / Cycle Budgets:** Interactive multi-element 3D VectorUX applications meet explicit class-stratified latency, SRAM/Flash, cycle, and payload budgets. | 1. *Class 3 (WebGL2/WebGPU):* $\ge 60\text{ FPS}$ ($p99 \le 16.67\text{ ms}$), input-to-photon $\le 33.3\text{ ms}$.<br>2. *Class 1B (CPU RGBA8 $1280{\times}720$):* $p95 \le 33.3\text{ ms}$ ($\ge 30\text{ FPS}$); hit-test + layout $\le 10\text{ ms}$.<br>3. *Class 1A ($128{\times}64$ 1-bit OLED, `no_std`, local scene $n \le 64$, visible table window $R_{\text{vis}} \le 8$):* SRAM $\le 16\text{ KB}$, Flash $\le 64\text{ KB}$, DDA/scanline ops $\le 10^6$/frame ($\ge 24\text{ FPS}$ eq. on $48\text{ MHz}$ ARMv6-M/RV32IM).<br>4. *Class 0 ($80{\times}24$ Braille TTY):* encode+diff $\le 5\text{ ms}$, monochrome or run-length-budgeted payload $\le 8,192\text{ B}$ UTF-8.<br>5. *Class 2 (SVG/HPGL with BSP hidden-line clip):* export $\le 20\text{ ms}$, $0$ overlapping occluded strokes beyond $\frac{1}{2}\delta_D$. | Breach of any class latency, SRAM/Flash ceiling, cycle budget, or payload limit, or interactive latency $> 100\text{ ms}$. |

---

### 9.2 Empirical Verification Matrix (V-01–V-14 — All Red-Team Counterexamples Promoted to Mandatory Gates)

Every single defect counterexample from both Phase 1 Red-Team audits has been promoted into a deterministic regression gate executed live in `verify_phase1_fixes.py` (100% PASS, exit code `0`):

| Gate ID | Verified Mathematical & Architectural Invariant | Adversarial Counterexamples Proven Remediated | Live Empirical Result (`verify_phase1_fixes.py`) |
|---|---|---|---|
| **V-01** | Q16.16 Portable RNE, `round_div`, `dot64_q32`, `cross64_q32`, `norm_q16`, 30-step `u64` Capsule Q2.30, `i64` Flatness | `+2.5/-3.5` RNE ties, `INT64_MIN/MAX`, full $\mathcal{D}_Q$ flatness, `(-128,-128,-128)->(128,128,128)` & 1k near-axis capsules, `0.00275` small & `(150,150,0)` large SDFs | `0` `u64`/`i64` overflow/UB; `round_div` $\le 7.63\times 10^{-6}$; 10k SDFs max $= 3.33 \times 10^{-5}$, 1k near-axis capsules max $= 2.86 \times 10^{-5} \le 3\Delta_Q$ |
| **V-02** | Q2.30 Rigid Chain Parity, Affine $\Delta\mathbf{t}$, Arbitrary-$t$ Bézier, Q2.30 BSP Sign, Class 3 `f64->f32` Rebase | Depth-16 SO(3) ($\theta=0.37\text{ rad}$ + 500 random) at $R_{\max} = 128$, `P=[-16,16,-16]`, near-slab $2^{-14}$, $x=1024, z=1000\times, 75^\circ$ | Rigid max $= 9.22 \times 10^{-5} \le 4.3894 \times 10^{-4}$; BSP flips $= 0/37,329$; Class 3 rebase $= 6.05 \times 10^{-7}\text{ px}$ |
| **V-03** | Origin-Shifted Curvature-Guarded Quadratic Bézier SDF & Sign-Selected Half-Open Winding Rule | $10^9$-far cusp (`17.56` trap), $10^6$-shifted Branch 1, 2k 5-regime fuzz, V-tip streaks, `P0=(0,0), P1=(5,0.9437), P2=(10,9.437)` at `nextafter(9.437,0)` | Cusp err $= 0.0$; $10^6$-shift $= 0.0$; fuzz max rel $= 6.84 \times 10^{-16}$; V-tip $W = 0$; `nextafter(9.437,0)` $W = +1$ |
| **V-04** | NURBS Cox-de Boor ($N_{i+1,k-1}$) Partition of Unity | `U=[0,0,0,1,1,1], u=0.3` + multi-span non-uniform cubic on $[0,1]$ | $\sum N = 1.000000000000000$; max err $= 2.22 \times 10^{-16}$ |
| **V-05** | Superellipse, Superquadric Max-Norm/Regularized Grad & Catmull-Rom Guard | $u \in [0, 2^{-\varepsilon/2}]$ ($\varepsilon \in (0,2]$), $\varepsilon=3$, `(0,0,1), eps=(1.5,0.5)`, $\varepsilon=0.2$ at $3\times 10^{10}$, `P0=P1=P2=(1,1)` | $\max|dy/du| = 1.000000$; $z$-axis grad $= [0,0,1]$; zero overflow/NaN |
| **V-06** | Thm 1.1 Positive Perspective Weights, Screen-Gradient AA & Multi-Level Bayer | `z_ctrl=[1,-0.5,1,1]`, slopes $\{0.05, 1, 10, 3.864\}$, 1-bit & 2-bit Bayer $\{0, 65535\}$ | Splits to $\min w = 0.25$; AA width $= 0.998\text{ px}$ across all slopes; exact Bayer boundaries |
| **V-07** | Guarded `s_min` (Non-Finite & `i64` Q16) & Centroid-Aligned OT Morphing | `s_min(+Inf, +Inf, 0.5)`, Q16 `(+16384, -16384)`, disjoint balls `|x+2|-1` $\to$ `|x-2|-1` at $\alpha = 0.5$ | Zero NaN/UB; morph recovers exact `|x|-1` (never vanishes!) |
| **V-08** | VUX-FONT Invariant B ($\min(s\sigma_{\min}, d)$), $d=0$ 2D Guard, Mode 1 Bound & Bandwise Kerning | `s=10, d=1` ($10\times$ overshoot), `d=0`, `L`-join interior bound, `'.'+"'"`, 4/8-empty bias, bold `w=900` clamp | $|\nabla f| \le 1.0$; zero-overlap $= 0.0$; bias $= 1.39\times 10^{-16}$; bold $g_{\min}+K/s = 0.05 \ge d_{\text{coll}}$ |
| **V-09** | Rank-Revealing SVD Stiefel Geodesic across $N \ge 3$ & $r \in \{0,1,2,3\}$ | $N \in \{3, 4, 5, 6, 16, 32\}$, $r \in \{0, 1, 2, 3\}$, noisy FP32/Q16, tiny tangent $\|\Delta\|=10^{-13}, t=10^{13}$ | $\|W^\top W - I\| \le 1.1\times 10^{-15}$, diff $\le 2.3\times 10^{-15}$, tiny tangent $r=1$ diff $= 1.08\times 10^{-15}$ |
| **V-10** | Two-Tier BSP: BFOS Direct Test vs. Brute Force, Quant Guards, Height Bound, SLB, Coplanar Emit | $\Delta R = -100$, 677-subtree brute force, empty leaf, 8-bit $(\frac{1}{\sqrt{2}},\frac{1}{\sqrt{2}},0)$, $M=10^6, K=30$, SLB $47.7047\text{ b}$, $s_v(\mathbf{e})=0$ | 100% DP match; zero NaN; $h = 29 \le 29$; $R_{\text{Unif}} = 47.704683$; `slab_mid` emitted at $s_v=0$ |
| **V-11** | Spring-Damper 3-Branch Dimensionless/`expm1` ODE, $C^\infty$ Lyapunov $T_{\text{settle}}$ & Q16/Q2.30 Stepper | $\zeta = \text{nextafter}(1,0..2)$, `(0,0)` rest, stiff snap, $\zeta=1+10^{-8}$, $(\omega_0=10^{160}, \zeta=1, t=10^{-160})$, $(\zeta=10^9, v_0=10, t\in\{10^{-12},10^{-9}\})$, $N_{\text{settle}}$ snap | $T_{\text{settle}}$ continuous to 12 digits; $\omega_0=10^{160}$ exact; $\zeta=10^9$ rel $\le 1.64\times 10^{-16}$; Q16 stepper $= 3.04\times 10^{-5}$, exact `(0,0)` at $N_{\text{settle}}$ |
| **V-12** | RK4 All-Stage Stagnation Guard, Fixed Q16 FD Step $h = 2^{-6}$ & $O(h^4)$ Convergence | Plummer well `p0=[0.5,0,0], h=1.0` stage-2 origin hit; $\sin(1000)$ Q16 FD; vortex $O(h^4)$ | Clean termination (zero NaN); FD err $= 1.21\times 10^{-4}$; order $p = 3.9605$ |
| **V-13** | OKLCH Analytical Cylinder ($C_0 = 0.08$) & Algebraic Bijection $u/(1+|u|)$ | 65,160 $(L, H)$ grid across $[0.35, 0.80] \times [0, 2\pi)$, red cusp $29.23^\circ$, $u = \pm 20, \pm 10^6$ | 100% sRGB $\in [0.00130, 0.71043]$; $\partial_H C \equiv 0$; $v < 1.0$, round-trip $\le 4.99\times 10^{-11}$ |
| **V-14** | Wang Depth Ceiling / Safety Flag, Pinned WHATWG 138-Spec Bijection & Class 0 Budget | `P=[(0,0),(0,1e10),(10,-1e10),(10,0)]` ($D_{\text{req}} = 19 > 16$); `whatwg_html_elements.json` (`2026-11-27`); $80\times 24$ Braille | Chunking err $= 0.25 \le 0.25$; 116+22=138 exact bijection + pinned date; mono Braille $= 5,784\text{ B} \le 8,192\text{ B}$ |

---

## 10. Primary Literature & Normative References

1. **WHATWG** (2026, pinned snapshot `2026-11-27`). *HTML Living Standard — Elements Index, `<input>` Type States, Popover API, Invoker Commands API, Customized Built-In Elements*. `https://html.spec.whatwg.org/multipage/indices.html#elements-3`
2. **W3C** (2024–2026). *SVG 2.0 Specification*; *MathML Core*; *WebXR DOM Overlays Module* (`https://www.w3.org/TR/webxr-dom-overlays-1/`).
3. **Unicode Consortium & ISO/IEC** (2024–2026). *UAX #9: Unicode Bidirectional Algorithm*; *UAX #29: Unicode Text Segmentation*; *ISO/IEC 10646 Braille Patterns (`U+2800`–`U+28FF`)*.
4. **Fuchs, H., Kedem, Z. M., & Naylor, B. F.** (1980). *On Visible Surface Generation by a Priori Tree Structures*. ACM SIGGRAPH Computer Graphics, 14(3), 124–133.
5. **Paterson, M. S., & Yao, F. F.** (1990). *Efficient Binary Space Partitions for Hidden-Surface Removal and Solid Modeling*. Discrete & Computational Geometry, 5, 485–503.
6. **Naylor, B., Amanatides, J., & Thibault, W.** (1990). *Merging BSP Trees Yields Polyhedral Set Operations*. ACM SIGGRAPH Computer Graphics, 24(4), 115–124.
7. **Breiman, L., Friedman, J., Olshen, R., & Stone, C.** (1984). *Classification and Regression Trees (CART)*. Wadsworth.
8. **Chou, P. A., Lookabaugh, T., & Gray, R. M.** (1989). *Optimal Pruning with Applications to Tree-Structured Source Coding and Modeling*. IEEE Transactions on Information Theory, 35(2), 299–315.
9. **Linde, Y., Buzo, A., & Gray, R. M.** (1980). *An Algorithm for Vector Quantizer Design*. IEEE Transactions on Communications, 28(1), 84–95.
10. **Shannon, C. E.** (1959). *Coding Theorems for a Discrete Source with a Fidelity Criterion*. IRE National Convention Record, Part 4, 142–163.
11. **Dasgupta, S., & Freund, Y.** (2008). *Random Projection Trees and Low Dimensional Manifolds*. ACM STOC 2008, 537–546; **Verma, N., Kpotufe, S., & Dasgupta, S.** (2009). *Which Spatial Partition Trees Are Adaptive to Intrinsic Dimension?* UAI 2009, 565–574.
12. **Edelman, A., Arias, T. A., & Smith, S. T.** (1998). *The Geometry of Algorithms with Orthogonality Constraints*. SIAM Journal on Matrix Analysis and Applications, 20(2), 303–353.
13. **Loop, C., & Blinn, J.** (2005). *Resolution Independent Curve Rendering using Programmable Graphics Hardware*. ACM Transactions on Graphics (SIGGRAPH 2005), 24(3), 1000–1009.
14. **Chlumský, V.** (2015). *Shape Decomposition for Multi-Channel Distance Fields*. Master's Thesis, Czech Technical University in Prague.
15. **Lengyel, E.** (2017). *GPU-Centered Font Rendering Directly from Glyph Outlines*. Journal of Computer Graphics Techniques (JCGT), 6(2), 31–47. *(US Patent `10,373,352` dedicated to the public domain March 17, 2026 via USPTO Form SB/43; MIT reference shaders.)*
16. **Barr, A. H.** (1981). *Superquadrics and Angle-Preserving Transformations*. IEEE Computer Graphics and Applications, 1(1), 11–23.
17. **Yuksel, C., Schaefer, S., & Keyser, J.** (2011). *Parameterization and Applications of Catmull-Rom Curves*. Computer-Aided Design, 43(7), 747–755.
18. **Ottosson, B.** (2020). *A Perceptual Color Space for Image Processing (OKLab / OKLCH)*. `https://bottosson.github.io/posts/oklab/`
19. **Bentley, J. L.** (1975). *Multidimensional Binary Search Trees Used for Associative Searching*. Communications of the ACM, 18(9), 509–517.
20. **Guttman, A.** (1984). *R-Trees: A Dynamic Index Structure for Spatial Searching*. ACM SIGMOD, 47–57.
21. **Pearson, K.** (1901). *On Lines and Planes of Closest Fit to Systems of Points in Space*. Philosophical Magazine, 2(11), 559–572; **Hotelling, H.** (1933). *Analysis of a Complex of Statistical Variables into Principal Components*. Journal of Educational Psychology, 24(6), 417–441.
22. **van der Maaten, L., & Hinton, G.** (2008). *Visualizing Data using t-SNE*. JMLR, 9, 2579–2605; **McInnes, L., Healy, J., & Melville, J.** (2018). *UMAP: Uniform Manifold Approximation and Projection for Dimension Reduction*. arXiv:1802.03426.
23. **Venna, J., & Kaski, S.** (2001). *Neighborhood Preservation in Nonlinear Projection Methods: An Experimental Study*. ICANN 2001, LNCS 2130, 485–491; **Venna, J., & Kaski, S.** (2006). *Local Multidimensional Scaling*. Neural Networks, 19(6–7), 889–899.
24. **IETF RFCs:** Deutsch, P. (1996), *DEFLATE Compressed Data Format Specification v1.3* (**RFC 1951**) & *GZIP File Format Specification v4.3* (**RFC 1952**); Alakuijala, J., & Szabadka, Z. (2016), *Brotli Compressed Data Format* (**RFC 7932**).
25. **Modern Vector Renderers:** Walton, P., *Pathfinder 3* (`github.com/servo/pathfinder`); Linebender / Levien, R., *Vello & Sparse Strips* (`github.com/linebender/vello`); Google Skia Team, *Skia Graphite* (`skia.org`); Rive Inc., *Rive Renderer (Pixel Local Storage)* (`rive.app`).
