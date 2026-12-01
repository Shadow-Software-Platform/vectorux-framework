import SVGUIFormal.ED
import Mathlib.Analysis.SpecialFunctions.ExpDeriv
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Reduced/still motion optical density cap (OpenSpec §7.4, VUX-SPEC-06 §3.3). -/
def betaStill : ℝ := 0.6

theorem betaStill_pos : 0 < betaStill := by
  unfold betaStill; norm_num

/-- Depth slider `t ∈ [0, 1]` mapped linearly to `β ∈ [0.5, 3.0]` (OpenSpec §7.5). -/
def betaOfSlider (t : ℝ) : ℝ := 0.5 + t * (3.0 - 0.5)

theorem betaOfSlider_pos {t : ℝ} (ht : 0 ≤ t) : 0 < betaOfSlider t := by
  unfold betaOfSlider; linarith

theorem betaOfSlider_monotone {t1 t2 : ℝ} (h : t1 ≤ t2) :
    betaOfSlider t1 ≤ betaOfSlider t2 := by
  unfold betaOfSlider; linarith

theorem betaOfSlider_default : betaOfSlider 0.56 = 1.9 := by
  unfold betaOfSlider; norm_num

/-- Effective optical density after motion-profile clamping. -/
def betaEff (M : MotionProfile) (β : ℝ) : ℝ :=
  match M with
  | .full => β
  | .reduce => min β betaStill
  | .still => min β betaStill

theorem betaEff_le_still_reduce (β : ℝ) : betaEff .reduce β ≤ betaStill :=
  min_le_right β betaStill

theorem betaEff_le_still_still (β : ℝ) : betaEff .still β ≤ betaStill :=
  min_le_right β betaStill

/-- Beer-Lambert atmospheric transmittance `α_air(Δ) = exp(-β Δ)` (OpenSpec §7.2). -/
noncomputable def alphaAir (β Δ : ℝ) : ℝ := Real.exp (-(β * Δ))

theorem alphaAir_zero (β : ℝ) : alphaAir β 0 = 1 := by
  simp [alphaAir]

theorem alphaAir_pos (β Δ : ℝ) : 0 < alphaAir β Δ :=
  Real.exp_pos _

theorem alphaAir_le_one {β Δ : ℝ} (hβ : 0 ≤ β) (hΔ : 0 ≤ Δ) : alphaAir β Δ ≤ 1 := by
  unfold alphaAir
  rw [Real.exp_le_one_iff]
  nlinarith

theorem alphaAir_antitone {β Δ1 Δ2 : ℝ} (hβ : 0 ≤ β) (h : Δ1 ≤ Δ2) :
    alphaAir β Δ2 ≤ alphaAir β Δ1 := by
  unfold alphaAir
  exact Real.exp_le_exp.mpr (by nlinarith)

/-- Perceptual atmospheric blur radius `r_blur(Δ) = r_max * (1 - α_air(Δ))` (OpenSpec §7.3). -/
noncomputable def rBlur (rMax β Δ : ℝ) : ℝ := rMax * (1 - alphaAir β Δ)

theorem rBlur_zero (rMax β : ℝ) : rBlur rMax β 0 = 0 := by
  simp [rBlur, alphaAir_zero]

theorem rBlur_nonneg {rMax β Δ : ℝ} (hr : 0 ≤ rMax) (hβ : 0 ≤ β) (hΔ : 0 ≤ Δ) :
    0 ≤ rBlur rMax β Δ := by
  unfold rBlur
  have h1 := alphaAir_le_one hβ hΔ
  nlinarith

theorem rBlur_le_rMax {rMax β Δ : ℝ} (hr : 0 ≤ rMax) (hβ : 0 ≤ β) (hΔ : 0 ≤ Δ) :
    rBlur rMax β Δ ≤ rMax := by
  unfold rBlur
  have hpos := alphaAir_pos β Δ
  nlinarith

/-- OKLCH atmospheric saturation attenuation `σ_air(Δ) = 1 - 0.4 * (1 - α_air(Δ))` (OpenSpec §7.2). -/
noncomputable def sigmaAir (β Δ : ℝ) : ℝ := 1 - 0.4 * (1 - alphaAir β Δ)

theorem sigmaAir_zero (β : ℝ) : sigmaAir β 0 = 1 := by
  simp [sigmaAir, alphaAir_zero]

theorem sigmaAir_bounds {β Δ : ℝ} (hβ : 0 ≤ β) (hΔ : 0 ≤ Δ) :
    0.6 < sigmaAir β Δ ∧ sigmaAir β Δ ≤ 1 := by
  unfold sigmaAir
  have hpos := alphaAir_pos β Δ
  have hle := alphaAir_le_one hβ hΔ
  constructor <;> linarith

end SVGUIFormal
