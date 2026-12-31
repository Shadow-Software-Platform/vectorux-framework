# Numeric State-Space Audit Protocol (Headless Verification)

AI agents authoring VUX interfaces MUST verify layout, contrast, focus, motion, and accessibility numerically in deterministic headless harnesses before shipping or claiming completion.

## 1. `vux-runtime` Headless Verification (`AppTestHarness`)

1. **Mount & Lay Out:** Instantiate `AppTestHarness::new(app, width, height)` with deterministic `VirtualClock`.
2. **UX Equation Audit:** Call `let report = harness.audit_ux(); assert!(report.passed, "{:?}", report.violations);`.
   - Proves `0` sibling/cross-parent overlaps, `0` non-finite rects, `>= 24x24px` interactive targets, WCAG 2.1 AA contrast (`>= 4.5:1` / `>= 3.0:1`), and viewport containment.
3. **RBAC Layout Invariance Assertion:** Snapshot `harness.layout().rects.clone()` under `PermissionPolicy::Allowed`, switch to `ReadOnly` and `Denied`, re-layout, and assert `max(|delta_x|, |delta_y|, |delta_w|, |delta_h|) == 0.0` across every `UiNodeId`.
4. **AccessKit Tree Assertion:** Call `let a11y = harness.build_a11y();` and verify:
   - Every visible interactive widget has a non-empty label, expected `Role` (`Table`, `Tree`, `TabList`, `ComboBox`, `Slider`, `Button`, `TextInput`), and finite bounds.
   - `ReadOnly` nodes carry `is_read_only()`; `Denied` nodes carry `is_disabled()` and denial reason in `description()`.
5. **K-P-4 Motion Verification:** Step `MotionController` with fixed `dt_s = 1.0 / 60.0`:
   - Under `MotionProfile::Full`: verify convergence to target within analytical Lyapunov settle ticks (`SpringStepperQ30`).
   - Under `MotionProfile::Reduce`: verify `zeta >= 1.0` (zero overshoot past target).
   - Under `MotionProfile::Still`: verify 1-tick snap to target (`settled == true`) and static icon endpoint.
6. **Pure-Vector Wireframe & Tier-0 Proof:** Call `harness.render_wireframe()` and `harness.export_tier0_svg(false)`, asserting valid non-empty vectors and zero raster/DOM text tags.

## 2. `vux-genui` Surface Gate Verification

1. Validate surface envelopes against `vux_genui::export_a2ui_json_schema()` (`additionalProperties: false` on all 21 components and 6 messages).
2. Execute `GenUiVerificationGate::verify_and_seal(&surface, vw, vh)` and persist `receipt.layout_sha256`.
3. Include **negative control tests** proving invalid payloads are rejected pre-render:
   - `Table` with `> 4,096` rows or `> 32` columns -> `InvalidComponentProperty`.
   - `TreeView` with `> 1,024` items, `Tabs` with `0` or `> 32` tabs, `Select`/`Combobox` with `> 256` options -> `InvalidComponentProperty`.
   - Empty accessible label on interactive controls -> `MissingAccessibleName`.
   - Contrast `< 4.5:1` or target `< 24x24px` -> `Rejected` with actionable `GenUiRepairDirective`.

## 3. `vux-dsl` Equation VM Verification

For `.vuxdsl` screens, execute `vux dsl test <file.vuxdsl>` and verify:
- Zero compiler/runtime diagnostics on valid springs (`VUX-BRIDGE-SPRING` count `== 0` when `UiTree::from_dsl_world_with_diagnostics` bridges valid `SpringBinding`s into `tree.node_spring_specs`).
- Deterministic JSON-LD / proof receipts committed under `proofs/`.
