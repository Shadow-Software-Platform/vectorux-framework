import Mathlib.Data.Real.Basic
import Mathlib.Data.List.Perm.Basic
import Mathlib.Tactic

namespace SVGUIFormal

/-- Renderable painter item with effective depth `zEff` and unique document pre-order index. -/
structure PaintItem where
  zEff : ℝ
  preOrder : ℕ
  deriving DecidableEq

/-- Canonical painter strict order `<_paint`: ascending `zEff`, tie-broken by `preOrder` (OpenSpec §6). -/
def paintPrec (a b : PaintItem) : Prop :=
  a.zEff < b.zEff ∨ (a.zEff = b.zEff ∧ a.preOrder < b.preOrder)

theorem paintPrec_irrefl (a : PaintItem) : ¬ paintPrec a a := by
  rintro (hlt | ⟨_, hpre⟩)
  · exact lt_irrefl a.zEff hlt
  · exact Nat.lt_irrefl a.preOrder hpre

theorem paintPrec_asymm {a b : PaintItem} (hab : paintPrec a b) : ¬ paintPrec b a := by
  intro hba
  rcases hab with h1 | ⟨heq1, hp1⟩
  · rcases hba with h2 | ⟨heq2, _⟩
    · exact lt_asymm h1 h2
    · exact ne_of_lt h1 heq2.symm
  · rcases hba with h2 | ⟨_, hp2⟩
    · exact ne_of_lt h2 heq1
    · exact Nat.lt_asymm hp1 hp2

theorem paintPrec_trans {a b c : PaintItem}
    (hab : paintPrec a b) (hbc : paintPrec b c) : paintPrec a c := by
  rcases hab with h1 | ⟨heq1, hp1⟩
  · rcases hbc with h2 | ⟨heq2, _⟩
    · exact Or.inl (lt_trans h1 h2)
    · exact Or.inl (heq2 ▸ h1)
  · rcases hbc with h2 | ⟨heq2, hp2⟩
    · exact Or.inl (heq1.symm ▸ h2)
    · exact Or.inr ⟨heq1.trans heq2, Nat.lt_trans hp1 hp2⟩

/-- Trichotomy of `<_paint` on items with distinct document pre-order indices (OpenSpec R-06). -/
theorem paintPrec_trichotomy {a b : PaintItem}
    (huniq : a.preOrder = b.preOrder → a = b) :
    paintPrec a b ∨ a = b ∨ paintPrec b a := by
  rcases lt_trichotomy a.zEff b.zEff with hlt | heq | hgt
  · exact Or.inl (Or.inl hlt)
  · rcases Nat.lt_trichotomy a.preOrder b.preOrder with hp_lt | hp_eq | hp_gt
    · exact Or.inl (Or.inr ⟨heq, hp_lt⟩)
    · exact Or.inr (Or.inl (huniq hp_eq))
    · exact Or.inr (Or.inr (Or.inr ⟨heq.symm, hp_gt⟩))
  · exact Or.inr (Or.inr (Or.inl hgt))

/-- Determinism of painter sort: any two strictly `<_paint`-sorted permutations are identical. -/
theorem paintOrder_deterministic :
    ∀ {xs ys : List PaintItem},
      xs.Perm ys →
      xs.Pairwise paintPrec →
      ys.Pairwise paintPrec →
      xs = ys
  | [], [], _, _, _ => rfl
  | [], _ :: _, hperm, _, _ => absurd hperm.length_eq (by simp)
  | _ :: _, [], hperm, _, _ => absurd hperm.length_eq (by simp)
  | x :: xs, y :: ys, hperm, hpx, hpy => by
    have hxy : x = y := by
      have hx_in : x ∈ y :: ys := hperm.subset (by simp)
      have hy_in : y ∈ x :: xs := hperm.symm.subset (by simp)
      simp only [List.mem_cons] at hx_in hy_in
      rcases hx_in with rfl | hx_ys
      · rfl
      · rcases hy_in with hEq | hy_xs
        · exact hEq.symm
        · have h1 : paintPrec y x := (List.pairwise_cons.mp hpy).1 x hx_ys
          have h2 : paintPrec x y := (List.pairwise_cons.mp hpx).1 y hy_xs
          exact False.elim (paintPrec_asymm h1 h2)
    subst hxy
    have htail_perm : xs.Perm ys := (List.perm_cons x).mp hperm
    have htail_eq := paintOrder_deterministic htail_perm
      (List.pairwise_cons.mp hpx).2 (List.pairwise_cons.mp hpy).2
    rw [htail_eq]

end SVGUIFormal
