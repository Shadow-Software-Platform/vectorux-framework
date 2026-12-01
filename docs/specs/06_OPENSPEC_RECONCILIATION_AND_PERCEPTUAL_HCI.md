# VectorUXFramework — BMAD Phase 3/4 Normative Specification: OpenSpec v1.0 Reconciliation, Perceptual Depth Physics, NRE Parity & 87-Pattern HCI Architecture

**Document ID:** `VUX-SPEC-06`  
**Document Status:** BMAD Finalized Deliverable (Ratified under `ADR-15` & `DIR-07`, `2026-12-01`; Post-Red-Team Remediated: `DEF-S6-01` – `DEF-S6-03` Resolved)  
**Authoring Party:** BMAD Core Architecture & Verification Party (PM, BA, Systems Architect, UX/UI Lead, Tech Lead, QA & Verification Architect, Adversarial Red-Team Auditor)  
**Upstream Normative Specifications & Directives:**
- `VUX-SPEC-01` – `VUX-SPEC-05`: `docs/specs/01_DOMAIN_ANALYSIS_AND_SOTA.md` through `05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md`
- Active Number One Directives: `DIR-01` through `DIR-06` + **`DIR-07`** (`seq #124`, Dual-Tier Conformance)
- Operator Ratification: **`ADR-15`** (`seq #121`, Option A Unification, Clean-Room Authoring, Dual-Tier Certified/Compat Posture, `still` Parallax `0.0`)
- Number One Arbitration: `APPROVE_WITH_CONDITIONS` (`seq #122`, `0` conflicts)
- Reconciled Upstream Legacy Reference: *OpenSpec — VectorUX Canonical Implementation Specification v1.0* (ratified `2026-11-30`, §0–§19, Appendices A–J, Addendum 1)

---

## 1. Strategic Architecture & Dual-Tier Conformance Contract (`ADR-15` / `DIR-07`)

### 1.1 Option A Unification Mandate
`VectorUXFramework` remains a **100% zero-dependency, `#![forbid(unsafe_code)]` Rust** analytical equation engine across all 7 display classes (`braille_tty`, `mono_1bit` ARMv6-M, `rgb_raster`, `svg_path`, `plotter_hpgl`, `canvas2d_js`, `webgl2_sdf`), `VUXB` $N$-D BSP, `VuxScreenGraph`, `vux-desktop` (`/dev/fb0`), and Flipper Zero.

Capabilities from OpenSpec v1.0 are harvested cleanly from first principles (legacy repository inaccessible) into four additive layers without relaxing `DIR-01`–`DIR-06`:
1. **Layer A (Phase 1 — Perceptual Substrate):** `EffectiveDisplay` ($\theta_1$), Beer-Lambert diffumination, focus-invariant parallax, `K-P-4` motion lattice, and canonical easing/spline families in `vux-math` (`no_std`, both `f64` and `Q16.16`) + `vux-render`.
2. **Layer B (Phase 2 — Layout Safety, Corrected Ellipsis & Peer NRE):** Non-overlapping `hpanels`/`hstack`/`vstack`, cycle/clip diagnostics (`L-*`), algebraically corrected $O(\log|t|)$ ellipsis over `vux-font`, and raster-free peer Numerical Render Engine (`NRE`) + canonical SHA-256 Portable Parity Snapshot.
3. **Layer C (Phase 3 — 87-Pattern HCI Engine, App F Verification & Presentron PTC):** Zero-`eval` pure-data AST expression engine, orthogonal-region 87-pattern declarative state-machine catalog, stricter-than-WCAG pixel verification probes, and Presentron multi-axis `SlideGraph` (`REACH-1`/`REACH-2`).
4. **Layer D (Phase 4 — Formal Verification Corpus):** Optional Lean 4 zero-`sorry` proof gate (`P6`) and living whitepaper cryptographic ledger re-seal (`DIR-06`).

### 1.2 Dual-Tier Conformance Posture (`DIR-07`)
Every build, render receipt, and parity snapshot carries an explicit `ConformanceTier`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ConformanceTier {
    /// 100% Full Vector (default). Zero native widgets, zero HTML/CSS UI chrome,
    /// zero SVG <text>, zero raster assets, zero hardware Z-buffer (DIR-01, DIR-05).
    Certified = 0,
    /// Explicit opt-in non-certified host adapter strictly limited to runtime capabilities
    /// VectorUX cannot execute natively on the host OS/browser (e.g., OS IME candidate window,
    /// password-manager autofill, OS-sandboxed file/color/date pickers).
    Compat = 1,
}
```

**Non-Negotiable Separation Rules:**
1. Core crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-desktop`, `vux-cli`) are **always** `ConformanceTier::Certified` (`0` native widgets, `0` third-party deps, `#![forbid(unsafe_code)]`).
2. `ConformanceTier::Compat` is strictly opt-in at a host-adapter boundary, MUST emit diagnostic `CERT-0001` (`compat-adapter-active`, info/warn), MUST stamp `"conformanceTier":"compat"` in every snapshot/receipt, and MUST NEVER pass a Certified release gate.
3. In `Certified` mode, text entry, caret, selection, and controls are 100% pure-vector rendered via `vux-font` and `vux-render`.

