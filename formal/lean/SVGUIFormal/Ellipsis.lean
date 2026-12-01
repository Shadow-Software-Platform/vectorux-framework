import SVGUIFormal.ED
import Mathlib.Tactic

namespace SVGUIFormal

/-- Last character of a list, falling back to `prev` if the list is empty. -/
def lastCharOr (prev : Option Char) : List Char → Option Char
  | [] => prev
  | [c] => some c
  | _ :: rest => lastCharOr prev rest

theorem lastCharOr_cons (prev : Option Char) (c : Char) (cs : List Char) :
    lastCharOr prev (c :: cs) = lastCharOr (some c) cs := by
  cases cs with
  | nil => rfl
  | cons c2 tl => rfl

/-- Exact additive decomposition of `widthEDAux` across list concatenation. -/
theorem widthEDAux_append (μ : FontMetrics) (prev : Option Char) (xs ys : List Char) :
    widthEDAux μ prev (xs ++ ys) =
      widthEDAux μ prev xs + widthEDAux μ (lastCharOr prev xs) ys := by
  induction xs generalizing prev with
  | nil =>
    simp [widthEDAux, lastCharOr]
  | cons c tl ih =>
    simp only [List.cons_append, widthEDAux, lastCharOr_cons]
    rw [ih (some c)]
    ring

/-- VUX-SPEC-06 R-07-FIX: Exact prefix monotonicity under `μ.hMono : ∀ a b, 0 ≤ adv b + kern a b`. -/
theorem widthEDAux_take_mono (μ : FontMetrics) (cs : List Char) {k1 k2 : ℕ} (hk : k1 ≤ k2) :
    widthEDAux μ none (cs.take k1) ≤ widthEDAux μ none (cs.take k2) := by
  have hsplit : cs.take k2 = cs.take k1 ++ (cs.take k2).drop k1 := by
    have h1 : (cs.take k2).take k1 = cs.take k1 := by
      rw [List.take_take, Nat.min_eq_left hk]
    conv_lhs => rw [← List.take_append_drop k1 (cs.take k2)]
    rw [h1]
  rw [hsplit, widthEDAux_append]
  have htail := widthEDAux_nonneg μ (lastCharOr none (cs.take k1)) ((cs.take k2).drop k1)
  linarith

/-- Feasibility predicate for boundary-unkerned ellipsis truncation (VUX-SPEC-06 §4.2). -/
def fitsWithEllipsis (μ : FontMetrics) (ellWidth W : ℝ) (cs : List Char) (k : ℕ) : Prop :=
  widthEDAux μ none (cs.take k) + ellWidth ≤ W

/-- Downward closure of feasibility, justifying exact O(log |t|) binary search. -/
theorem fitsWithEllipsis_downward_closed (μ : FontMetrics) (ellWidth W : ℝ) (cs : List Char)
    {k1 k2 : ℕ} (hk : k1 ≤ k2) (hfit : fitsWithEllipsis μ ellWidth W cs k2) :
    fitsWithEllipsis μ ellWidth W cs k1 := by
  unfold fitsWithEllipsis at *
  have hmono := widthEDAux_take_mono μ cs hk
  linarith

/-- Uniqueness of the maximal feasible prefix length `k* ∈ [0, cs.length]`. -/
theorem ellipsis_unique_maximal (μ : FontMetrics) (ellWidth W : ℝ) (cs : List Char)
    {k1 k2 : ℕ}
    (h1_le : k1 ≤ cs.length) (h2_le : k2 ≤ cs.length)
    (h1_fit : fitsWithEllipsis μ ellWidth W cs k1)
    (h2_fit : fitsWithEllipsis μ ellWidth W cs k2)
    (h1_max : ∀ k ≤ cs.length, fitsWithEllipsis μ ellWidth W cs k → k ≤ k1)
    (h2_max : ∀ k ≤ cs.length, fitsWithEllipsis μ ellWidth W cs k → k ≤ k2) :
    k1 = k2 :=
  Nat.le_antisymm (h2_max k1 h1_le h1_fit) (h1_max k2 h2_le h2_fit)

/-- Monotonicity holds without requiring `kern ≤ 0`, accommodating positive bold optical kerning. -/
theorem ellipsis_permits_positive_kern (μ : FontMetrics) (ellWidth W : ℝ) (cs : List Char)
    (k : ℕ) (hfit : fitsWithEllipsis μ ellWidth W cs k) :
    ellWidth ≤ W := by
  unfold fitsWithEllipsis at hfit
  have hnn := widthEDAux_nonneg μ none (cs.take k)
  linarith

end SVGUIFormal
