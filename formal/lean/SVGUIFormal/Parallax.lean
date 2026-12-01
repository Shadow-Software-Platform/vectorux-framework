import SVGUIFormal.ED
import SVGUIFormal.Geometry
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Canonical parallax scale factor (ADR-15 / CONTRA-01 ratified: `still = 0.0`, `reduce = 0.3`, `full = 1.0`). -/
def parallaxScale : MotionProfile → ℝ
  | .full => 1
  | .reduce => 0.3
  | .still => 0

/-- Affine focus-invariant horizontal parallax offset (OpenSpec §8.3, VUX-SPEC-06 §3.4). -/
noncomputable def parallaxOffsetX (M : MotionProfile) (k zf zc z uc : ℝ) : ℝ :=
  parallaxScale M * k * ((zf - z) / (zf + zc)) * uc

/-- Affine focus-invariant vertical parallax offset (OpenSpec §8.3, VUX-SPEC-06 §3.4). -/
noncomputable def parallaxOffsetY (M : MotionProfile) (k zf zc z vc : ℝ) : ℝ :=
  parallaxScale M * k * ((zf - z) / (zf + zc)) * vc

/-- Focus invariance: elements at the focal plane `z = zf` never translate. -/
theorem parallaxOffset_focus_invariant (M : MotionProfile) (k zf zc uc vc : ℝ) :
    parallaxOffsetX M k zf zc zf uc = 0 ∧ parallaxOffsetY M k zf zc zf vc = 0 := by
  simp [parallaxOffsetX, parallaxOffsetY]

/-- ADR-15 / CONTRA-01: `MotionProfile.still` produces exact zero parallax shift at all depths. -/
theorem parallaxOffset_still_zero (k zf zc z uc vc : ℝ) :
    parallaxOffsetX .still k zf zc z uc = 0 ∧ parallaxOffsetY .still k zf zc z vc = 0 := by
  simp [parallaxOffsetX, parallaxOffsetY, parallaxScale]

/-- `MotionProfile.reduce` scales full parallax shift by exactly `0.3`. -/
theorem parallaxOffset_reduce_scale (k zf zc z uc : ℝ) :
    parallaxOffsetX .reduce k zf zc z uc = 0.3 * parallaxOffsetX .full k zf zc z uc := by
  simp [parallaxOffsetX, parallaxScale]; ring

/-- Strict anti-monotonicity in depth `z`: foreground (`z < zf`) tracks viewer, background (`z > zf`) counter-tracks. -/
theorem parallaxOffset_strict_antitone (M : MotionProfile) {k zf zc z1 z2 uc : ℝ}
    (hsk : 0 < parallaxScale M * k) (hden : 0 < zf + zc) (huc : 0 < uc) (hz : z1 < z2) :
    parallaxOffsetX M k zf zc z2 uc < parallaxOffsetX M k zf zc z1 uc := by
  unfold parallaxOffsetX
  have hnum : zf - z2 < zf - z1 := by linarith
  have hdiv : (zf - z2) / (zf + zc) < (zf - z1) / (zf + zc) :=
    div_lt_div_of_pos_right hnum hden
  have hmul1 : parallaxScale M * k * ((zf - z2) / (zf + zc)) <
      parallaxScale M * k * ((zf - z1) / (zf + zc)) :=
    mul_lt_mul_of_pos_left hdiv hsk
  exact mul_lt_mul_of_pos_right hmul1 huc

/-- Pure translation of a bounding box by `(dx, dy)`. -/
def translateBox (b : BoundingBox) (dx dy : ℝ) : BoundingBox :=
  ⟨b.x + dx, b.y + dy, b.w, b.h, b.hw, b.hh⟩

/-- Uniform parallax translation of coplanar boxes (`z_a = z_b`) preserves non-overlap. -/
theorem parallax_preserves_nonOverlap {a b : BoundingBox} (dx dy : ℝ) (h : nonOverlap a b) :
    nonOverlap (translateBox a dx dy) (translateBox b dx dy) := by
  rcases h with h1 | h2 | h3 | h4
  · exact Or.inl (by simp only [translateBox, left, right] at *; linarith)
  · exact Or.inr (Or.inl (by simp only [translateBox, left, right] at *; linarith))
  · exact Or.inr (Or.inr (Or.inl (by simp only [translateBox, top, bottom] at *; linarith)))
  · exact Or.inr (Or.inr (Or.inr (by simp only [translateBox, top, bottom] at *; linarith)))

end SVGUIFormal