---

## 2. Adversarial Reconciliation Register (`CONTRA-01`–`CONTRA-05` & `R-07`)

All contradictions and mathematical defects discovered during the `2026-12-01` adversarial audit of OpenSpec v1.0 are resolved normatively below; this table supersedes conflicting legacy statements.

| ID | Legacy OpenSpec v1.0 Defect | Canonical `VUX-SPEC-06` Resolution | Proof / Rationale |
|---|---|---|---|
| **CONTRA-01** | §8.4 & R-15 set `still` parallax scale to `0.3`, directly contradicting §9.1 (`still` parallax = `0`). | **`MotionProfile::Still` $\implies$ `parallax_scale = 0.0`** (`Full = 1.0`, `Reduce = 0.3`, `Still = 0.0`). | Operator ruling (`ADR-15`); aligns with zero-motion vestibular safety while preserving subtle depth cue via $\beta_{\text{still}} = 0.6$. |
| **CONTRA-02** | §3 `SVGUI-IR` (`"svgui":"1.0"`) conflicts with Appendix D `.vux.json` (`schemaVersion: "1.1.0"` + `miniFIST` SM), and §13 example violates Appendix B JSON Schema (`"shipping": null`, string `events`). | **`VuxScreenGraph`** (`screen_sor.rs`) is the canonical visual SoR; orthogonal-region HCI state machines follow normalized **Appendix B v2.0** schema (`shipping: Option<ShippingBlock>` cleanly distinguishes shipped `None` vs blocked `Some(ShippingBlock)`). Optional lossless importers bridge `SVGUI-IR` / `.vux.json`. | Eliminates dual-SoR drift and schema self-rejection. |
| **CONTRA-03** | `P-1001`–`P-1003` collide between Appendix G Presentron PTC (`zeroSlides`/`emptyLayers`/`duplicateLayerZ`) and Appendix H HCI (`I-HCI-1..3`). | Partition strictly into disjoint prefixes: Layout/Perceptual `L-*`, Presentron PTC `PRES-*` (`PRES-1001..1106`), HCI Parent `HCI-P-*`, HTML/A11y `H-*`/`HH-*`, Builder `V-*`, Motion `MOTION-40xx`, Conformance `CERT-*`. | Zero code collisions across all subsystems. |
| **CONTRA-04** | §7.3 mandates Beer-Lambert blur up to `~5.3` ED-units while Appendix H `HH-3003` forbids `feGaussianBlur` at L-V2 with no SVG blur method. | `r_blur(Δ)` is computed analytically in `vux-math` and realized via analytical SDF feathering / depth-attenuated shading in Class 1B (`rgb_raster`) & Class 3 (`webgl2_sdf`); Class 2 (`svg_path`) applies exact $\alpha_{\text{air}}$ & OKLCH chroma attenuation $\sigma_{\text{air}}$ with `0` `feGaussianBlur` filters (`HH-3003` preserved). | Preserves zero-raster/zero-filter analytical SVG invariant while preserving exact `r_blur` in NRE snapshots and SDF backends. |
| **CONTRA-05** | Appendix A and Appendix E (`bindings.json`) disagree on ARIA roles for 10 patterns (`container`, `grid-container`, `otp-field`, `media-player`, `text-on-curve-3d`, and 5 F10 layers); `menuitem` is omitted from Appendix E (`86` vs `87`). | Appendix A's explicit semantic roles govern except where WAI-ARIA 1.2 prohibits non-interactive `grid` (`grid-container` $\to$ `generic` layout container, `container` $\to$ `generic`, F10 visual layers $\to$ `none`, `text-on-curve-3d` $\to$ `img`, `otp-field` $\to$ `group`, `media-player` $\to$ `group`); `menuitem` carries `kind: Part` with `partOf: ["menu", "button-menu"]` and role `"menuitem"` in all 3 catalog/SM/ledger tables (exact 87 bijection). | Reconciles ARIA 1.2 validity with §12.1 3-way bijection (`87 = 87 = 87`). |
| **R-07-FIX** | R-07 (§5.3) bans positive pair-kerns (`L-2001`), which (a) fails sufficiency on negative kerns (`adv('i')=0.20, kern('T','i')=-0.12, kern('i','.')=-0.10 => Δw = -0.02 < 0`) and (b) breaks `vux-font` bold collision-safe positive kerns (`KERN_MAX_POSITIVE_EM = 0.06`, ADR-06). | Measure truncated strings **without kerning across the synthetic ellipsis boundary**: `fit(k) := width(t[0..k]) + width("...") <= W`, and enforce exact invariant $\forall (a,b):\ \operatorname{adv}(b) + \operatorname{kern}(a,b) \ge 0$ (`L-2002` error on violation). | Mathematically **necessary and sufficient** for prefix-width monotonicity while preserving `0 / 236,196` bold collisions in `vux-font`. |

---

## 3. Phase 1 Specification: Perceptual Substrate (`vux-math::perceptual`)

All types and functions reside in `crates/vux-math/src/perceptual.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`, zero external deps). Pure-integer Q16/Q30 types compile unconditionally without `feature = "f64"` (`DIR-03`); `f64` equations compile under `#[cfg(feature = "f64")]` using exclusively `vux_math::det_f64` (`0` OS `libm` calls).

