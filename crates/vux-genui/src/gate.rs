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
use vux_math::{Sha256Hasher, srgb_to_linear_channel};
use vux_runtime::{
    ComputedLayout, RenderFrame, TaffyLayoutEngine, UiTree, UxAuditReport, UxViolation,
    UxViolationKind, VelloVectorRenderer, build_accesskit_tree_update,
};

use crate::a2ui::{
    A2uiCatalogKind, A2uiError, A2uiSurface, MAX_CLASS3_SPLATS, MAX_CLASS3_VRAM_BYTES,
    MAX_INLINE_A2UI_SPLATS,
};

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

impl VerifiedSurfaceReceipt {
    /// Returns `true` iff this receipt is still bound to the exact `(surface_id, revision, viewport)`.
    /// Any `UpdateDataModel`, `UpdateComponents`, `STATE_DELTA`, or viewport resize invalidates it!
    pub fn matches_surface_and_viewport(
        &self,
        surface: &A2uiSurface,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !viewport_w.is_finite() || !viewport_h.is_finite() {
            return false;
        }
        self.surface_id == surface.surface_id
            && self.revision == surface.revision
            && self.viewport == [viewport_w.round() as u32, viewport_h.round() as u32]
    }
}

/// Private-constructor sealed handle proving a surface passed [`GenUiVerificationGate`]
/// (`VUX-SPEC-12` P0.2 / `VUX-STRESS-01`).
///
/// External crates cannot forge a [`VerifiedUiSurface`]; it is constructed strictly inside
/// [`GenUiVerificationGate::verify_surface`] / [`GenUiVerificationGate::verify_and_seal`].
pub struct VerifiedUiSurface {
    tree: UiTree,
    layout: ComputedLayout,
    audit: UxAuditReport,
    receipt: VerifiedSurfaceReceipt,
    viewport_w: f32,
    viewport_h: f32,
    _seal: (),
}

impl VerifiedUiSurface {
    pub fn surface_id(&self) -> &str {
        &self.receipt.surface_id
    }

    pub fn revision(&self) -> u64 {
        self.receipt.revision
    }

    pub fn viewport(&self) -> (f32, f32) {
        (self.viewport_w, self.viewport_h)
    }

    pub fn tree(&self) -> &UiTree {
        &self.tree
    }

    pub fn layout(&self) -> &ComputedLayout {
        &self.layout
    }

    pub fn audit(&self) -> &UxAuditReport {
        &self.audit
    }

    pub fn receipt(&self) -> &VerifiedSurfaceReceipt {
        &self.receipt
    }

    /// Returns `true` iff this sealed surface matches the exact live `surface` revision and viewport.
    pub fn is_valid_for(&self, surface: &A2uiSurface, viewport_w: f32, viewport_h: f32) -> bool {
        self.receipt
            .matches_surface_and_viewport(surface, viewport_w, viewport_h)
            && (self.viewport_w - viewport_w).abs() <= 0.5
            && (self.viewport_h - viewport_h).abs() <= 0.5
    }

    /// Renders this gate-approved surface only if `(width, height)` matches the verified viewport.
    pub fn render_with(
        &self,
        renderer: &mut VelloVectorRenderer,
        width: u16,
        height: u16,
    ) -> Result<RenderFrame, String> {
        let exp = self.receipt.viewport;
        if [width as u32, height as u32] != exp {
            return Err(format!(
                "VerifiedUiSurface '{}' was verified for {}x{} but render requested {}x{} (re-verify required)",
                self.receipt.surface_id, exp[0], exp[1], width, height
            ));
        }
        Ok(renderer.render(&self.tree, &self.layout, width, height))
    }

    /// Consumes the sealed handle into its verified components.
    pub fn into_parts(self) -> (UiTree, ComputedLayout, UxAuditReport, VerifiedSurfaceReceipt) {
        (self.tree, self.layout, self.audit, self.receipt)
    }
}

/// Failure modes returned by [`GenUiVerificationGate::verify_and_seal`].
#[derive(Debug, Clone)]
pub enum VerificationGateFailure {
    Rejected {
        audit: Box<UxAuditReport>,
        feedback: Box<GenUiRepairFeedback>,
    },
    InvalidSurface(A2uiError),
}

impl core::fmt::Display for VerificationGateFailure {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Rejected { feedback, .. } => write!(f, "{}", feedback.repair_prompt),
            Self::InvalidSurface(e) => write!(f, "invalid A2UI surface: {e}"),
        }
    }
}

