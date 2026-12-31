---
name: vux-genui
description: Author, verify, and repair VUX (VectorUXFramework) GenUI surfaces (A2UI v1.0, AG-UI, MCP Apps) and vux-runtime / vux-dsl pure-vector UIs under Pre-Render Equation Verification Gate, K-P-4 reduced motion, and RBAC layout invariance.
---

# VUX GenUI & Pure-Vector UI Agent Protocol

Use this skill whenever generating, modifying, or verifying UI surfaces for **VUX (VectorUXFramework)** via `vux-genui` (`A2UI v1.0`, `AG-UI`, `MCP Apps`), `vux-runtime` (`Element` builder / `UiTree`), or `vux-dsl` (`.vuxdsl`).

## 1. Non-Negotiable Architecture Invariants

1. **Zero-DOM & Pure Analytical Vectors (`DIR-01`, `DIR-05`):** Emit declarative `A2uiCatalogKind` components, `vux-runtime::builder` elements, or `.vuxdsl` screens only. Never emit raw HTML, arbitrary JS, CSS frameworks, bitmap icon packs, or software Z-buffer assumptions (`0 B` Z-buffer).
2. **Pre-Render Equation Gate First:** Never commit or render an unverified A2UI surface. Every surface MUST pass `GenUiVerificationGate::verify_and_seal(&surface, viewport_w, viewport_h)` returning `VerifiedUiSurface` (zero overlap, `>= 24x24px` touch targets, `>= 4.5:1` / `3.0:1` WCAG AA contrast, viewport containment, non-empty AccessKit names).
3. **K-P-4 Motion Discipline:** Drive Tier-1 widget springs through `MotionController` (`SpringStepperQ30`) respecting `resolve_motion_profile(ua_prefers_reduced, app_profile, override_profile)`:
   - `MotionProfile::Still`: snap immediately in 1 tick (`0` overshoot) and resolve animated icons to terminal progress `1.0`.
   - `MotionProfile::Reduce`: clamp spring damping `zeta >= 1.0` to eliminate overshoot.
4. **RBAC Layout Invariance:** Enforce read-only and denied authorization via `UiNode.permission: PermissionPolicy` (`Element::permission` / `Element::permission_aware`), never by deleting or collapsing controls out of layout.

## 2. 21-Component A2UI v1.0 Catalog Selection Rules

Use `vux_genui::export_a2ui_json_schema()` (Draft 2020-12, `additionalProperties: false`) for constrained decoding across all **21** bounded components:

- **Containers (5):** `Column`, `Row`, `ScrollView`, `Grid` (`1..=24` cols), `Card`.
- **Dense Enterprise Data & Navigation (5):**
  - `Table` (`<= 32` cols, `<= 4,096` rows, `editable`, `filterQuery`, `rowsPath`) — prefer for multi-record ERP/telemetry datasets over repeated cards.
  - `TreeView` (`<= 1,024` items, `selectedPath`) — hierarchical workspaces, file trees, org hierarchies.
  - `Tabs` (`1..=32` labels, `activePath`) — view switching inside bounded height.
  - `Select` (`<= 256` options, `selectedPath`) — finite enumerated choice.
  - `Combobox` (`<= 256` options, `queryPath`) — searchable enumerated choice.
- **Controls & Inputs (6):** `Button`, `CheckBox`, `Switch`, `TextField`, `Slider`, `Modal` (at most 1 open modal per surface, with `>= 1` focusable dismiss control).
- **Content & Visualization (5):** `Text`, `Badge`, `Progress`, `Divider`, `SplatView` (mandatory non-empty `a11ySummary`, `<= 4,096` inline splats, WCAG overlay scrim).

## 3. Single-Turn Verification & Repair Loop

1. Construct or patch the `A2uiSurface` via `CreateSurface`, `UpdateComponents`, and `UpdateDataModel` (RFC 6901 JSON Pointers).
2. Run `GenUiVerificationGate::verify_and_seal(&surface, vw, vh)`.
3. On `VerificationGateFailure::Rejected { feedback, .. }`, read `feedback.directives` and patch **only** the named `componentId` records via `UpdateComponents`:
   - `TouchTargetBelow24px` -> set `minWidth >= 44`, `minHeight >= 36`.
   - `ContrastBelowWcagAa` / `NonTextContrastBelow3To1` -> adjust OKLCH/sRGB8 fg/bg pair to `>= 4.5:1` text / `>= 3.0:1` UI chrome.
   - `SiblingOverlap` -> remove negative margins, set container `gap >= 12`.
   - `MissingAccessibleName` -> populate non-empty `label`, `title`, or `placeholder`.
   - `INV-SPLAT-03` / `INV-SPLAT-04` -> add dark `overlayScrimColor` and non-empty `a11ySummary`.
4. Re-run `verify_and_seal` until `Ok(VerifiedUiSurface)` with deterministic `layout_sha256`.

## 4. Reference Specifications

Read these focused references before implementing enterprise or dense data workflows:
- [rbac-and-optimistic.md](references/rbac-and-optimistic.md) — `PermissionPolicy` (`0.0 px` layout invariance) and `Optimistic<T>` bounded `5,000 ms` `ClockPort` rollback.
- [numeric-state-space-audit.md](references/numeric-state-space-audit.md) — Headless numerical verification via `AppTestHarness`, `UxAuditReport`, `build_accesskit_tree_update`, and `vux dsl test`.
- [anti-patterns-checklist.md](references/anti-patterns-checklist.md) — Pre-ship rejection checklist for dense enterprise UIs and GenUI surfaces.
