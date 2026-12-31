# RBAC Layout Invariance & Deterministic Optimistic UI

## 1. PermissionPolicy (`vux_runtime::PermissionPolicy`)

Enterprise screens MUST NOT shift coordinates when switching operator roles (`Admin` -> `Auditor` -> `Viewer`). Shifting or removing buttons/inputs induces misclicks, breaks spatial muscle memory, and corrupts visual regression baselines.

### Contract
- Attach `PermissionPolicy` to any `Element` via:
  - `.permission(PermissionPolicy::Allowed)`
  - `.permission(PermissionPolicy::read_only("Auditor role is read-only"))`
  - `.permission(PermissionPolicy::denied("Requires release-approver role"))`
  - or `.permission_aware(can_edit, "Requires write scope")`
- **Guaranteed `0.0 px` Geometry Delta:** `node_layout_fingerprint` and `to_taffy_style` ignore `UiNode.permission`, so `ComputedLayout.rects` is bit-identical across `Allowed`, `ReadOnly`, and `Denied`.
- **Interactive Gating:** All mutation entrypoints (`handle_click_on_2d`, `handle_drag_on`, `handle_text_input`, `handle_edit_key`, `activate_focused`, `nudge_focused`, `select_option`, `start_table_cell_edit`, `SlideToConfirm`) check `node.permission.allows_mutation()` and emit `UiEvent::PermissionDenied { node_id, reason }` instead of mutating state.
- **Accessibility Mapping (`a11y.rs`):**
  - `PermissionPolicy::ReadOnly { reason }` -> `ak.set_read_only()` + appends `reason` to `ak.set_description(...)`.
  - `PermissionPolicy::Denied { reason }` -> `ak.set_disabled()` + appends `reason` to `ak.set_description(...)`.
- **Visual Indicator (`renderer.rs`):** Draws an analytical pure-vector lock/muted affordance inside existing bounds without altering box geometry (works in both `Solid` and `Wireframe` modes).

## 2. High-Intent Confirmation (`UiNodeKind::SlideToConfirm`)

Use `slide_to_confirm(label, confirm_label, action_id)` for irreversible actions (production deploy, ledger purge, key rotation) instead of single-click danger buttons:
- Minimum geometry: `>= 220x44 px` rail, `>= 36x36 px` analytical vector thumb.
- Drag release `< threshold` (default `0.85`): no `UiEvent::SlideConfirmed`; spring snaps back to `0.0` (immediate `0.0` under `MotionProfile::Still`).
- Drag release `>= threshold`: latches `confirmed = true`, `progress = 1.0`, emits `UiEvent::SlideConfirmed`.
- Keyboard accessibility (WCAG 2.1.1): `ArrowRight` increments `+0.2`, `Enter`/`Space` confirms, `Escape`/`ArrowLeft` resets to `0.0`; AccessKit exposes `Role::Slider` (`0..100`).

## 3. Bounded Optimistic UI (`vux_runtime::Optimistic<T>`)

Never freeze high-frequency enterprise selectors, inline table edits, or toggles behind blocking spinners, and never leave stale unconfirmed state indefinitely.

```rust
use vux_runtime::{ClockPort, Optimistic, VirtualClock};

let mut status = Optimistic::with_default_timeout(String::from("open")); // 5_000 ms cap
let tx = status.apply(String::from("approved"), clock.now_ms());
// UI immediately renders status.display_value() == "approved" with pending indicator.
// On server ACK:
let _ = status.commit(tx, String::from("approved"));
// On periodic timer tick (or VirtualClock advance in tests):
if let Some(rollback) = status.tick(clock.now_ms()) {
    // Reverted cleanly to rollback.reverted_to; surface rollback.reason in ToastStack.
}
```

### Rules
1. Always stamp `apply` and `tick` from `ClockPort` (`SystemClock` in production, `VirtualClock` in deterministic tests).
2. Always honor `commit(tx_id, authoritative)` return value; stale out-of-order ACKs from superseded transactions return `false` and are discarded cleanly.
3. Never exceed `5_000 ms` unconfirmed optimistic lifetime without explicit domain justification.