### 3.1 Motion Profile & `K-P-4` UA Authority Lattice (Unconditional `#![no_std]`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum MotionProfile {
    Full = 0,
    Reduce = 1,
    Still = 2,
}

/// Canonical K-P-4 UA authority resolution (ADR-15 / Appendix G + edge-case closure).
/// UA reduced-motion caps `Full -> Reduce` but NEVER weakens `Still -> Reduce`.
#[inline]
pub const fn resolve_motion_profile(
    ua_prefers_reduced: bool,
    app_profile: MotionProfile,
    override_profile: Option<MotionProfile>,
) -> MotionProfile {
    let doc = match override_profile {
        Some(p) => p,
        None => app_profile,
    };
    if ua_prefers_reduced {
        match doc {
            MotionProfile::Full => MotionProfile::Reduce,
            MotionProfile::Reduce => MotionProfile::Reduce,
            MotionProfile::Still => MotionProfile::Still,
        }
    } else {
        doc
    }
}
```

**Mandatory 8-Row Truth Table (`K-P-4` Lattice):**
1. `(false, Full, None) -> Full`
2. `(false, Reduce, None) -> Reduce`
3. `(false, Still, None) -> Still`
4. `(true, Full, None) -> Reduce`
5. `(false, Full, Some(Still)) -> Still`
6. `(false, Reduce, Some(Full)) -> Full`
7. `(true, Full, Some(Full)) -> Reduce` *(closes Appendix G gap: UA beats override)*
8. `(true, Still, None) -> Still` *(closes Appendix G gap: UA never weakens `Still`)*

### 3.2 Effective Display (`ED`) & Angular Unit $\theta_1$

**Canonical Constants (`f64`):**
- `ED_DEFAULT_WIDTH: f64 = 1280.0`, `ED_DEFAULT_HEIGHT: f64 = 800.0`
- `ED_DEFAULT_RHO_DPI: f64 = 96.0`, `ED_DEFAULT_VIEWING_DISTANCE_MM: f64 = 600.0`, `ED_DEFAULT_GAMMA: f64 = 2.2`
- `MM_PER_INCH: f64 = 25.4`
- `ARCMIN_TO_RAD: f64 = PI / 10_800.0` ($\pi / (180 \cdot 60)$)
- `FAR_PLANE_BLUR_ARCMIN: f64 = 8.0`

**Equations (`#[cfg(feature = "f64")]`):**
- Validation: `W, H, rho_dpi, viewing_distance_mm, gamma` MUST be finite (`NonFiniteInput`) and strictly `> 0.0` (`InvalidDimension`).
- Angular ED-unit (rad):
  $$\theta_1(\rho, d_v) = 2 \cdot \operatorname{atan\_f64}\!\left(\frac{25.4}{2 \cdot \rho \cdot d_v}\right)$$
  - Desktop (`96 DPI, 600 mm`): $\theta_1 = 4.409722 \times 10^{-4}\text{ rad} = 1.5160\text{ arcmin}$.
  - Phone (`460 DPI, 300 mm`): $\theta_1 = 1.840580 \times 10^{-4}\text{ rad} = 0.6327\text{ arcmin}$.
- Far-plane blur ceiling (`R-05` corrected):
  $$r_{\max}(\rho, d_v) = \frac{8 \cdot \pi / 10800}{\theta_1(\rho, d_v)}\text{ ED-units}$$
  - Desktop (`96 DPI, 600 mm`): $r_{\max} = 5.2772\text{ ED-units}$.
- **Responsive Invariance Theorem:** Scaling `(W, H)` by $\lambda > 0$ with fixed `(\rho, d_v)` leaves $\theta_1$ and $r_{\max}$ invariant to `0` ULP.

**Pure-Integer Class 0/1A Contract (`EffectiveDisplayQ16`, zero `f64`, zero `u128`):**
- `EffectiveDisplayQ16 { width: u16, height: u16, rho_dpi: u16, viewing_distance_mm: u16, motion_profile: MotionProfile }`
- `r_max_q16(&self) -> Result<Q16, VuxError>`: validates `rho_dpi > 0 && viewing_distance_mm > 0` (`InvalidDimension`), computes:
  $$r_{\max,\text{Q16}} = \left\lfloor \frac{\rho \cdot d_v \cdot K_{40} + 2^{23}}{2^{24}} \right\rfloor, \qquad K_{40} = \operatorname{round}\!\left(\frac{8\pi}{10800 \cdot 25.4} \cdot 2^{40}\right) = 100\,735\,423$$
  - Register bound: $\max(\rho \cdot d_v \cdot K_{40}) = 65535^2 \cdot 100\,735\,423 \approx 4.33 \times 10^{17} \ll 2^{64} - 1$ (overflow-free `u64`).
  - Domain guard (`DEF-S6-02`): MUST verify `q16_raw <= Q16_DOMAIN_MAX_RAW as u64` (`128.0` ED-units, i.e., $\rho \cdot d_v \le 1\,397\,100$, comfortably covering OLED, Phone, Desktop, TV, and XR `1000 DPI @ 500 mm = 45.81` ED-units), returning `Err(VuxError::OutOfDomainQ16)` on excess (zero `i32` wraparound).
  - Verified relative error vs exact `atan_f64`: $\le 2.18 \times 10^{-6}$ across OLED, Phone, Desktop, TV, and XR.

