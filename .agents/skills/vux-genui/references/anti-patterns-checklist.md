# VUX GenUI & Dense Enterprise Anti-Patterns Checklist

Reject and repair any generated surface or Rust `vux-runtime` view that violates any item below:

## Layout & Information Density
- [ ] **No Card Sprawl Over Tabular Data:** Do NOT render `> 8` homogeneous records as stacked `Card`s when a virtualized `Table` (`UiNodeKind::Table` / `A2uiCatalogKind::Table`) conveys higher scan density with sort, filter, multi-select, column resize, and inline edit.
- [ ] **No Unbounded Collections:** Never exceed catalog bounds (`Table`: `<= 32` cols, `<= 4,096` rows; `TreeView`: `<= 1,024` items; `Tabs`: `1..=32`; `Select`/`Combobox`: `<= 256` options; `SplatView`: `<= 4,096` inline splats).
- [ ] **No Layout-Shifting RBAC Hides:** Never omit controls to represent `ReadOnly` or `Denied` authorization; keep exact `LayoutRect` geometry (`0.0 px` delta) via `PermissionPolicy`.
- [ ] **No Negative-Margin Overlap Hacks:** Use explicit `Row` / `Column` / `Grid` gaps (`>= 8 px`) and verify `0` `SiblingOverlap` violations.

## Interaction, Accessibility & Safety
- [ ] **No Single-Click Destructive Actions Without Guard:** Use `SlideToConfirm` (or explicit `Modal` confirmation with focusable dismiss) for irreversible mutations.
- [ ] **No Unbounded Optimistic State:** Every optimistic mutation MUST use `Optimistic<T>` with deterministic `ClockPort` timeout (`<= 5,000 ms`) and visible rollback notification.
- [ ] **No Unnamed Controls (WCAG 4.1.2):** Every `Button`, `CheckBox`, `Switch`, `Slider`, `SlideToConfirm`, `TextField`, `Select`, `Combobox`, `Table`, `TreeView`, `Tabs`, `Modal`, and `SplatView` MUST have a non-empty accessible label/title/summary.
- [ ] **No Reduced-Motion Violations (`K-P-4`):** Every spring and animated icon MUST resolve through `MotionProfile` (`Still` = 1-tick snap, `Reduce` = `zeta >= 1.0`).

## VectorUX Architecture & Governance
- [ ] **No Un-Gated GenUI Commits:** Never lower `A2uiSurface::to_ui_tree()` straight to screen pixels; always pass through `GenUiVerificationGate::verify_and_seal`.
- [ ] **No Unsafe or Tier-0 Dep Creep (`DIR-02`):** Maintain `#![forbid(unsafe_code)]` across all workspace crates and zero external runtime deps in Tier-0 kernel crates (`vux-math`, `vux-font`, `vux-bsp`, `vux-html`, `vux-render`, `vux-dsl`, `vux-splat`).
- [ ] **No Pure-Vector Violations (`DIR-01`, `DIR-05`):** Zero bitmap icon sheets, zero OS-font bitmap fallbacks, zero hardware Z-buffer assumptions (`0 B`), and full `RenderMode::Wireframe` vector outline support.
