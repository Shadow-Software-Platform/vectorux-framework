//! **Pre-Render Equation Verification Gate** (`VUX-SPEC-09` ADR-21).
//!
//! VectorUX's unique 2026 GenUI differentiator: BEFORE any LLM-generated A2UI / AG-UI surface
//! reaches the user's screen, this gate solves real Taffy Flexbox/Grid + Parley OpenType layout
//! and verifies every UX invariant mathematically:
//! 1. Finite, positive viewport & geometry (zero `NaN`/`Inf` bypasses)
//! 2. Zero sibling OR cross-parent overlap
//! 3. WCAG 2.2 SC 2.5.8 `>= 24x24px` interactive touch targets
//! 4. WCAG 2.1 AA `>= 4.5:1` contrast (`>= 3.0:1` for `>= 24px` or `>= 18.66px @ 700+`)
//! 5. Viewport containment (`0..viewport_w`, `0..viewport_h`)
//! 6. Real AccessKit tree integrity (non-empty tree, valid focus target, finite bounds,
//!    and WCAG 4.1.2 non-empty accessible names on all visible interactive controls!)
//!
//! If any equation fails, the surface is **BLOCKED** and a structured [`GenUiRepairFeedback`]
//! JSON payload + actionable LLM repair prompt is returned so the agent can self-heal in one turn!

use accesskit::Role;
use serde::{Deserialize, Serialize};
use vux_math::Sha256Hasher;
use vux_runtime::{
    ComputedLayout, TaffyLayoutEngine, UiTree, UxAuditReport, UxViolation, UxViolationKind,
    build_accesskit_tree_update,
};

use crate::a2ui::{A2uiError, A2uiSurface};

/// Single structured repair directive emitted for one UX equation failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenUiRepairDirective {
    pub component_id: String,
    pub violation_kind: String,
    pub detail: String,
    pub suggested_fix: String,
}

/// Machine-readable repair payload returned to an LLM agent when a GenUI surface is rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenUiRepairFeedback {
    pub surface_id: String,
    pub revision: u64,
    pub violation_count: usize,
    pub directives: Vec<GenUiRepairDirective>,
    pub repair_prompt: String,
}

/// Cryptographic & geometric proof receipt emitted when a surface PASSES the Verification Gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedSurfaceReceipt {
    pub surface_id: String,
    pub revision: u64,
    pub checked_nodes: usize,
    pub a11y_node_count: usize,
    pub viewport: [u32; 2],
    pub layout_sha256: String,
}

/// Outcome of passing an LLM-generated surface through [`GenUiVerificationGate`].
#[allow(clippy::large_enum_variant)]
pub enum VerificationGateResult {
    Approved {
        tree: UiTree,
        layout: ComputedLayout,
        audit: UxAuditReport,
        receipt: VerifiedSurfaceReceipt,
    },
    Rejected {
        audit: UxAuditReport,
        feedback: GenUiRepairFeedback,
    },
    InvalidSurface(A2uiError),
}

/// Stateful reusable Pre-Render Equation Verification Gate owning a `TaffyLayoutEngine`.
pub struct GenUiVerificationGate {
    pub layout_engine: TaffyLayoutEngine,
}

impl Default for GenUiVerificationGate {
    fn default() -> Self {
        Self::new()
    }
}

impl GenUiVerificationGate {
    pub fn new() -> Self {
        Self {
            layout_engine: TaffyLayoutEngine::new(),
        }
    }