### 3.3 Beer-Lambert Diffumination (`R-01`, `R-02`, `R-03`, `R-05`)

**Canonical Constants:**
- `DIFFUMINATION_DEFAULT_DEPTH_EXTENT: f64 = 100.0` (`D > 0.0`, else `InvalidDimension`)
- `DIFFUMINATION_BETA_MIN: f64 = 0.5`, `DIFFUMINATION_BETA_MAX: f64 = 3.0`
- `DIFFUMINATION_DEFAULT_SLIDER_T: f64 = 0.56` ($\implies \beta = 1.9$)
- `DIFFUMINATION_BETA_STILL_CAP: f64 = 0.6` (`R-02`)
- `DIFFUMINATION_SATURATION_KAPPA: f64 = 0.4` (§7.4)

**Equations (`#[cfg(feature = "f64")]`):**
1. Depth strength slider $t \in [0, 1]$ (finite check, clamped to $[0, 1]$):
   $$\beta_{\text{raw}}(t) = 0.5 + 2.5 \cdot t$$
2. Motion-profile extinction clamp (idempotent & strictly positive):
   $$\beta_{\text{eff}}(t, M) = \begin{cases} \beta_{\text{raw}}(t) & M = \text{Full} \\ \min(\beta_{\text{raw}}(t), 0.6) & M \in \{\text{Reduce}, \text{Still}\} \end{cases}$$
3. Normalized depth offset:
   $$\Delta_{\text{raw}}(z) = \frac{|z - z_f|}{D}, \qquad \Delta(z) = \min(\Delta_{\text{raw}}(z), 1.0)$$
   If $|z - z_f| > D$, set `out_of_scene_depth = true` (diagnostic `L-3002`, info).
4. Cancellation-free Beer-Lambert evaluation (`expm1_f64` / `exp_f64` from `det_f64`):
   $$u = -\beta_{\text{eff}} \cdot \Delta, \qquad \alpha_{\text{air}} = \operatorname{exp\_f64}(u), \qquad q = -\operatorname{expm1\_f64}(u)$$
   $$r_{\text{blur}} = r_{\max} \cdot q, \qquad \sigma_{\text{air}} = 1.0 - 0.4 \cdot q$$
   - Boundary exactness: $\Delta = 0 \implies \alpha_{\text{air}} = 1.0, r_{\text{blur}} = 0.0, \sigma_{\text{air}} = 1.0$.
   - Default far plane ($\Delta = 1, t = 0.56, M = \text{Full}$): $\alpha_{\text{air}} = 0.149569$, $\sigma_{\text{air}} = 0.659827$, $r_{\text{blur,desktop}} = 4.4879\text{ ED-units}$.

**Pure-Integer Class 0/1A Contract (`eval_diffumination_q16`, zero `f64`, zero `u128`):**
- Computes `exp(-x)` for $x = \beta_{\text{eff}} \cdot \Delta \in [0, 3]$ via range halving $u = x / 8 \in [0, 0.375]$ in Q24 (`u = x_q16 << 5`), Padé(2,2) rational $(12 - 6u + u^2) / (12 + 6u + u^2)$ with `u64` integer division (max intermediate $3.38 \times 10^{15} \ll 2^{64}$), followed by 3 Q24 squarings and RNE rounding to `Q16`. Empirically verified max absolute error $\le 1.40 \times 10^{-5}$ (`0.917` Q16 LSBs), `0` floats, `0` allocs (`DEF-S6-03`).

### 3.4 Focus-Invariant Parallax (`R-12`, `R-13`, `ADR-15` / `CONTRA-01`)

**Canonical Constants:**
- `PARALLAX_DEFAULT_GAIN: f64 = 1.0`
- `PARALLAX_DEFAULT_ZC: f64 = 600.0` (camera-to-focus constant in ED-units; closes §8.1 omission)
- `PARALLAX_EXCESSIVE_ED_LIMIT: f64 = 200.0` (`L-3003` warning threshold)
- `PARALLAX_REDUCE_SCALE: f64 = 0.3`, `PARALLAX_STILL_SCALE: f64 = 0.0` (`ADR-15`)

**Equations (`#[cfg(feature = "f64")]`):**
1. Precondition (`R-13`): require finite inputs and $z_f + z_c > 0.0$, else emit `L-3004` (`VuxError::InvalidDimension`).
2. Viewer offset caps (§8.4): $u_c = \operatorname{clamp}(u, -W, W)$, $v_c = \operatorname{clamp}(v, -H, H)$.
3. Motion scale $s_M \in \{1.0, 0.3, 0.0\}$ for `Full`, `Reduce`, `Still`.
4. Affine focus-invariant offset (with `-0.0 -> 0.0` normalization):
   $$\Delta p(z, u, v) = s_M \cdot k \cdot \frac{z_f - z}{z_f + z_c} \cdot (u_c, v_c)$$
   - Focus invariance: $z = z_f \implies \Delta p = (0.0, 0.0)$.
   - Monotonicity: for $s_M \cdot k > 0$ and $u_c > 0$, $\Delta p_x$ strictly decreases in $z$ (foreground $z < z_f$ tracks viewer; background $z > z_f$ counter-tracks).
