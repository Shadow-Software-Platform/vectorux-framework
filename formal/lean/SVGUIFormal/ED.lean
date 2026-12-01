import Mathlib.Data.Real.Basic
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Canonical motion profile enumeration (OpenSpec R-11, VUX-SPEC-06 §3.1). -/
inductive MotionProfile where
  | full
  | reduce
  | still
  deriving DecidableEq, Repr

/-- Effective Display tuple (W, H, rho, d_v, gamma, M). -/
structure ED where
  W : ℝ
  H : ℝ
  rho : ℝ
  dv : ℝ
  gamma : ℝ
  M : MotionProfile
  hW : 0 ≤ W
  hH : 0 ≤ H
  hrho : 0 < rho
  hdv : 0 < dv

theorem W_nonneg (e : ED) : 0 ≤ e.W := e.hW

theorem H_nonneg (e : ED) : 0 ≤ e.H := e.hH

/-- Shared monotonic font metric table consumed identically by renderer and NRE (VUX-SPEC-06 R-07-FIX). -/
structure FontMetrics where
  adv : Char → ℝ
  kern : Char → Char → ℝ
  hAdv : ∀ c, 0 ≤ adv c
  /-- Exact necessary-and-sufficient monotonicity invariant (L-2002, replaces legacy R-07). -/
  hMono : ∀ a b, 0 ≤ adv b + kern a b

def widthEDAux (μ : FontMetrics) (prev : Option Char) : List Char → ℝ
  | [] => 0
  | c :: cs =>
    let step := match prev with
      | none => μ.adv c
      | some p => μ.adv c + μ.kern p c
    step + widthEDAux μ (some c) cs

def widthED (t : String) (μ : FontMetrics) : ℝ :=
  widthEDAux μ none t.toList

theorem widthEDAux_nonneg (μ : FontMetrics) (prev : Option Char) (cs : List Char) :
    0 ≤ widthEDAux μ prev cs := by
  induction cs generalizing prev with
  | nil => simp [widthEDAux]
  | cons c tl ih =>
    simp only [widthEDAux]
    have hstep : 0 ≤ match prev with
      | none => μ.adv c
      | some p => μ.adv c + μ.kern p c := by
      cases prev with
      | none => exact μ.hAdv c
      | some p => exact μ.hMono p c
    exact add_nonneg hstep (ih (some c))

theorem widthED_nonneg (t : String) (μ : FontMetrics) : 0 ≤ widthED t μ :=
  widthEDAux_nonneg μ none t.toList

end SVGUIFormal