    /// Lowers `surface` into a `UiTree`, computes real Taffy + Parley layout for
    /// `(viewport_w, viewport_h)`, runs full UX equation audits + AccessKit integrity verification,
    /// and either approves with a SHA-256 layout receipt OR rejects with exact LLM repair directives.
    pub fn verify_surface(
        &mut self,
        surface: &A2uiSurface,
        viewport_w: f32,
        viewport_h: f32,
    ) -> VerificationGateResult {
        if !viewport_w.is_finite()
            || !viewport_h.is_finite()
            || viewport_w <= 0.0
            || viewport_h <= 0.0
            || viewport_w > 16_384.0
            || viewport_h > 16_384.0
        {
            return VerificationGateResult::InvalidSurface(A2uiError::InvalidProtocolMessage(
                format!(
                    "viewport dimensions must be finite in (0, 16384], got {viewport_w}x{viewport_h}"
                ),
            ));
        }

        let tree = match surface.to_ui_tree() {
            Ok(t) => t,
            Err(e) => return VerificationGateResult::InvalidSurface(e),
        };
        let layout = self.layout_engine.compute(&tree, viewport_w, viewport_h);
        let mut audit = layout.audit_ux_equations(&tree);
        let a11y = build_accesskit_tree_update(&tree, &layout);

        let mut directives: Vec<GenUiRepairDirective> = audit
            .violations
            .iter()
            .map(build_repair_directive)
            .collect();

        // Real AccessKit & full-tree accessibility integrity checks (WCAG 4.1.2 Name, Role, Value + bounds/focus)
        let a11y_directives = audit_accesskit_tree(surface, &tree, &layout, &a11y);
        if !a11y_directives.is_empty() {
            audit.passed = false;
            directives.extend(a11y_directives);
        }

        if !audit.passed || !directives.is_empty() {
            let mut prompt = format!(
                "VectorUX Pre-Render Equation Gate REJECTED surface '{}' (rev {}) with {} UX violation(s). Fix ONLY the failing components via A2UI updateComponents:\n",
                surface.surface_id,
                surface.revision,
                directives.len()
            );
            for (i, d) in directives.iter().enumerate() {
                prompt.push_str(&format!(
                    "{}. [{}] component '{}': {} -> FIX: {}\n",
                    i + 1,
                    d.violation_kind,
                    d.component_id,
                    d.detail,
                    d.suggested_fix
                ));
            }
            return VerificationGateResult::Rejected {
                audit,
                feedback: GenUiRepairFeedback {
                    surface_id: surface.surface_id.clone(),
                    revision: surface.revision,
                    violation_count: directives.len(),
                    directives,
                    repair_prompt: prompt,
                },
            };
        }

        let layout_sha256 = hash_computed_layout(&surface.surface_id, surface.revision, &layout);
        let receipt = VerifiedSurfaceReceipt {
            surface_id: surface.surface_id.clone(),
            revision: surface.revision,
            checked_nodes: audit.checked_nodes,
            a11y_node_count: a11y.nodes.len(),
            viewport: [viewport_w.round() as u32, viewport_h.round() as u32],
            layout_sha256,
        };

        VerificationGateResult::Approved {
            tree,
            layout,
            audit,
            receipt,
        }
    }
}

fn audit_accesskit_tree(
    surface: &A2uiSurface,
    tree: &UiTree,
    layout: &ComputedLayout,
    a11y: &accesskit::TreeUpdate,
) -> Vec<GenUiRepairDirective> {
    use vux_runtime::UiNodeKind;

    let mut out = Vec::new();
    let surface_root_id = tree
        .get(tree.root)
        .and_then(|r| r.children.first().copied());
    let root_node_visible = surface_root_id
        .and_then(|id| tree.get(id))
        .is_some_and(|n| n.visible);
    let lowered_published = a11y
        .nodes
        .iter()
        .filter(|(id, _)| id.0 != tree.root && layout.rects.contains_key(&id.0))
        .count();
    if a11y.nodes.is_empty() || !root_node_visible || lowered_published == 0 {
        out.push(GenUiRepairDirective {
            component_id: surface.root_id.clone(),
            violation_kind: String::from("AccessKitTreeEmpty"),
            detail: String::from(
                "Compiled AccessKit accessibility tree has no visible laid-out surface nodes",
            ),
            suggested_fix: String::from(
                "Ensure the surface root component and at least one child are visible and laid out.",
            ),
        });
        return out;
    }

    let present_ids: std::collections::BTreeSet<accesskit::NodeId> =
        a11y.nodes.iter().map(|(id, _)| *id).collect();
    if !present_ids.contains(&a11y.focus) {
        out.push(GenUiRepairDirective {
            component_id: String::from("root"),
            violation_kind: String::from("AccessKitInvalidFocus"),
            detail: format!("AccessKit focus node {:?} is missing from published node set", a11y.focus),
            suggested_fix: String::from("Focus an existing visible interactive node or the root container."),
        });
    }

    // 1. Validate bounds finiteness & non-negativity across all published AccessKit nodes
    for (ak_id, ak_node) in &a11y.nodes {
        let comp_key = tree
            .get(ak_id.0)
            .map(|n| n.key.clone())
            .unwrap_or_else(|| format!("node_{}", ak_id.0));

        if let Some(b) = ak_node.bounds()
            && (!b.x0.is_finite()
                || !b.y0.is_finite()
                || !b.x1.is_finite()
                || !b.y1.is_finite()
                || b.x1 < b.x0
                || b.y1 < b.y0)
        {
            out.push(GenUiRepairDirective {
                component_id: comp_key.clone(),
                violation_kind: String::from("AccessKitNonFiniteBounds"),
                detail: format!("AccessKit node '{comp_key}' has invalid bounds {b:?}"),
                suggested_fix: format!("Provide finite non-negative layout dimensions on component '{comp_key}'."),
            });
        }
    }

    // 2. Audit ALL effectively-visible interactive controls & open Modals (including background
    // controls beneath open Modals so a Modal cannot hide unlabelled background buttons, while
    // skipping inert subtrees inside `visible: false` ancestors or `Modal { open: false }`!).
    let mut active_nodes: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    let mut walk_stack = vec![tree.root];
    while let Some(nid) = walk_stack.pop() {
        let Some(node) = tree.get(nid) else {
            continue;
        };
        if !node.visible || !active_nodes.insert(nid) {
            continue;
        }
        if matches!(node.kind, UiNodeKind::Modal { open: false, .. }) {
            continue;
        }
        for &cid in &node.children {
            walk_stack.push(cid);
        }
    }

    let mut reported_names: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    for nid in active_nodes {
        let Some(node) = tree.get(nid) else {
            continue;
        };
        let role_tag = match &node.kind {
            UiNodeKind::Button { .. } => Some(Role::Button),
            UiNodeKind::Checkbox { .. } => Some(Role::CheckBox),
            UiNodeKind::Switch { .. } => Some(Role::Switch),
            UiNodeKind::Slider { .. } => Some(Role::Slider),
            UiNodeKind::Input { .. } => Some(Role::TextInput),
            UiNodeKind::Modal { open: true, .. } => Some(Role::Dialog),
            _ => None,
        };
        let Some(role) = role_tag else {
            continue;
        };
        let has_name = match &node.kind {
            // NEVER treat typed `Input.value` as an accessible name (WCAG 4.1.2)!
            UiNodeKind::Input { placeholder, .. } => {
                node.a11y.label.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || !placeholder.trim().is_empty()
            }
            UiNodeKind::Modal { title, .. } => {
                node.a11y.label.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || !title.trim().is_empty()
            }
            _ => {
                node.a11y.label.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || node.display_text().is_some_and(|s| !s.trim().is_empty())
            }
        };
        if !has_name && reported_names.insert(node.id) {
            out.push(GenUiRepairDirective {
                component_id: node.key.clone(),
                violation_kind: String::from("MissingAccessibleName"),
                detail: format!(
                    "Visible node '{}' ({role:?}) has an empty accessible name (violates WCAG 4.1.2)",
                    node.key
                ),
                suggested_fix: format!(
                    "Provide a non-empty descriptive label/title (or placeholder on TextField) for component '{}'.",
                    node.key
                ),
            });
        }
    }
    out
}