5. Excessive shift warning (`L-3003`): flag `excessive_parallax = true` when worst-case scene shift $s_M \cdot |k| \cdot \frac{|z_f - z_{\min}|}{z_f + z_c} \cdot \max(W, H) > 200.0$ OR evaluated $\max(|\Delta p_x|, |\Delta p_y|) > 200.0$.

### 3.5 Canonical Easing Classes & Uniform Cardinal Spline (`R-19`)

Closes the OpenSpec §9.2 / §9.4 missing-equations gap using exclusively `vux_math::det_f64` and `vux_math::kinematics`:
1. **Unit-Interval Endpoint-Exact Easings (OpenSpec §9.2 Axiom E.1, `AXIOM_E1_TOL = 2.0^-45`, $E(0)=0 \wedge E(1)=1$):**
   All functions require finite `t` (`NonFiniteInput`) and clamp `t` to `[0.0, 1.0]`. (`BackOut`, `ElasticOut`, and steep-slope `QuinticHermite` intentionally overshoot `(0, 1)` in the interior while strictly honoring Axiom E.1 endpoints; `DEF-S6-03`.)
   - `Linear(t) = t`
   - `CubicInOut(t)` = $4t^3$ ($t < 0.5$), $1 - (-2t+2)^3/2$ ($t \ge 0.5$)
   - `Cosine(t)` (`E.2.3`) = $\frac{1 - \cos(\pi t)}{2}$
   - `SmootherStep(t)` (`E.2.4`) = $t^3(t(6t - 15) + 10)$
   - `QuinticHermite { m0, m1 }(t)` (`E.2.5`, requires finite `m0, m1`) = $(10t^3 - 15t^4 + 6t^5) + m_0(t - 6t^3 + 8t^4 - 3t^5) + m_1(-4t^3 + 7t^4 - 3t^5)$
   - `BackOut { overshoot: 1.70158 }(t)` (requires finite `overshoot`) = $1 + (s+1)(t-1)^3 + s(t-1)^2$
   - `ElasticOut(t)` = $0$ ($t=0$), $1$ ($t=1$), $2^{-10t}\sin((10t - 0.75)\frac{2\pi}{3}) + 1$
2. **Endpoint-Pinned Springs** ($E(0)=0$, $E(1):=1$ by definition; delegates to `spring_eval_f64`; rejects `omega0 <= 0.0`, `duration_s <= 0.0`, or non-finite inputs with `InvalidDimension`/`NonFiniteInput`):
   - `SpringCritical { omega0, duration_s }` ($\zeta = 1.0$)
   - `SpringDamped { omega0, zeta, duration_s }` (requires $0 < \zeta < 1$, else `InvalidDimension`)
3. **Envelope Curves** ($E(0)=0 \wedge E(1)=0$, exempt from Axiom E.1):
   - `Triangle(t) = 1 - |2t - 1|`
   - `HalfSine(t) = sin(pi * t)`
4. **Uniform Cardinal Spline (`R-19a`, $\alpha = 0.5$, $C^1$-continuous):**
   $$P(u) = \tfrac{1}{2}\big[2P_1 + (-P_0 + P_2)u + (2P_0 - 5P_1 + 4P_2 - P_3)u^2 + (-P_0 + 3P_1 - 3P_2 + P_3)u^3\big]$$
   Explicitly distinct from existing centripetal `catmull_rom_centripetal` in `vux-math::curve`.

---

## 4. Phase 2 Specification: Non-Overlap Layout, Corrected Ellipsis, Diagnostics & Peer NRE

### 4.1 Disjoint Diagnostic Code Registry (`CONTRA-03` Resolved)

| Code | Severity | Meaning | Origin |
|---|---|---|---|
| `L-0001` | error | Duplicate element `id` within document | OpenSpec §3 |
| `L-1002` | error | Text does not fit under `overflow:error` | OpenSpec §4.6 |
| `L-1003` | error | Child of `hpanels` is not a `panel` | OpenSpec §4.3 |
| `L-1004` | error | Container too narrow (`W_avail = W_content - (n-1)*g < 0`, A.4.3) | OpenSpec §4.2 |
| `L-1005` | error | Content-fill dependency cycle detected | OpenSpec §4.5 |
| `L-1006` | error | `hstack` over-committed (sum min-contents + gaps > content width) | OpenSpec §4.4 |
| `L-1007` | info | Ellipsis truncation applied (`overflow:ellipsis`) | OpenSpec §4.6 |
| `L-1008` | warn | Clipped overflow (pre-clip child bbox exceeded panel rect) | OpenSpec §4.6 |
| `L-1009` | warn | Panel explicit width overridden by parent `hpanels` | OpenSpec §4.3 |
| `L-2001` | warn/err | Legacy positive pair-kern flag (advisory under `R-07-FIX`; error only if strict legacy mode requested) | OpenSpec §5.3 |
| `L-2002` | error | Font pair violates exact prefix monotonicity (`adv(b) + kern(a,b) < 0`) | `VUX-SPEC-06` `R-07-FIX` |
| `L-3002` | info | Node depth exceeds far plane (`\|z - z_f\| > D`) | OpenSpec §7.1 |
| `L-3003` | warn | Parallax shift excessive (`> 200` ED-units) | OpenSpec §8.4 |
| `L-3004` | error | Parallax precondition violated (`z_f + z_c <= 0`) | OpenSpec §8.3 |
| `L-4001` | error | Painter order `<_paint` failed totality check | OpenSpec §6 |
| `L-4006` | error | Non-deterministic / non-finite snapshot quantization failure | OpenSpec §15.2 |
| `PRES-1001..1106` | error | Presentron `Layer`/`Slide`/`Deck`/`SlideGraph` PTC diagnostics (disjoint from HCI `HCI-P-*`) | `CONTRA-03` |
| `HCI-P-1001..9001` | error | HCI parent invariants (`I-HCI-1` SM determinism, `I-HCI-2` reachability, `I-HCI-3` undo-inverse, `I-HCI-11` Vector Authority) | `CONTRA-03` |
| `CERT-0001` | warn | Non-certified `ConformanceTier::Compat` host adapter active | `DIR-07` |