impl std::error::Error for VerificationGateFailure {}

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

impl VerificationGateResult {
    /// Converts an approved result into a sealed [`VerifiedUiSurface`], or returns the gate failure.
    pub fn into_verified(self) -> Result<VerifiedUiSurface, VerificationGateFailure> {
        match self {
            Self::Approved {
                tree,
                layout,
                audit,
                receipt,
            } => {
                let viewport_w = layout.viewport_w;
                let viewport_h = layout.viewport_h;
                Ok(VerifiedUiSurface {
                    tree,
                    layout,
                    audit,
                    receipt,
                    viewport_w,
                    viewport_h,
                    _seal: (),
                })
            }
            Self::Rejected { audit, feedback } => Err(VerificationGateFailure::Rejected {
                audit: Box::new(audit),
                feedback: Box::new(feedback),
            }),
            Self::InvalidSurface(e) => Err(VerificationGateFailure::InvalidSurface(e)),
        }
    }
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

    /// Verifies `surface` and returns a sealed [`VerifiedUiSurface`] handle that cannot be forged
    /// by callers without passing every equation gate check.
    pub fn verify_and_seal(
        &mut self,
        surface: &A2uiSurface,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<VerifiedUiSurface, VerificationGateFailure> {
        self.verify_surface(surface, viewport_w, viewport_h)
            .into_verified()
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

        // Gaussian Splat mathematical, memory-budget, overlay WCAG, and a11y summary invariants (`INV-SPLAT-01..04`)
        let splat_directives = audit_splat_viewports(surface, &tree, &layout);
        if !splat_directives.is_empty() {
            audit.passed = false;
            directives.extend(splat_directives);
        }

        // VUX-STRESS-01 gate closure: Parley text overflow, non-leaf opaque occlusion,
        // WCAG 2.1 SC 1.4.11 >= 3:1 non-text contrast, and open-Modal focusability/dismiss check!
        let stress_directives = audit_extended_ux_invariants(&tree, &layout);
        if !stress_directives.is_empty() {
            audit.passed = false;
            directives.extend(stress_directives);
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
            UiNodeKind::Slider { .. } | UiNodeKind::SlideToConfirm { .. } => Some(Role::Slider),
            UiNodeKind::Input { .. } => Some(Role::TextInput),
            UiNodeKind::Modal { open: true, .. } => Some(Role::Dialog),
            UiNodeKind::Table { .. } => Some(Role::Table),
            UiNodeKind::TreeView { .. } => Some(Role::Tree),
            UiNodeKind::Tabs { .. } => Some(Role::TabList),
            UiNodeKind::Select { .. } | UiNodeKind::Combobox { .. } => Some(Role::ComboBox),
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
            UiNodeKind::Select { label, .. } | UiNodeKind::Combobox { label, .. } => {
                node.a11y.label.as_deref().is_some_and(|s| !s.trim().is_empty())
                    || !label.trim().is_empty()
            }
            UiNodeKind::Table { columns, .. } => {
                !columns.is_empty() && columns.iter().all(|c| !c.title.trim().is_empty())
            }
            UiNodeKind::TreeView { items, .. } => {
                items.iter().all(|it| !it.label.trim().is_empty())
                    && (node.a11y.label.as_deref().is_some_and(|s| !s.trim().is_empty())
                        || !node.key.trim().is_empty())
            }
            UiNodeKind::Tabs { tabs, .. } => {
                !tabs.is_empty() && tabs.iter().all(|t| !t.trim().is_empty())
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

fn linear_rgb_from_srgb8(c: [u8; 4]) -> ([f64; 3], f64) {
    (
        [
            srgb_to_linear_channel((c[0] as f64) / 255.0),
            srgb_to_linear_channel((c[1] as f64) / 255.0),
            srgb_to_linear_channel((c[2] as f64) / 255.0),
        ],
        (c[3] as f64) / 255.0,
    )
}

#[inline]
fn alpha_blend_linear(fg: [f64; 3], alpha: f64, bg: [f64; 3]) -> [f64; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [
        fg[0] * a + bg[0] * (1.0 - a),
        fg[1] * a + bg[1] * (1.0 - a),
        fg[2] * a + bg[2] * (1.0 - a),
    ]
}

#[inline]
fn relative_luminance_linear(rgb: [f64; 3]) -> f64 {
    (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).clamp(0.0, 1.0)
}

#[inline]
fn rects_intersect(a: vux_runtime::LayoutRect, b: vux_runtime::LayoutRect) -> bool {
    a.w > 0.0
        && a.h > 0.0
        && b.w > 0.0
        && b.h > 0.0
        && a.x < b.x + b.w
        && a.x + a.w > b.x
        && a.y < b.y + b.h
        && a.y + a.h > b.y
}

fn audit_splat_viewports(
    surface: &A2uiSurface,
    tree: &UiTree,
    layout: &ComputedLayout,
) -> Vec<GenUiRepairDirective> {
    use vux_runtime::{SplatSourceRef, UiNodeKind};

    let mut out = Vec::new();
    for node in tree.nodes.values() {
        let UiNodeKind::SplatViewport {
            source,
            camera,
            wireframe,
            wireframe_budget,
            max_splats,
            slice_plane,
            semantics,
            ..
        } = &node.kind
        else {
            continue;
        };
        if !node.visible {
            continue;
        }
        let cid = &node.key;
        let comp_meta = surface.components.get(cid);

        // INV-SPLAT-04: Mandatory non-empty accessibility summary
        if semantics.summary.trim().is_empty() {
            out.push(GenUiRepairDirective {
                component_id: cid.clone(),
                violation_kind: String::from("INV-SPLAT-04"),
                detail: format!(
                    "SplatView '{cid}' is missing a non-empty `a11ySummary` for AccessKit / Braille TTY narration"
                ),
                suggested_fix: format!(
                    "Set `a11ySummary` on SplatView '{cid}' to a concise semantic description of the splat subject and clusters."
                ),
            });
        }

        // INV-SPLAT-01: Camera, slice_plane, and per-splat finite SPD/quaternion/opacity checks
        let cam_valid = camera.eye.iter().all(|v| v.is_finite())
            && camera.target.iter().all(|v| v.is_finite())
            && camera.up.iter().all(|v| v.is_finite())
            && camera.z_near.is_finite()
            && camera.z_far.is_finite()
            && camera.z_near > 0.0
            && camera.z_far > camera.z_near
            && (camera.orthographic
                || (camera.fov_y_rad.is_finite()
                    && camera.fov_y_rad > 0.0
                    && camera.fov_y_rad < core::f64::consts::PI));
        if !cam_valid {
            out.push(GenUiRepairDirective {
                component_id: cid.clone(),
                violation_kind: String::from("INV-SPLAT-01"),
                detail: format!("SplatView '{cid}' has invalid camera parameters ({camera:?})"),
                suggested_fix: format!(
                    "Ensure finite eye/target/up, 0 < zNear < zFar, and 0 < fovYRad < pi on '{cid}'."
                ),
            });
        }
        if let Some(sp) = slice_plane {
            let norm_sq =
                (sp[0] as f64) * (sp[0] as f64) + (sp[1] as f64) * (sp[1] as f64) + (sp[2] as f64) * (sp[2] as f64);
            if !sp.iter().all(|v| v.is_finite()) || norm_sq <= 1.0e-12 {
                out.push(GenUiRepairDirective {
                    component_id: cid.clone(),
                    violation_kind: String::from("INV-SPLAT-01"),
                    detail: format!("SplatView '{cid}' has degenerate or non-finite slicePlane {sp:?}"),
                    suggested_fix: format!(
                        "Provide finite slicePlane [nx, ny, nz, d] with nonzero normal on '{cid}'."
                    ),
                });
            }
        }

        match source {
            SplatSourceRef::Procedural(splats) => {
                if splats.len() > MAX_INLINE_A2UI_SPLATS {
                    out.push(GenUiRepairDirective {
                        component_id: cid.clone(),
                        violation_kind: String::from("INV-SPLAT-02"),
                        detail: format!(
                            "SplatView '{cid}' has {} inline 3D splats (> {MAX_INLINE_A2UI_SPLATS} inline A2UI cap)",
                            splats.len()
                        ),
                        suggested_fix: format!(
                            "Cap `inlineSplats3d` <= {MAX_INLINE_A2UI_SPLATS} or stream from a `.vuxs` asset via `sourceUri`."
                        ),
                    });
                }
                let mut invalid_idx: Option<(usize, String)> = None;
                for (i, s) in splats.iter().enumerate() {
                    let finite = s.center.x.is_finite()
                        && s.center.y.is_finite()
                        && s.center.z.is_finite()
                        && s.scale.x.is_finite()
                        && s.scale.y.is_finite()
                        && s.scale.z.is_finite()
                        && s.rot_quat.iter().all(|v| v.is_finite())
                        && s.opacity.is_finite()
                        && s.color.l.is_finite()
                        && s.color.c.is_finite()
                        && s.color.h.is_finite()
                        && s.color.a.is_finite();
                    if !finite {
                        invalid_idx = Some((i, String::from("non-finite coordinate, scale, quaternion, or opacity")));
                        break;
                    }
                    if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
                        invalid_idx = Some((i, format!("non-positive SPD scale {:?}", [s.scale.x, s.scale.y, s.scale.z])));
                        break;
                    }
                    let qn = (s.rot_quat[0] * s.rot_quat[0]
                        + s.rot_quat[1] * s.rot_quat[1]
                        + s.rot_quat[2] * s.rot_quat[2]
                        + s.rot_quat[3] * s.rot_quat[3])
                        .sqrt();
                    if (qn - 1.0).abs() > 1.0e-4 {
                        invalid_idx = Some((i, format!("non-unit quaternion ||q||={qn:.6} (must satisfy | ||q|| - 1 | <= 1e-4)")));
                        break;
                    }
                    if !(0.0..=1.0).contains(&s.opacity) {
                        invalid_idx = Some((i, format!("opacity {} outside [0, 1]", s.opacity)));
                        break;
                    }
                }
                if let Some((idx, reason)) = invalid_idx {
                    out.push(GenUiRepairDirective {
                        component_id: cid.clone(),
                        violation_kind: String::from("INV-SPLAT-01"),
                        detail: format!("SplatView '{cid}' inlineSplats3d[{idx}] invalid: {reason}"),
                        suggested_fix: format!(
                            "Normalize `rotQuat` to unit length, ensure positive scales > 0, and clamp opacity to [0, 1] on '{cid}'."
                        ),
                    });
                }
            }
            SplatSourceRef::Procedural2D(splats2d) => {
                if splats2d.len() > MAX_INLINE_A2UI_SPLATS {
                    out.push(GenUiRepairDirective {
                        component_id: cid.clone(),
                        violation_kind: String::from("INV-SPLAT-02"),
                        detail: format!(
                            "SplatView '{cid}' has {} inline 2D splats (> {MAX_INLINE_A2UI_SPLATS} inline A2UI cap)",
                            splats2d.len()
                        ),
                        suggested_fix: format!(
                            "Cap `inlineSplats2d` <= {MAX_INLINE_A2UI_SPLATS} or externalize to a `.vuxb` asset via `sourceUri`."
                        ),
                    });
                }
                let mut invalid_idx: Option<(usize, String)> = None;
                for (i, s) in splats2d.iter().enumerate() {
                    let finite = s.center.x.is_finite()
                        && s.center.y.is_finite()
                        && s.inv_cov_upper.iter().all(|v| v.is_finite())
                        && s.opacity.is_finite()
                        && s.color.l.is_finite()
                        && s.color.c.is_finite()
                        && s.color.h.is_finite()
                        && s.color.a.is_finite();
                    if !finite {
                        invalid_idx = Some((i, String::from("non-finite 2D splat center, covariance, or opacity")));
                        break;
                    }
                    let [cxx, cxy, cyy] = s.inv_cov_upper;
                    let det = cxx * cyy - cxy * cxy;
                    if cxx <= 0.0 || cyy <= 0.0 || det <= 0.0 {
                        invalid_idx = Some((i, format!("non-SPD 2D covariance [{cxx}, {cxy}, {cyy}] (det={det})")));
                        break;
                    }
                    if !(0.0..=1.0).contains(&s.opacity) {
                        invalid_idx = Some((i, format!("opacity {} outside [0, 1]", s.opacity)));
                        break;
                    }
                }
                if let Some((idx, reason)) = invalid_idx {
                    out.push(GenUiRepairDirective {
                        component_id: cid.clone(),
                        violation_kind: String::from("INV-SPLAT-01"),
                        detail: format!("SplatView '{cid}' inlineSplats2d[{idx}] invalid: {reason}"),
                        suggested_fix: format!(
                            "Ensure strictly SPD 2D covariance (cxx > 0, det > 0) and opacity in [0, 1] on '{cid}'."
                        ),
                    });
                }
            }
            SplatSourceRef::AssetUri(_) => {}
        }

        // INV-SPLAT-02: Class 3 count (<= 2,000,000) & VRAM budget (<= 256 MiB)
        let count_from_patch = surface
            .data_model
            .pointer(&format!("/splats/{cid}/splatCount"))
            .or_else(|| surface.data_model.pointer("/splats/splatCount"))
            .and_then(serde_json::Value::as_u64);
        let vram_from_patch = surface
            .data_model
            .pointer(&format!("/splats/{cid}/vramBytes"))
            .or_else(|| surface.data_model.pointer("/splats/vramBytes"))
            .and_then(serde_json::Value::as_u64);
        let inline_len = match source {
            SplatSourceRef::Procedural(v) => v.len() as u64,
            SplatSourceRef::Procedural2D(v) => v.len() as u64,
            SplatSourceRef::AssetUri(_) => 0,
        };
        let declared_count = (*max_splats as u64)
            .max(inline_len)
            .max(count_from_patch.unwrap_or(0));
        // Each Class 3 GPU splat consumes ~144 B worst case (96 B packed GPU + sort/LOD/SH buffers),
        // or >= 256 MiB if `declared_count > 2_000_000`.
        let est_vram_bytes = vram_from_patch.unwrap_or_else(|| declared_count.saturating_mul(128));
        if declared_count > MAX_CLASS3_SPLATS || est_vram_bytes > MAX_CLASS3_VRAM_BYTES {
            out.push(GenUiRepairDirective {
                component_id: cid.clone(),
                violation_kind: String::from("INV-SPLAT-02"),
                detail: format!(
                    "SplatView '{cid}' budget exceeded: count={declared_count} (cap {MAX_CLASS3_SPLATS}), est_vram={} MiB (cap {} MiB)",
                    est_vram_bytes / (1024 * 1024),
                    MAX_CLASS3_VRAM_BYTES / (1024 * 1024)
                ),
                suggested_fix: format!(
                    "Reduce `maxSplats` <= {MAX_CLASS3_SPLATS} (and keep GPU VRAM <= 256 MiB via `.vuxs` LOD) on '{cid}'."
                ),
            });
        }
        if *wireframe && *wireframe_budget > 250_000 {
            out.push(GenUiRepairDirective {
                component_id: cid.clone(),
                violation_kind: String::from("INV-SPLAT-02"),
                detail: format!(
                    "SplatView '{cid}' wireframeBudget {} exceeds 250,000 analytical wireframe cap",
                    wireframe_budget
                ),
                suggested_fix: format!("Set `wireframeBudget` <= 250000 on '{cid}'."),
            });
        }

        // INV-SPLAT-03: Correlate every overlay child LayoutRect inside SplatViewport against
        // alpha_blend(overlay_scrim_or_child_bg, peak_luma_estimate) and require WCAG >= 4.5:1 / >= 3.0:1 large-text
        if !semantics.peak_luma_upper_bound.is_finite()
            || !(0.0..=1.0).contains(&semantics.peak_luma_upper_bound)
        {
            out.push(GenUiRepairDirective {
                component_id: cid.clone(),
                violation_kind: String::from("INV-SPLAT-03"),
                detail: format!(
                    "SplatView '{cid}' peakLumaEstimate ({}) must be finite in [0.0, 1.0]",
                    semantics.peak_luma_upper_bound
                ),
                suggested_fix: format!("Set `peakLumaEstimate` to a finite value in [0.0, 1.0] on '{cid}'."),
            });
            continue;
        }

        let Some(&vp_rect) = layout.rects.get(&node.id) else {
            continue;
        };
        let peak_l = semantics.peak_luma_upper_bound as f64;
        let mut base_bg_linear = [peak_l, peak_l, peak_l];
        let scrim_opt = comp_meta
            .and_then(|c| match &c.kind {
                A2uiCatalogKind::SplatView {
                    overlay_scrim_color,
                    ..
                } => *overlay_scrim_color,
                _ => None,
            })
            .or(node.paint.background);
        if let Some(scrim) = scrim_opt {
            let (s_lin, s_a) = linear_rgb_from_srgb8(scrim);
            base_bg_linear = alpha_blend_linear(s_lin, s_a, base_bg_linear);
        }

        // Traverse overlay children subtree preserving hierarchical container backgrounds.
        let mut stack: Vec<(u64, [f64; 3])> = node
            .children
            .iter()
            .map(|&ch| (ch, base_bg_linear))
            .collect();
        while let Some((child_id, parent_lin_bg)) = stack.pop() {
            let Some(child) = tree.get(child_id) else {
                continue;
            };
            if !child.visible {
                continue;
            }
            let mut cur_bg = parent_lin_bg;
            if let Some(bg) = child.paint.background {
                let (c_lin, c_a) = linear_rgb_from_srgb8(bg);
                cur_bg = alpha_blend_linear(c_lin, c_a * (child.paint.opacity as f64), cur_bg);
            }
            if let Some(&child_rect) = layout.rects.get(&child_id)
                && rects_intersect(child_rect, vp_rect)
                && (child.display_text().is_some_and(|t| !t.trim().is_empty())
                    || matches!(child.kind, UiNodeKind::Input { .. }))
            {
                let (fg_lin_raw, fg_a) = linear_rgb_from_srgb8(child.text_style.color);
                let eff_fg = alpha_blend_linear(fg_lin_raw, fg_a * (child.paint.opacity as f64), cur_bg);
                let l_fg = relative_luminance_linear(eff_fg);
                let l_bg = relative_luminance_linear(cur_bg);
                let contrast = (l_fg.max(l_bg) + 0.05) / (l_fg.min(l_bg) + 0.05);
                let is_large = child.text_style.font_size >= 24.0
                    || (child.text_style.font_size >= 18.66 && child.text_style.weight >= 700.0);
                let min_req = if is_large { 3.0 } else { 4.5 };
                if !contrast.is_finite() || contrast < min_req {
                    out.push(GenUiRepairDirective {
                        component_id: child.key.clone(),
                        violation_kind: String::from("INV-SPLAT-03"),
                        detail: format!(
                            "Overlay child '{}' inside SplatView '{cid}' achieves WCAG contrast {contrast:.2}:1 (< {min_req:.1}:1 required) against peak_luma={peak_l:.2}",
                            child.key
                        ),
                        suggested_fix: format!(
                            "Add a dark `overlayScrimColor` (e.g. [10, 14, 24, 225]) on SplatView '{cid}' or give '{}' an opaque high-contrast background/text color.",
                            child.key
                        ),
                    });
                }
            }
            for &gc in &child.children {
                stack.push((gc, cur_bg));
            }
        }
    }
    out
}

/// Closes `VUX-STRESS-01` (`M3-GATE-01..05`):
/// 1. Parley shaped text vs. inner box overflow detection
/// 2. Non-leaf opaque container occlusion across unrelated branches
/// 3. WCAG 2.1 SC 1.4.11 `>= 3.0:1` non-text contrast on interactive controls with painted chrome
/// 4. Open-Modal focusability (`>= 1` visible enabled interactive dismiss control)
fn audit_extended_ux_invariants(
    tree: &UiTree,
    layout: &ComputedLayout,
) -> Vec<GenUiRepairDirective> {
    use std::collections::{BTreeMap, BTreeSet};
    use vux_runtime::UiNodeKind;

    let mut out = Vec::new();
    let mut parent_map: BTreeMap<u64, u64> = BTreeMap::new();
    for node in tree.nodes.values() {
        for &cid in &node.children {
            parent_map.insert(cid, node.id);
        }
    }

    let is_ancestor = |anc: u64, mut cur: u64| -> bool {
        let mut hops = 0usize;
        while let Some(&p) = parent_map.get(&cur) {
            if p == anc {
                return true;
            }
            cur = p;
            hops += 1;
            if hops > tree.nodes.len() {
                break;
            }
        }
        false
    };

    let has_scroll_ancestor = |mut cur: u64| -> bool {
        let mut hops = 0usize;
        while let Some(&p) = parent_map.get(&cur) {
            if tree
                .get(p)
                .is_some_and(|pn| matches!(pn.kind, UiNodeKind::ScrollView { .. }))
            {
                return true;
            }
            cur = p;
            hops += 1;
            if hops > tree.nodes.len() {
                break;
            }
        }
        false
    };

    let resolve_parent_bg_linear = |nid: u64| -> [f64; 3] {
        let mut chain = Vec::new();
        let mut cur = nid;
        let mut hops = 0usize;
        while let Some(&p) = parent_map.get(&cur) {
            chain.push(p);
            cur = p;
            hops += 1;
            if hops > tree.nodes.len() {
                break;
            }
        }
        let (mut bg, _) = linear_rgb_from_srgb8(tree.background);
        for &anc_id in chain.iter().rev() {
            if let Some(anc) = tree.get(anc_id)
                && let Some(c) = anc.paint.background
            {
                let (lin, a) = linear_rgb_from_srgb8(c);
                bg = alpha_blend_linear(lin, a * (anc.paint.opacity as f64), bg);
            }
        }
        bg
    };

    // Collect active visible nodes (skipping invisible subtrees and closed modal interiors)
    let mut active_nodes: BTreeSet<u64> = BTreeSet::new();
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

    // 1. Parley text-vs-inner-box overflow check (`M3-GATE-01`)
    for &nid in &active_nodes {
        let Some(node) = tree.get(nid) else {
            continue;
        };
        if !matches!(
            node.kind,
            UiNodeKind::Text { .. }
                | UiNodeKind::Button { .. }
                | UiNodeKind::Badge { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. }
        ) {
            continue;
        }
        if has_scroll_ancestor(nid) {
            continue;
        }
        let (Some(rect), Some(tlay)) = (layout.rects.get(&nid), layout.text_layouts.get(&nid))
        else {
            continue;
        };
        if !rect.is_finite() || rect.w <= 0.0 || rect.h <= 0.0 {
            continue;
        }
        let pad_t = node.layout.padding[0].max(0.0);
        let pad_r = node.layout.padding[1].max(0.0);
        let pad_b = node.layout.padding[2].max(0.0);
        let pad_l = node.layout.padding[3].max(0.0);
        let control_chrome_w = match node.kind {
            UiNodeKind::Checkbox { .. } => 26.0,
            UiNodeKind::Switch { .. } => 44.0,
            _ => 0.0,
        };
        let inner_w = (rect.w - pad_l - pad_r - control_chrome_w).max(0.0);
        let inner_h = (rect.h - pad_t - pad_b).max(0.0);
        let tw = tlay.width();
        let th = tlay.height();
        if tw.is_finite() && th.is_finite() && (tw > inner_w + 3.0 || th > inner_h + 3.0) {
            out.push(GenUiRepairDirective {
                component_id: node.key.clone(),
                violation_kind: String::from("TextOverflow"),
                detail: format!(
                    "Shaped Parley text ({tw:.1}x{th:.1}px) overflows inner box ({inner_w:.1}x{inner_h:.1}px) of component '{}'",
                    node.key
                ),
                suggested_fix: format!(
                    "Remove restrictive fixed width/height on '{}' or increase its dimensions / shorten label so text fits cleanly.",
                    node.key
                ),
            });
        }
    }

    // 2. Non-leaf opaque container occlusion check (`M3-GATE-02`)
    let mut check_layer_opaque = |layer_nodes: &[u64]| {
        let mut opaque_containers: Vec<(u64, vux_runtime::LayoutRect)> = Vec::new();
        let mut targets: Vec<(u64, vux_runtime::LayoutRect)> = Vec::new();
        for &nid in layer_nodes {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if !node.visible || nid == tree.root {
                continue;
            }
            if matches!(
                node.kind,
                UiNodeKind::Modal { .. }
                    | UiNodeKind::ContextMenu { .. }
                    | UiNodeKind::Popover { .. }
                    | UiNodeKind::Tooltip { .. }
                    | UiNodeKind::ToastStack { .. }
            ) {
                continue;
            }
            let Some(&raw_r) = layout.rects.get(&nid) else {
                continue;
            };
            if !raw_r.is_finite() {
                continue;
            }
            let eff_r = match layout.clip_rects.get(&nid) {
                Some(clip) => raw_r.intersect(clip),
                None => raw_r,
            };
            if eff_r.w <= 1.0 || eff_r.h <= 1.0 {
                continue;
            }
            let is_opaque_container = !node.children.is_empty()
                && matches!(node.kind, UiNodeKind::Container | UiNodeKind::Card)
                && node.paint.opacity >= 0.7
                && node.paint.background.is_some_and(|bg| bg[3] >= 180);
            if is_opaque_container {
                opaque_containers.push((nid, eff_r));
            }
            let is_target = node.is_interactive()
                || matches!(node.kind, UiNodeKind::Text { .. } | UiNodeKind::Badge { .. });
            if is_target {
                targets.push((nid, eff_r));
            }
        }
        let mut reported: BTreeSet<(u64, u64)> = BTreeSet::new();
        for &(cid, cr) in &opaque_containers {
            for &(tid, tr) in &targets {
                if cid == tid || is_ancestor(cid, tid) || is_ancestor(tid, cid) {
                    continue;
                }
                if cr.intersects_strict(&tr, 1.0) && reported.insert((cid, tid)) {
                    let ck = tree.get(cid).map(|n| n.key.as_str()).unwrap_or("");
                    let tk = tree.get(tid).map(|n| n.key.as_str()).unwrap_or("");
                    out.push(GenUiRepairDirective {
                        component_id: ck.to_string(),
                        violation_kind: String::from("OpaqueContainerOverlap"),
                        detail: format!(
                            "Opaque non-leaf container '{ck}' ({:.1},{:.1},{:.1}x{:.1}) occludes unrelated node '{tk}' ({:.1},{:.1},{:.1}x{:.1})",
                            cr.x, cr.y, cr.w, cr.h, tr.x, tr.y, tr.w, tr.h
                        ),
                        suggested_fix: format!(
                            "Eliminate negative margins or overlapping fixed coordinates between container '{ck}' and '{tk}'."
                        ),
                    });
                }
            }
        }
    };
    check_layer_opaque(&layout.normal_paint_order);

    // 3. WCAG 2.1 SC 1.4.11 >= 3.0:1 non-text contrast on interactive controls (`M3-GATE-03`)
    for &nid in &active_nodes {
        let Some(node) = tree.get(nid) else {
            continue;
        };
        let is_nontext_control = matches!(
            node.kind,
            UiNodeKind::Button { .. }
                | UiNodeKind::Input { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. }
                | UiNodeKind::Slider { .. }
                | UiNodeKind::Progress { .. }
        );
        if !is_nontext_control {
            continue;
        }
        let has_painted_chrome = node.paint.background.is_some()
            || (node.paint.border_color.is_some() && node.paint.border_width > 0.0);
        if !has_painted_chrome {
            continue;
        }
        let parent_bg = resolve_parent_bg_linear(nid);
        let parent_l = relative_luminance_linear(parent_bg);
        let mut best_cr = 0.0f64;
        if let Some(bg) = node.paint.background {
            let (lin, a) = linear_rgb_from_srgb8(bg);
            let eff = alpha_blend_linear(lin, a * (node.paint.opacity as f64), parent_bg);
            let l = relative_luminance_linear(eff);
            let cr = (l.max(parent_l) + 0.05) / (l.min(parent_l) + 0.05);
            if cr.is_finite() {
                best_cr = best_cr.max(cr);
            }
        }
        if let Some(bc) = node.paint.border_color
            && node.paint.border_width > 0.0
        {
            let (lin, a) = linear_rgb_from_srgb8(bc);
            let eff = alpha_blend_linear(lin, a * (node.paint.opacity as f64), parent_bg);
            let l = relative_luminance_linear(eff);
            let cr = (l.max(parent_l) + 0.05) / (l.min(parent_l) + 0.05);
            if cr.is_finite() {
                best_cr = best_cr.max(cr);
            }
        }
        if best_cr < 3.0 {
            out.push(GenUiRepairDirective {
                component_id: node.key.clone(),
                violation_kind: String::from("NonTextContrastBelow3To1"),
                detail: format!(
                    "Interactive control '{}' has non-text surface/border contrast {best_cr:.2}:1 (< 3.0:1 WCAG 2.1 SC 1.4.11)",
                    node.key
                ),
                suggested_fix: format!(
                    "Increase background or border luminance contrast on control '{}' to >= 3.0:1 against its parent surface.",
                    node.key
                ),
            });
        }
    }

    // 4. Open-Modal focusability / dismiss-control requirement (`M3-GATE-05`)
    for &modal_id in &layout.modal_roots {
        let Some(mnode) = tree.get(modal_id) else {
            continue;
        };
        if !mnode.visible || !matches!(mnode.kind, UiNodeKind::Modal { open: true, .. }) {
            continue;
        }
        let mut has_focusable_desc = false;
        let mut stack = mnode.children.clone();
        let mut seen = BTreeSet::new();
        while let Some(cid) = stack.pop() {
            if !seen.insert(cid) {
                continue;
            }
            let Some(child) = tree.get(cid) else {
                continue;
            };
            if !child.visible || matches!(child.kind, UiNodeKind::Modal { open: false, .. }) {
                continue;
            }
            if child.is_interactive() && !child.a11y.disabled {
                has_focusable_desc = true;
                break;
            }
            for &gc in &child.children {
                stack.push(gc);
            }
        }
        if !has_focusable_desc {
            out.push(GenUiRepairDirective {
                component_id: mnode.key.clone(),
                violation_kind: String::from("ModalMissingFocusableDismiss"),
                detail: format!(
                    "Open Modal '{}' has zero visible enabled interactive controls (keyboard/pointer focus trap)",
                    mnode.key
                ),
                suggested_fix: format!(
                    "Add at least one visible enabled Button (e.g. Close / Dismiss) inside Modal '{}'.",
                    mnode.key
                ),
            });
        }
    }

    out
}