fn build_repair_directive(v: &UxViolation) -> GenUiRepairDirective {
    let (kind_str, suggested_fix) = match v.kind {
        UxViolationKind::TouchTargetBelow24px => (
            "TouchTargetBelow24px",
            format!(
                "Set component '{}' layout.minWidth >= 44 and layout.minHeight >= 36 (minimum 24x24px required by WCAG 2.2 SC 2.5.8).",
                v.node_key
            ),
        ),
        UxViolationKind::ContrastBelowWcagAa => (
            "ContrastBelowWcagAa",
            format!(
                "Increase foreground/background luminance contrast on component '{}' to >= 4.5:1 (e.g., use light text [244,248,255,255] on dark background [22,28,42,255] or dark text [15,23,42,255] on light background).",
                v.node_key
            ),
        ),
        UxViolationKind::SiblingOverlap => (
            "SiblingOverlap",
            format!(
                "Eliminate negative margins or fixed overlapping dimensions around component '{}'; use Row/Column/Grid gap >= 8px.",
                v.node_key
            ),
        ),
        UxViolationKind::OutOfViewportBounds => (
            "OutOfViewportBounds",
            format!(
                "Reduce fixed width/height on component '{}' or wrap in responsive Column/Grid so it fits inside viewport bounds.",
                v.node_key
            ),
        ),
        UxViolationKind::NonFiniteGeometry => (
            "NonFiniteGeometry",
            format!(
                "Replace NaN/Infinity numeric values on component '{}' with finite dimensions.",
                v.node_key
            ),
        ),
    };
    GenUiRepairDirective {
        component_id: v.node_key.clone(),
        violation_kind: kind_str.to_string(),
        detail: v.detail.clone(),
        suggested_fix,
    }
}

#[inline]
fn canon_f32_bits(v: f32) -> [u8; 4] {
    let c = if v == 0.0 { 0.0f32 } else { v };
    c.to_bits().to_le_bytes()
}

fn hash_computed_layout(surface_id: &str, rev: u64, layout: &ComputedLayout) -> String {
    let mut h = Sha256Hasher::new();
    h.update(b"vux-genui-gate/v2");
    h.update(&(surface_id.len() as u64).to_le_bytes());
    h.update(surface_id.as_bytes());
    h.update(&rev.to_le_bytes());
    h.update(&canon_f32_bits(layout.viewport_w));
    h.update(&canon_f32_bits(layout.viewport_h));
    h.update(&(layout.rects.len() as u64).to_le_bytes());
    for (id, r) in &layout.rects {
        h.update(&id.to_le_bytes());
        h.update(&canon_f32_bits(r.x));
        h.update(&canon_f32_bits(r.y));
        h.update(&canon_f32_bits(r.w));
        h.update(&canon_f32_bits(r.h));
    }
    let digest = h.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}