### 4.2 Corrected $O(\log|t|)$ Prefix-Monotone Ellipsis (`R-07-FIX`, `R-08`)
- Given text $t$ (grapheme-cluster segmented via existing `vux-font` UAX #29 shaper so truncation never splits combining marks or surrogate pairs), container content width $W \ge 0$, and ellipsis glyph sequence $E = \text{"..."}$:
  1. Check `width(t) <= W`: if true, emit $t$ unchanged (no `L-1007`).
  2. Verify metric table monotonicity invariant $\forall (a,b):\ \operatorname{adv}(b) + \operatorname{kern}(a,b) \ge 0$ (`L-2002` if violated).
  3. Compute `W_ell = width(E)`. If `W_ell > W`, return empty truncation + `L-1007` (or `L-1002` if `overflow:error`).
  4. Binary-search grapheme index $k \in [0, |t|_g]$ maximizing $k$ such that `width(t[0..k]) + W_ell <= W` (strictly no kerning across the synthetic `t[k-1] -> E[0]` boundary).
  5. Fallback `width_est(t)` when exact glyph advances are unavailable uses the **maximum** observed advance ratio per script (`Latin = 0.78`, `Cyrillic/Greek = 0.82`, `Arabic/Hebrew = 0.85`, `CJK/Symbol = 1.00`, `Unknown = 1.00`), guaranteeing a true upper bound (`R-08`).

### 4.3 Peer Numerical Render Engine (`NRE`) & Canonical Portable Parity Snapshot (§15–§16)
- **Peer Architecture:** `NreEngine::evaluate(&document, &ed)` computes ED resolution, non-overlap bboxes, clipped rects (`INV-CONTAIN`), `<_paint` stable-sorted order (`z_eff` ascending, tie-break by document pre-order index), Beer-Lambert diffumination, affine parallax, and ellipsis truncation **purely mathematically without rasterizing**, and emits a canonical `PortableParitySnapshot`.
- **Deterministic Quantization `r3(x)`:**
  1. Reject `NaN`, `±Inf`, or `|x| > 9_007_199_254_740.0` (`2^53 / 1000`, preventing `x * 1000.0` IEEE-754 integer precision loss; `DEF-S6-03`) with `L-4006`.
  2. Normalize `-0.0 -> 0.0`.
  3. Compute `q = round_ties_even_f64(x * 1000.0) / 1000.0`, normalize `-0.0 -> 0.0`, serialize strictly with 3 fractional ASCII digits (`format_r3`).
- **Canonical Wire Format & Hash:**
  - Hash algorithm: **`SHA-256`** (`vux_math::hash::sha256`, `#![no_std]`).
  - Canonical minified UTF-8 JSON (keys strictly lexicographically sorted, `0` trailing whitespace, nodes emitted in `<_paint` order):
    `{"conformanceTier":"certified","ed":{...},"nodes":[{"ariaHidden":false,"bbox":{"h":0.000,"w":0.000,"x":0.000,"y":0.000},"blurRadius":0.000,"effectiveOpacity":1.000,"id":"...","motionProfile":"full","name":"...","parallaxOffset":{"x":0.000,"y":0.000},"role":"...","saturation":1.000,"zEff":0.000}],"schema":"vux-parity-snapshot/1.0"}`
  - **Depth Accessibility Invariant (`R-14`):** `ariaHidden` is strictly derived from author intent / decorative role, NEVER from `effectiveOpacity` or `zEff`.
  - **Cross-ISA Bit-Parity (`P1`, `P6`):** `NRE` snapshot SHA-256 MUST equal `vux-render` snapshot SHA-256 bit-for-bit across `x86_64` and `wasm32-unknown-unknown`.

---

## 5. Phase 3 & Phase 4 Specifications: 87-Pattern HCI Engine, Verification Policy & Formal Proofs

### 5.1 Zero-`eval` Orthogonal-Region HCI State-Machine Engine (Phase 3)
- Author a pure-Rust zero-dep state-machine runtime (`vux-html::hci` or dedicated workspace crate) implementing the normalized **Appendix B v2.0** model:
  - Orthogonal `regions`, typed `context` variables (`index`, `number`, `string`, `set`, `boolean`), `attributes`, DOM/keyboard `inputs`, guarded `transitions` with pure-data `effects` (`assign`, `toggleIn`, `focus`, `emit`, `fill`), `overlays` (modal/trap/initialFocus/returnFocus), `timers`, and ARIA `projection`.
  - **AST-Sandboxed `expr` Evaluator:** Pure algebraic AST evaluation (zero `eval`, zero host scripting, bounded recursion depth $\le 64$, deterministic across `x86_64` and `wasm32`).
  - **87-Pattern Catalog & 3-Way Bijection CI Gate (`P5`):** Clean-room authoring of all 87 pattern specs (`67` shipped interactive/structural + `1` part `menuitem` + `19` spec-correct-not-shipped with explicit `shipping.blockedBy`), with CI failing on any mismatch between catalog, state machines, and release ledger (`87 = 87 = 87`).
  - **Reconciled Appendix A/E ARIA Bindings (`CONTRA-05`):** Enforce reconciled ARIA 1.2 roles and W3C APG keyboard specs with pinned verbatim citation tests (`P4`).

### 5.2 Stricter-than-WCAG Pixel Verification Policy & Presentron PTC (Phase 3)
- Integrate OpenSpec Appendix F thresholds into Playwright Chromium E2E harness (`studio/`):
  - `focusVisibleChangedPixels >= 0.02`, `stateChangePixels >= 0.005`, `distinctSignatureL1 >= 6.0`, `settleMaxReads <= 20`, `boldFontWeight >= 700`.
  - VectorUX-stricter-than-WCAG: `focusNotObscuredCentre == 1`, `targetSizeEveryFocusTarget >= 24x24` CSS px (zero exceptions), `statusPersistMs >= 5000`, `trackSpread >= 0.5`.
  - In `Certified` mode: `0` native fields (`nativeFieldPaint == 0` structurally guaranteed). In opt-in `Compat` mode: enforce `nativeFieldPaint == 0`, `mirrorCover >= 0.9`, `mirrorPrecision >= 0.8`, `mirrorSelection >= 0.5`, `mirrorImeCover >= 0.6`.
- Port Presentron multi-axis `SlideGraph` (`REACH-1` non-collinear neighbor reachability, `REACH-2` full graph connectivity, `rc7-orphan` negative control, `single-node` edge tolerance) with `PRES-1001..1106` diagnostics.
- Track `H-8003` complex-script shaping (Devanagari conjuncts, Arabic 4 positional forms, Emoji ZWJ) as an explicit `vux-font` Tier-2 typography milestone without compromising Class 1A `<= 10 KB` core ROM (`DIR-03`).

### 5.3 Formal Lean 4 Corpus & Whitepaper Seal (Phase 4)
- When `lean`/`lake` are installed on the host, build `formal/lean/` (`SVGUIFormal.lean` + 7 modules: `ED`, `Geometry`, `HPanels`, corrected `Ellipsis`, `Painter`, `Diffumination`, `Parallax`, `Presentron`) with zero `sorry`/`admit` axioms (`P6`).
- Absent `lean`/`lake`, `P6` records explicit `ADVISORY_SKIP` (never falsely claiming PASS, per `DIR-04` and OpenSpec §18).
- Bind every new Phase 1–4 empirical proof receipt (`proofs/adr/adr09_*.json`..`adr12_*.json`) into `docs/whitepaper/VECTORUX_WHITEPAPER.md` and re-seal `proofs/ledger_manifest.json` (`DIR-06`).

---

## 6. BMAD Phase 4 Epics & Gherkin Acceptance Criteria

### Epic E10 (Phase 1): Perceptual Depth Physics & Motion Profiles (`vux-math` + `vux-render`)
- **Story E10.1 (`ED` & $\theta_1$):**
  - *Given* desktop `EffectiveDisplay(1280, 800, 96.0, 600.0, 2.2, Full)`, *when* computing $\theta_1$ and $r_{\max}$, *then* $|\theta_1 - 4.409722\times 10^{-4}| < 10^{-9}\text{ rad}$, $|r_{\max} - 5.2772| < 10^{-3}\text{ ED-units}$, scaling `(W, H)` by any $\lambda > 0$ preserves $\theta_1$ and $r_{\max}$ to `0` ULP, and `EffectiveDisplayQ16::r_max_q16` compiles on `thumbv6m-none-eabi --no-default-features` with `0` floats and relative error $\le 3\times 10^{-6}$.
- **Story E10.2 (Beer-Lambert Diffumination):**
  - *Given* depth slider $t = 0.56$ ($D = 100$), *when* evaluating $\Delta = 0$ and $\Delta = 1$ under `Full`, `Reduce`, and `Still`, *then* $\alpha_{\text{air}}(0)=1, r_{\text{blur}}(0)=0, \sigma_{\text{air}}(0)=1$, $\alpha_{\text{air}}(1) \approx 0.149569$, `Reduce`/`Still` clamp $\beta_{\text{eff}} \le 0.6$, $|z-z_f|>D$ flags `L-3002`, and `eval_diffumination_q16` matches `f64` within $\le 2$ Q16 LSBs with `0` floats.
- **Story E10.3 (Focus-Invariant Parallax & `K-P-4`):**
  - *Given* `ParallaxParams` and all 8 rows of the `K-P-4` lattice, *when* evaluating at $z = z_f$, $z < z_f$, $z > z_f$, and $z_f + z_c \le 0$, *then* $\Delta p(z_f, \cdot) = (0, 0)$, `Still` yields exact `(0.0, 0.0)` (`ADR-15`), `Reduce` scales by `0.3`, $z_f + z_c \le 0$ returns `L-3004`, shifts $> 200$ ED-units emit `L-3003`, and `ua_prefers_reduced = true` overrides `Full` while preserving `Still`.
- **Story E10.4 (Canonical Easings & Uniform Cardinal Spline):**
  - *Given* all 7 monotone easings, 2 endpoint-pinned springs, 2 envelopes, and the $\alpha = 0.5$ uniform cardinal spline, *when* evaluated across `x86_64` and `wasm32`, *then* monotone easings satisfy Axiom E.1 within $2^{-45}$, springs pin $E(1) = 1.0$, envelopes satisfy $E(0)=E(1)=0$, and `wasm32` SHA-256 matches `x86_64` 100%.

### Epic E11 (Phase 2): Non-Overlap Layout, Corrected Ellipsis & Peer NRE
- **Story E11.1 (`hpanels`/`hstack`/`vstack` & Diagnostics):**
  - *Given* nested containers with gaps, fractional weights, explicit child widths, cycles, and `overflow ∈ {ellipsis, wrap, clip, error}`, *then* adjacent `hpanels` satisfy $x_{i+1} = x_i + w_i + g$ (disjoint open intervals), cycles return `L-1005`, narrow containers return `L-1004`, `clip` intersects reported child bbox (`INV-CONTAIN`) and emits `L-1008`, and painter emission stable-sorts by `<_paint`.
- **Story E11.2 (Corrected `R-07-FIX` Ellipsis):**
  - *Given* `vux-font` with bold collision-safe positive kerning (`KERN_MAX_POSITIVE_EM = 0.06`) AND adversarial negative-kern synthetic font fixtures, *when* running $O(\log|t|)$ binary-search ellipsis, *then* valid `vux-font` strings truncate deterministically matching brute-force linear search 100%, and adversarial fonts with $\operatorname{adv}(b)+\operatorname{kern}(a,b) < 0$ are rejected with `L-2002`.
- **Story E11.3 (Peer NRE & Portable Parity Snapshot):**
  - *Given* any scene IR + `EffectiveDisplay`, *when* evaluated by `NreEngine` and `vux-render`, *then* both produce byte-identical SHA-256 `PortableParitySnapshot` digests (`r3` RNE-rounded, `-0.0`-normalized, `R-14` `ariaHidden` independent of opacity, `conformanceTier` stamped) across `x86_64` and `wasm32`.

### Epic E12 (Phase 3): 87-Pattern HCI Engine, App F Probes & Presentron PTC
- **Story E12.1:** Pure-Rust zero-`eval` AST `expr` + orthogonal-region state-machine runtime passes deterministic transition, reachability, and undo tests for all 87 catalog entries (`87 = 87 = 87` bijection CI gate `P5`).
- **Story E12.2:** Playwright Chromium verification harness enforces all Appendix F pixel/WCAG thresholds (`focusNotObscuredCentre`, `24×24`, `5s` persist, `focusVisibleChangedPixels`, `stateChangePixels`, `trackSpread`), with `Certified` builds verifying `0` native widgets and `Compat` adapters isolated behind `CERT-0001`.
- **Story E12.3:** Presentron `SlideGraph` passes `dense-3x3x2`, rejects `rc7-orphan` (`REACH-1`), and tolerates `single-node` with `PRES-*` codes.

### Epic E13 (Phase 4): Optional Lean 4 Formal Gate (`P6`) & Ledger Seal
- **Story E13.1:** All Phase 1–3 proof receipts are bound into `docs/whitepaper/VECTORUX_WHITEPAPER.md` and verified with `vux whitepaper verify` + `n1 verify --local-only` (`0` drift). Lean 4 corpus compiles with zero `sorry` when toolchain is present, or explicitly logs `ADVISORY_SKIP`.

---

## 7. Known Workspace Hygiene Item (False-Positive Security Regex)
Number One's historical Crew Remediation Gate (`seq #116`) flagged `pub fn eval(&self, ...)` in `crates/vux-math/src/curve.rs:43` and `crates/vux-math/src/kinematics.rs:659` via a JS-oriented `\beval\s*\(` regex. Inspection verifies both are strictly pure-Rust mathematical numeric evaluation methods (`#![no_std]`, `#![forbid(unsafe_code)]`, zero dynamic code execution). Future new Phase 1–3 Rust APIs in `vux-math::perceptual` and the AST expression engine SHALL prefer descriptive names (`sample_diffumination`, `compute_parallax`, `evaluate_expr`) to prevent re-triggering JS `eval()` pattern scanners while preserving existing frozen `VUX-SPEC-03` method signatures.
