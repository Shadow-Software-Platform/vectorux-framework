import SVGUIFormal.Diffumination
import Mathlib.Analysis.SpecialFunctions.Trigonometric.Basic
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Canonical cosine easing `E(t) = (1 - cos(π t)) / 2` (OpenSpec E.2.3, VUX-SPEC-06 §3.5). -/
noncomputable def cosineEase (t : ℝ) : ℝ := (1 - Real.cos (Real.pi * t)) / 2

theorem cosineEase_zero : cosineEase 0 = 0 := by
  simp [cosineEase]

theorem cosineEase_one : cosineEase 1 = 1 := by
  simp [cosineEase, Real.cos_pi]
  norm_num

theorem cosineEase_bounds (t : ℝ) : 0 ≤ cosineEase t ∧ cosineEase t ≤ 1 := by
  unfold cosineEase
  have h1 := Real.neg_one_le_cos (Real.pi * t)
  have h2 := Real.cos_le_one (Real.pi * t)
  constructor <;> linarith

/-- Presentron focus-pull focal plane trajectory `z_f(t) = z0 + (z1 - z0) * cosineEase(t)`. -/
noncomputable def focusPullZf (z0 z1 t : ℝ) : ℝ := z0 + (z1 - z0) * cosineEase t

theorem focusPullZf_zero (z0 z1 : ℝ) : focusPullZf z0 z1 0 = z0 := by
  simp [focusPullZf, cosineEase_zero]

theorem focusPullZf_one (z0 z1 : ℝ) : focusPullZf z0 z1 1 = z1 := by
  simp [focusPullZf, cosineEase_one]

/-- Optical density clamp `β_clamp(β) = clamp(β, 0.5, 3.0)` (OpenSpec §7.5). -/
def betaClamp (β : ℝ) : ℝ := max 0.5 (min β 3.0)

theorem betaClamp_bounds (β : ℝ) : 0.5 ≤ betaClamp β ∧ betaClamp β ≤ 3.0 := by
  unfold betaClamp
  constructor
  · exact le_max_left _ _
  · exact max_le (by norm_num) (min_le_right _ _)

theorem betaClamp_pos (β : ℝ) : 0 < betaClamp β := by
  have h := (betaClamp_bounds β).1
  linarith

theorem betaClamp_idem (β : ℝ) : betaClamp (betaClamp β) = betaClamp β := by
  have hb := betaClamp_bounds β
  unfold betaClamp at *
  rw [min_eq_left hb.2, max_eq_right hb.1]

/-- Presentron depth-of-field reveal transmittance trajectory: starts attenuated, ends clear (`1.0`). -/
noncomputable def dofReveal (β Δ0 t : ℝ) : ℝ :=
  alphaAir β ((1 - cosineEase t) * Δ0)

theorem dofReveal_zero (β Δ0 : ℝ) : dofReveal β Δ0 0 = alphaAir β Δ0 := by
  simp [dofReveal, cosineEase_zero]

theorem dofReveal_one (β Δ0 : ℝ) : dofReveal β Δ0 1 = 1 := by
  simp [dofReveal, cosineEase_one, alphaAir_zero]

theorem dofReveal_pos (β Δ0 t : ℝ) : 0 < dofReveal β Δ0 t :=
  alphaAir_pos _ _

theorem dofReveal_le_one {β Δ0 : ℝ} (t : ℝ) (hβ : 0 ≤ β) (hΔ : 0 ≤ Δ0) :
    dofReveal β Δ0 t ≤ 1 := by
  unfold dofReveal
  have hc := (cosineEase_bounds t).2
  exact alphaAir_le_one hβ (mul_nonneg (by linarith) hΔ)

end SVGUIFormal
