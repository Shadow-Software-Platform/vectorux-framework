import Mathlib.Data.Real.Basic
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Axis-aligned 2D bounding box in ED-units (w >= 0, h >= 0). -/
structure BoundingBox where
  x : ℝ
  y : ℝ
  w : ℝ
  h : ℝ
  hw : 0 ≤ w
  hh : 0 ≤ h

def left (b : BoundingBox) : ℝ := b.x
def right (b : BoundingBox) : ℝ := b.x + b.w
def top (b : BoundingBox) : ℝ := b.y
def bottom (b : BoundingBox) : ℝ := b.y + b.h

theorem left_le_right (b : BoundingBox) : left b ≤ right b := by
  simp only [left, right]; linarith [b.hw]

theorem top_le_bottom (b : BoundingBox) : top b ≤ bottom b := by
  simp only [top, bottom]; linarith [b.hh]

def nonOverlap (a b : BoundingBox) : Prop :=
  right a ≤ left b ∨ right b ≤ left a ∨ bottom a ≤ top b ∨ bottom b ≤ top a

theorem nonOverlap_symm {a b : BoundingBox} (h : nonOverlap a b) : nonOverlap b a := by
  rcases h with h1 | h2 | h3 | h4
  · exact Or.inr (Or.inl h1)
  · exact Or.inl h2
  · exact Or.inr (Or.inr (Or.inr h3))
  · exact Or.inr (Or.inr (Or.inl h4))

theorem right_le_left_of_chain {a b c : BoundingBox}
    (hab : right a ≤ left b) (hbc : right b ≤ left c) : right a ≤ left c := by
  linarith [left_le_right b]

theorem overlap_transitivity_axis {a b c : BoundingBox}
    (hab : right a ≤ left b) (hbc : right b ≤ left c) : nonOverlap a c :=
  Or.inl (right_le_left_of_chain hab hbc)

def contained (a b : BoundingBox) : Prop :=
  left b ≤ left a ∧ right a ≤ right b ∧ top b ≤ top a ∧ bottom a ≤ bottom b

theorem contained_refl (a : BoundingBox) : contained a a :=
  ⟨le_rfl, le_rfl, le_rfl, le_rfl⟩

theorem contained_trans {a b c : BoundingBox}
    (hab : contained a b) (hbc : contained b c) : contained a c :=
  ⟨le_trans hbc.1 hab.1, le_trans hab.2.1 hbc.2.1,
   le_trans hbc.2.2.1 hab.2.2.1, le_trans hab.2.2.2 hbc.2.2.2⟩

theorem containment_preserves_nonOverlap {a a' b b' : BoundingBox}
    (ha : contained a' a) (hb : contained b' b) (h : nonOverlap a b) :
    nonOverlap a' b' := by
  rcases h with h1 | h2 | h3 | h4
  · exact Or.inl (by linarith [ha.2.1, hb.1])
  · exact Or.inr (Or.inl (by linarith [hb.2.1, ha.1]))
  · exact Or.inr (Or.inr (Or.inl (by linarith [ha.2.2.2, hb.2.2.1])))
  · exact Or.inr (Or.inr (Or.inr (by linarith [hb.2.2.2, ha.2.2.1])))

end SVGUIFormal
