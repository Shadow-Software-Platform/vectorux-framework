import SVGUIFormal.Geometry
import Mathlib.Tactic

noncomputable section

namespace SVGUIFormal

/-- Compute available width after subtracting `(n - 1)` inter-panel gaps (OpenSpec A.4.3). -/
def availableWidth (n : ℕ) (wContent gap : ℝ) : ℝ :=
  if n ≤ 1 then wContent else wContent - ((n - 1 : ℕ) : ℝ) * gap

/-- Recursive placement of horizontal panels left-to-right with gap `g`. -/
def layoutHPanelsAux (x y h g : ℝ) (hh : 0 ≤ h) :
    (ws : List ℝ) → (∀ w ∈ ws, 0 ≤ w) → List BoundingBox
  | [], _ => []
  | w :: rest, hws =>
    let hw : 0 ≤ w := hws w (by simp)
    let box : BoundingBox := ⟨x, y, w, h, hw, hh⟩
    let hrest : ∀ u ∈ rest, 0 ≤ u := fun u hu => hws u (by simp [hu])
    box :: layoutHPanelsAux (x + w + g) y h g hh rest hrest

theorem layoutHPanelsAux_left_ge (x y h g : ℝ) (hh : 0 ≤ h) (hg : 0 ≤ g)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w) :
    ∀ b ∈ layoutHPanelsAux x y h g hh ws hws, x ≤ left b := by
  induction ws generalizing x with
  | nil =>
    intro b hb
    simp [layoutHPanelsAux] at hb
  | cons w rest ih =>
    intro b hb
    simp only [layoutHPanelsAux, List.mem_cons] at hb
    rcases hb with rfl | hb'
    · simp [left]
    · have hw : 0 ≤ w := hws w (by simp)
      have hrest : ∀ u ∈ rest, 0 ≤ u := fun u hu => hws u (by simp [hu])
      have hge := ih (x + w + g) hrest b hb'
      linarith

/-- Every earlier panel in an `hpanels` layout lies strictly to the left (edge-adjacent) of every later panel. -/
theorem hpanels_pairwise_right_le_left (x y h g : ℝ) (hh : 0 ≤ h) (hg : 0 ≤ g)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w) :
    (layoutHPanelsAux x y h g hh ws hws).Pairwise (fun a b => right a ≤ left b) := by
  induction ws generalizing x with
  | nil =>
    simp [layoutHPanelsAux]
  | cons w rest ih =>
    simp only [layoutHPanelsAux, List.pairwise_cons]
    refine ⟨?_, ih (x + w + g) (fun u hu => hws u (by simp [hu]))⟩
    intro b hb
    have hrest : ∀ u ∈ rest, 0 ≤ u := fun u hu => hws u (by simp [hu])
    have hge := layoutHPanelsAux_left_ge (x + w + g) y h g hh hg rest hrest b hb
    simp only [right]
    linarith

/-- OpenSpec A.4.5: All pairs of panels emitted by `hpanels` are strictly non-overlapping. -/
theorem hpanels_pairwise_nonOverlap (x y h g : ℝ) (hh : 0 ≤ h) (hg : 0 ≤ g)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w) :
    (layoutHPanelsAux x y h g hh ws hws).Pairwise nonOverlap :=
  (hpanels_pairwise_right_le_left x y h g hh hg ws hws).imp (fun hle => Or.inl hle)

/-- Sum of panel widths plus gaps equals total span of `layoutHPanelsAux`. -/
def hpanelsTotalSpan (g : ℝ) : List ℝ → ℝ
  | [] => 0
  | [w] => w
  | w :: rest => w + g + hpanelsTotalSpan g rest

theorem layoutHPanelsAux_right_le_span (x y h g : ℝ) (hh : 0 ≤ h) (hg : 0 ≤ g)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w) :
    ∀ b ∈ layoutHPanelsAux x y h g hh ws hws, right b ≤ x + hpanelsTotalSpan g ws := by
  induction ws generalizing x with
  | nil =>
    intro b hb
    simp [layoutHPanelsAux] at hb
  | cons w rest ih =>
    cases rest with
    | nil =>
      intro b hb
      simp [layoutHPanelsAux] at hb
      subst hb
      simp [right, hpanelsTotalSpan]
    | cons w2 rest2 =>
      intro b hb
      simp only [layoutHPanelsAux, List.mem_cons] at hb
      have hw : 0 ≤ w := hws w (by simp)
      have hw2 : 0 ≤ w2 := hws w2 (by simp)
      have hrest : ∀ u ∈ w2 :: rest2, 0 ≤ u := fun u hu => hws u (by simp [hu])
      rcases hb with rfl | hb'
      · simp only [right, hpanelsTotalSpan]
        have hspan_nonneg : 0 ≤ hpanelsTotalSpan g (w2 :: rest2) := by
          have hb2 : (⟨x + w + g, y, w2, h, hw2, hh⟩ : BoundingBox) ∈
              layoutHPanelsAux (x + w + g) y h g hh (w2 :: rest2) hrest := by
            simp [layoutHPanelsAux]
          have hle := ih (x + w + g) hrest _ hb2
          simp only [right] at hle
          linarith
        linarith
      · have hle := ih (x + w + g) hrest b hb'
        simp only [hpanelsTotalSpan]
        linarith

/-- Every panel emitted by `layoutHPanelsAux` shares the parent's vertical span `[y, y + h]`. -/
theorem layoutHPanelsAux_top_bottom (x y h g : ℝ) (hh : 0 ≤ h)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w) :
    ∀ b ∈ layoutHPanelsAux x y h g hh ws hws, top b = y ∧ bottom b = y + h := by
  induction ws generalizing x with
  | nil =>
    intro b hb
    simp [layoutHPanelsAux] at hb
  | cons w rest ih =>
    intro b hb
    simp only [layoutHPanelsAux, List.mem_cons] at hb
    rcases hb with rfl | hb'
    · simp [top, bottom]
    · exact ih (x + w + g) (fun u hu => hws u (by simp [hu])) b hb'

/-- Every panel in `hpanels` is contained in the parent container when `hpanelsTotalSpan g ws ≤ wContent`. -/
theorem hpanels_contained_in_parent (x y wContent h g : ℝ)
    (hwC : 0 ≤ wContent) (hh : 0 ≤ h) (hg : 0 ≤ g)
    (ws : List ℝ) (hws : ∀ w ∈ ws, 0 ≤ w)
    (hfit : hpanelsTotalSpan g ws ≤ wContent) :
    ∀ b ∈ layoutHPanelsAux x y h g hh ws hws,
      contained b ⟨x, y, wContent, h, hwC, hh⟩ := by
  intro b hb
  have hL := layoutHPanelsAux_left_ge x y h g hh hg ws hws b hb
  have hR := layoutHPanelsAux_right_le_span x y h g hh hg ws hws b hb
  have hY := layoutHPanelsAux_top_bottom x y h g hh ws hws b hb
  refine ⟨?_, ?_, ?_, ?_⟩
  · change x ≤ left b; exact hL
  · simp only [right] at hR ⊢; linarith
  · change y ≤ top b; linarith [hY.1]
  · change bottom b ≤ y + h; linarith [hY.2]

end SVGUIFormal
