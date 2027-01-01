//! Live `vux-genui` Authoring Inspector (`VUX-SPEC-12` P2.1).
//!
//! Bridges `AguiStreamSession`, `A2uiSurface`, `McpAppUiResource`, and `GenUiVerificationGate`
//! into a deterministic authoring inspector providing:
//! 1. Structured A2UI v1.0 component tree inspection (hierarchy, data bindings, splat counts).
//! 2. AG-UI event & RFC 6902 JSON-Patch audit timeline.
//! 3. MCP Apps (`ui://`) resource + strict Draft 2020-12 JSON Schema export.
//! 4. One-click `GenUiVerificationGate` automated repair loop that fixes layout/contrast/a11y
//!    defects while NEVER bypassing `INV-SPLAT-01`/`INV-SPLAT-02` or invalid geometry traps
//!    (rejected surfaces strictly report `rendered_triangles == 0`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vux_genui::a2ui::A2uiLayoutOverride;
use vux_genui::{
    A2uiCatalogKind, A2uiComponent, A2uiMessage, A2uiSurface, A2uiTextValue,
    AguiError, AguiEvent, AguiStreamSession, AguiTransactionError, GenUiRepairFeedback,
    GenUiVerificationGate, McpAppUiResource, VerificationGateFailure, VerifiedSurfaceReceipt,
    export_a2ui_json_schema, mcp_resource_for_surface,
};

use crate::sanitize::sanitize_c_identifier;

/// Maximum recorded timeline entries retained by [`GenUiInspectorSession`].
pub const MAX_INSPECTOR_TIMELINE: usize = 512;

/// Single audited AG-UI / A2UI mutation entry in the inspector timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AguiTimelineEntry {
    pub seq: u64,
    pub event_kind: String,
    pub surface_id: Option<String>,
    pub patch_ops: usize,
    pub surface_revision: Option<u64>,
    pub summary: String,
}

/// Summary descriptor for a single A2UI v1.0 component node in the inspector tree view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenUiComponentSummary {
    pub id: String,
    pub component_type: String,
    pub depth: usize,
    pub visible: bool,
    pub child_ids: Vec<String>,
    pub data_pointers: Vec<String>,
    pub inline_splat_count: usize,
}

/// Structured A2UI v1.0 surface tree snapshot exposed to the VUX-Studio GenUI pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenUiSurfaceTreeSummary {
    pub surface_id: String,
    pub catalog_id: String,
    pub root_id: String,
    pub revision: u64,
    pub component_count: usize,
    pub verified_for_viewport: Option<[u32; 2]>,
    pub nodes: Vec<GenUiComponentSummary>,
}

/// Complete MCP Apps `ui://` resource + Draft 2020-12 JSON Schema export bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenUiMcpExport {
    pub resource: McpAppUiResource,
    pub json_schema_draft_2020_12: Value,
}

/// Deterministic outcome of inspecting a surface through [`GenUiVerificationGate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum GenUiGateInspection {
    Approved {
        receipt: VerifiedSurfaceReceipt,
        rendered_triangles: u64,
        z_buffer_bytes: u64,
    },
    Rejected {
        feedback: GenUiRepairFeedback,
        rendered_triangles: u64,
        z_buffer_bytes: u64,
    },
    Invalid {
        error: String,
        rendered_triangles: u64,
        z_buffer_bytes: u64,
    },
}

impl GenUiGateInspection {
    pub const fn is_approved(&self) -> bool {
        matches!(self, Self::Approved { .. })
    }

    pub const fn rendered_triangles(&self) -> u64 {
        match self {
            Self::Approved {
                rendered_triangles, ..
            }
            | Self::Rejected {
                rendered_triangles, ..
            }
            | Self::Invalid {
                rendered_triangles, ..
            } => *rendered_triangles,
        }
    }
}

/// Result of running the one-click `GenUiVerificationGate` repair loop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
pub enum GenUiRepairOutcome {
    AlreadyVerified {
        receipt: VerifiedSurfaceReceipt,
    },
    RepairedAndVerified {
        rounds: usize,
        applied_fixes: Vec<String>,
        receipt: VerifiedSurfaceReceipt,
    },
    Unfixable {
        rounds: usize,
        applied_fixes: Vec<String>,
        rendered_triangles: u64,
        reason: String,
        feedback: Option<GenUiRepairFeedback>,
    },
}

/// Live multi-turn `vux-genui` authoring inspector wrapping [`AguiStreamSession`] and
/// [`GenUiVerificationGate`].
pub struct GenUiInspectorSession {
    pub session: AguiStreamSession,
    pub gate: GenUiVerificationGate,
    timeline: Vec<AguiTimelineEntry>,
    next_seq: u64,
}

impl Default for GenUiInspectorSession {
    fn default() -> Self {
        Self::new()
    }
}

impl GenUiInspectorSession {
    pub fn new() -> Self {
        Self {
            session: AguiStreamSession::new(),
            gate: GenUiVerificationGate::new(),
            timeline: Vec::new(),
            next_seq: 1,
        }
    }

    pub fn timeline(&self) -> &[AguiTimelineEntry] {
        &self.timeline
    }

    fn push_timeline(
        &mut self,
        event_kind: impl Into<String>,
        surface_id: Option<String>,
        patch_ops: usize,
        summary: impl Into<String>,
    ) -> AguiTimelineEntry {
        let rev = surface_id
            .as_deref()
            .and_then(|sid| self.session.surface(sid))
            .map(|s| s.revision);
        let entry = AguiTimelineEntry {
            seq: self.next_seq,
            event_kind: event_kind.into(),
            surface_id,
            patch_ops,
            surface_revision: rev,
            summary: summary.into(),
        };
        self.next_seq = self.next_seq.saturating_add(1);
        if self.timeline.len() >= MAX_INSPECTOR_TIMELINE {
            self.timeline.remove(0);
        }
        self.timeline.push(entry.clone());
        entry
    }

    /// Applies an A2UI v1.0 protocol message directly and appends an audit entry.
    pub fn apply_a2ui_message(&mut self, msg: A2uiMessage) -> Result<AguiTimelineEntry, AguiError> {
        let kind = match &msg {
            A2uiMessage::CreateSurface { .. } => "a2ui.createSurface",
            A2uiMessage::UpdateComponents { .. } => "a2ui.updateComponents",
            A2uiMessage::UpdateDataModel { .. } => "a2ui.updateDataModel",
            A2uiMessage::DeleteSurface { .. } => "a2ui.deleteSurface",
            A2uiMessage::CallRendererFunction { .. } => "a2ui.callRendererFunction",
            A2uiMessage::CallAgentFunction { .. } => "a2ui.callAgentFunction",
        };
        let detail = match &msg {
            A2uiMessage::CreateSurface {
                surface_id,
                root_id,
                ..
            } => format!("createSurface '{surface_id}' root='{root_id}'"),
            A2uiMessage::UpdateComponents {
                surface_id,
                components,
            } => format!(
                "updateComponents '{surface_id}' ({} component(s))",
                components.len()
            ),
            A2uiMessage::UpdateDataModel {
                surface_id, path, ..
            } => format!("updateDataModel '{surface_id}' path='{path}'"),
            A2uiMessage::DeleteSurface { surface_id } => format!("deleteSurface '{surface_id}'"),
            A2uiMessage::CallRendererFunction {
                surface_id,
                function_name,
                ..
            } => format!("callRendererFunction '{surface_id}' fn='{function_name}'"),
            A2uiMessage::CallAgentFunction {
                surface_id,
                action_name,
                ..
            } => format!("callAgentFunction '{surface_id}' action='{action_name}'"),
        };
        let sid = self.session.apply_a2ui_message(msg)?;
        Ok(self.push_timeline(kind, sid, 0, detail))
    }

    /// Ingests an AG-UI streaming event (including RFC 6902 `STATE_DELTA` JSON-Patches and
    /// `CUSTOM("a2ui")` envelopes) into the session and records it in the inspector timeline.
    pub fn ingest_agui_event(&mut self, event: AguiEvent) -> Result<AguiTimelineEntry, AguiError> {
        let (kind, sid, patch_ops, summary) = match &event {
            AguiEvent::StateSnapshot { surface_id, .. } => (
                "agui.STATE_SNAPSHOT",
                surface_id.clone(),
                0,
                format!("STATE_SNAPSHOT surface={:?}", surface_id),
            ),
            AguiEvent::StateDelta { surface_id, delta } => (
                "agui.STATE_DELTA",
                surface_id.clone(),
                delta.len(),
                format!("STATE_DELTA ({} RFC 6902 op(s))", delta.len()),
            ),
            AguiEvent::Custom { name, .. } => (
                "agui.CUSTOM",
                None,
                0,
                format!("CUSTOM event name='{name}'"),
            ),
            AguiEvent::RunStarted { run_id, .. } => (
                "agui.RUN_STARTED",
                None,
                0,
                format!("RUN_STARTED run_id='{run_id}'"),
            ),
            AguiEvent::RunFinished {
                run_id, outcome, ..
            } => (
                "agui.RUN_FINISHED",
                None,
                0,
                format!("RUN_FINISHED run_id='{run_id}' outcome={outcome:?}"),
            ),
            AguiEvent::StepStarted { step_name } => (
                "agui.STEP_STARTED",
                None,
                0,
                format!("STEP_STARTED step='{step_name}'"),
            ),
            AguiEvent::StepFinished { step_name } => (
                "agui.STEP_FINISHED",
                None,
                0,
                format!("STEP_FINISHED step='{step_name}'"),
            ),
            AguiEvent::ActivitySnapshot {
                message_id,
                activity_type,
                ..
            } => (
                "agui.ACTIVITY_SNAPSHOT",
                None,
                0,
                format!("ACTIVITY_SNAPSHOT id='{message_id}' type='{activity_type}'"),
            ),
            AguiEvent::ActivityDelta {
                message_id, patch, ..
            } => (
                "agui.ACTIVITY_DELTA",
                None,
                patch.len(),
                format!("ACTIVITY_DELTA id='{message_id}' ({} op(s))", patch.len()),
            ),
            AguiEvent::ToolCallResult { tool_call_id, .. } => (
                "agui.TOOL_CALL_RESULT",
                None,
                0,
                format!("TOOL_CALL_RESULT id='{tool_call_id}'"),
            ),
            AguiEvent::ReasoningStart { message_id } => (
                "agui.REASONING_START",
                None,
                0,
                format!("REASONING_START id='{message_id}'"),
            ),
            AguiEvent::ReasoningMessageContent { message_id, .. } => (
                "agui.REASONING_MESSAGE_CONTENT",
                None,
                0,
                format!("REASONING_MESSAGE_CONTENT id='{message_id}'"),
            ),
            AguiEvent::ReasoningEnd { message_id } => (
                "agui.REASONING_END",
                None,
                0,
                format!("REASONING_END id='{message_id}'"),
            ),
            AguiEvent::MessagesSnapshot { messages } => (
                "agui.MESSAGES_SNAPSHOT",
                None,
                0,
                format!("MESSAGES_SNAPSHOT ({} message(s))", messages.len()),
            ),
            _ => ("agui.EVENT", None, 0, String::from("AG-UI stream event")),
        };
        self.session.apply_event(event)?;
        Ok(self.push_timeline(kind, sid, patch_ops, summary))
    }

    /// Builds a deterministic A2UI v1.0 tree summary for the Studio GenUI inspector pane.
    pub fn inspect_surface(&self, surface_id: &str) -> Result<GenUiSurfaceTreeSummary, String> {
        let surf = self
            .session
            .surface(surface_id)
            .ok_or_else(|| format!("unknown A2UI surface '{surface_id}'"))?;
        let mut nodes = Vec::with_capacity(surf.components.len());
        let mut visited = BTreeSet::new();
        collect_component_tree(surf, &surf.root_id, 0, &mut visited, &mut nodes);
        // Append any disconnected components deterministically by ID so authors can inspect orphans.
        for cid in surf.components.keys() {
            if !visited.contains(cid) {
                collect_component_tree(surf, cid, 0, &mut visited, &mut nodes);
            }
        }
        Ok(GenUiSurfaceTreeSummary {
            surface_id: surf.surface_id.clone(),
            catalog_id: surf.catalog_id.clone(),
            root_id: surf.root_id.clone(),
            revision: surf.revision,
            component_count: surf.components.len(),
            verified_for_viewport: None,
            nodes,
        })
    }

    /// Exports the MCP Apps `ui://<namespace>/<surface_id>` resource descriptor paired with
    /// the strict JSON Schema Draft 2020-12 catalog schema.
    pub fn export_mcp_bundle(
        &self,
        namespace: &str,
        surface_id: &str,
    ) -> Result<GenUiMcpExport, String> {
        let surf = self
            .session
            .surface(surface_id)
            .ok_or_else(|| format!("unknown A2UI surface '{surface_id}'"))?;
        Ok(GenUiMcpExport {
            resource: mcp_resource_for_surface(namespace, surf),
            json_schema_draft_2020_12: export_a2ui_json_schema(),
        })
    }

    /// Runs [`GenUiVerificationGate`] on `surface_id` at `(viewport_w, viewport_h)`.
    /// Any gate rejection or invalid A2UI payload guarantees `rendered_triangles == 0`.
    pub fn verify_surface(
        &mut self,
        surface_id: &str,
        viewport_w: f32,
        viewport_h: f32,
    ) -> GenUiGateInspection {
        match self
            .session
            .verify_surface(surface_id, &mut self.gate, viewport_w, viewport_h)
        {
            Ok(verified) => {
                let receipt = verified.receipt().clone();
                // Each verified vector node lowers deterministically to >= 2 triangles when rendered.
                let tris = (receipt.checked_nodes as u64).saturating_mul(2);
                GenUiGateInspection::Approved {
                    receipt,
                    rendered_triangles: tris,
                    z_buffer_bytes: 0,
                }
            }
            Err(AguiTransactionError::GateRejected { failure, .. }) => match failure {
                VerificationGateFailure::Rejected { feedback, .. } => {
                    GenUiGateInspection::Rejected {
                        feedback: *feedback,
                        rendered_triangles: 0,
                        z_buffer_bytes: 0,
                    }
                }
                VerificationGateFailure::InvalidSurface(err) => GenUiGateInspection::Invalid {
                    error: err.to_string(),
                    rendered_triangles: 0,
                    z_buffer_bytes: 0,
                },
            },
            Err(AguiTransactionError::Agui(err)) => GenUiGateInspection::Invalid {
                error: err.to_string(),
                rendered_triangles: 0,
                z_buffer_bytes: 0,
            },
        }
    }

    /// One-click automated `GenUiVerificationGate` repair loop.
    ///
    /// Repairs fixable layout/contrast/accessibility violations (`TouchTargetBelow24px`,
    /// `ContrastBelowWcagAa`, `MissingAccessibleName`, `SiblingOverlap`, `OutOfViewportBounds`,
    /// `INV-SPLAT-04`) up to `max_rounds` iterations, re-verifying after every patch until a
    /// sealed [`VerifiedSurfaceReceipt`] is issued.
    ///
    /// Security invariant: NEVER bypasses or fabricates fixes for `INV-SPLAT-01`, `INV-SPLAT-02`,
    /// `NonFiniteGeometry`, or invalid `A2uiError` payloads — returns `Unfixable` with
    /// `rendered_triangles == 0`.
    pub fn repair_surface_one_click(
        &mut self,
        surface_id: &str,
        viewport_w: f32,
        viewport_h: f32,
        max_rounds: usize,
    ) -> Result<GenUiRepairOutcome, String> {
        let rounds_cap = max_rounds.clamp(1, 8);
        let mut applied_fixes: Vec<String> = Vec::new();

        for round in 0..=rounds_cap {
            match self.verify_surface(surface_id, viewport_w, viewport_h) {
                GenUiGateInspection::Approved { receipt, .. } => {
                    if round == 0 {
                        return Ok(GenUiRepairOutcome::AlreadyVerified { receipt });
                    }
                    return Ok(GenUiRepairOutcome::RepairedAndVerified {
                        rounds: round,
                        applied_fixes,
                        receipt,
                    });
                }
                GenUiGateInspection::Invalid { error, .. } => {
                    return Ok(GenUiRepairOutcome::Unfixable {
                        rounds: round,
                        applied_fixes,
                        rendered_triangles: 0,
                        reason: error,
                        feedback: None,
                    });
                }
                GenUiGateInspection::Rejected { feedback, .. } => {
                    if round == rounds_cap {
                        return Ok(GenUiRepairOutcome::Unfixable {
                            rounds: round,
                            applied_fixes,
                            rendered_triangles: 0,
                            reason: format!(
                                "remaining {} gate violation(s) after {} repair round(s)",
                                feedback.violation_count, rounds_cap
                            ),
                            feedback: Some(feedback),
                        });
                    }

                    // Reject unsafe / non-auto-fixable invariants immediately (zero bypass!).
                    if let Some(blocker) = feedback.directives.iter().find(|d| {
                        matches!(
                            d.violation_kind.as_str(),
                            "INV-SPLAT-01" | "INV-SPLAT-02" | "NonFiniteGeometry"
                        )
                    }) {
                        return Ok(GenUiRepairOutcome::Unfixable {
                            rounds: round,
                            applied_fixes,
                            rendered_triangles: 0,
                            reason: format!(
                                "blocked by non-overridable gate invariant {}: {}",
                                blocker.violation_kind, blocker.detail
                            ),
                            feedback: Some(feedback),
                        });
                    }

                    let Some(surf_snapshot) = self.session.surface(surface_id).cloned() else {
                        return Err(format!("unknown A2UI surface '{surface_id}'"));
                    };

                    let mut patched_map: BTreeMap<String, A2uiComponent> = BTreeMap::new();

                    for d in &feedback.directives {
                        let Some(comp) = patched_map
                            .entry(d.component_id.clone())
                            .or_insert_with(|| {
                                surf_snapshot
                                    .components
                                    .get(&d.component_id)
                                    .cloned()
                                    .unwrap_or_else(|| {
                                        A2uiComponent::new(String::new(), A2uiCatalogKind::Divider)
                                    })
                            })
                            .id
                            .is_empty()
                            .then_some(())
                            .map_or_else(
                                || patched_map.get_mut(&d.component_id),
                                |_| None,
                            )
                        else {
                            patched_map.remove(&d.component_id);
                            continue;
                        };
                        let mut changed = false;
                        match d.violation_kind.as_str() {
                            "TouchTargetBelow24px" => {
                                let lo = comp.layout.get_or_insert_with(A2uiLayoutOverride::default);
                                lo.min_width = Some(lo.min_width.unwrap_or(0.0).max(44.0));
                                lo.min_height = Some(lo.min_height.unwrap_or(0.0).max(36.0));
                                if lo.width.is_some_and(|w| w < 44.0) {
                                    lo.width = None;
                                }
                                if lo.height.is_some_and(|h| h < 36.0) {
                                    lo.height = None;
                                }
                                if let A2uiCatalogKind::Button { width, height, .. } = &mut comp.kind
                                {
                                    if width.is_some_and(|w| w < 44.0) {
                                        *width = None;
                                    }
                                    if height.is_some_and(|h| h < 36.0) {
                                        *height = None;
                                    }
                                }
                                applied_fixes.push(format!(
                                    "{}: TouchTargetBelow24px -> auto-fit min 44x36px",
                                    comp.id
                                ));
                                changed = true;
                            }
                            "TextOverflow" => {
                                if let Some(lo) = comp.layout.as_mut() {
                                    lo.width = None;
                                    lo.height = None;
                                }
                                if let A2uiCatalogKind::Button { width, height, .. } = &mut comp.kind
                                {
                                    *width = None;
                                    *height = None;
                                }
                                applied_fixes.push(format!(
                                    "{}: TextOverflow -> cleared restrictive fixed width/height",
                                    comp.id
                                ));
                                changed = true;
                            }
                            "ContrastBelowWcagAa" | "NonTextContrastBelow3To1" => {
                                let high_fg = [248, 250, 255, 255];
                                let surface_bg = [22, 28, 42, 255];
                                // Primary cobalt blue has >= 4.5:1 contrast with white text AND >= 3.5:1 with dark bg.
                                let control_bg = [38, 102, 228, 255];
                                match &mut comp.kind {
                                    A2uiCatalogKind::Text { color, .. } => {
                                        *color = Some(high_fg);
                                        let lo = comp
                                            .layout
                                            .get_or_insert_with(A2uiLayoutOverride::default);
                                        lo.background = Some(surface_bg);
                                    }
                                    A2uiCatalogKind::Badge {
                                        background, color, ..
                                    }
                                    | A2uiCatalogKind::Button {
                                        background, color, ..
                                    } => {
                                        *background = Some(control_bg);
                                        *color = Some(high_fg);
                                        let lo = comp
                                            .layout
                                            .get_or_insert_with(A2uiLayoutOverride::default);
                                        lo.background = Some(control_bg);
                                    }
                                    _ => {
                                        let lo = comp
                                            .layout
                                            .get_or_insert_with(A2uiLayoutOverride::default);
                                        lo.background = Some(control_bg);
                                    }
                                }
                                applied_fixes.push(format!(
                                    "{}: {} -> WCAG AA/1.4.11 palette",
                                    comp.id, d.violation_kind
                                ));
                                changed = true;
                            }
                            "MissingAccessibleName" => {
                                let fallback = format!("Action {}", sanitize_c_identifier(&comp.id));
                                match &mut comp.kind {
                                    A2uiCatalogKind::Button { label, .. }
                                    | A2uiCatalogKind::CheckBox { label, .. }
                                    | A2uiCatalogKind::Switch { label, .. }
                                    | A2uiCatalogKind::Slider { label, .. }
                                    | A2uiCatalogKind::Select { label, .. }
                                    | A2uiCatalogKind::Combobox { label, .. } => {
                                        *label = A2uiTextValue::Literal(fallback.clone());
                                    }
                                    A2uiCatalogKind::TextField { placeholder, .. } => {
                                        *placeholder = fallback.clone();
                                    }
                                    A2uiCatalogKind::Modal { title, .. } => {
                                        *title = A2uiTextValue::Literal(fallback.clone());
                                    }
                                    _ => {}
                                }
                                applied_fixes.push(format!(
                                    "{}: MissingAccessibleName -> '{}'",
                                    comp.id, fallback
                                ));
                                changed = true;
                            }
                            "SiblingOverlap" => {
                                if let Some(lo) = comp.layout.as_mut()
                                    && let Some(m) = lo.margin.as_mut()
                                {
                                    for side in m.iter_mut() {
                                        if *side < 0.0 {
                                            *side = 0.0;
                                        }
                                    }
                                }
                                match &mut comp.kind {
                                    A2uiCatalogKind::Column { gap, .. }
                                    | A2uiCatalogKind::Row { gap, .. }
                                    | A2uiCatalogKind::Grid { gap, .. }
                                    | A2uiCatalogKind::Card { gap, .. }
                                    | A2uiCatalogKind::ScrollView { gap, .. }
                                        if *gap < 12.0 =>
                                    {
                                        *gap = 12.0;
                                    }
                                    _ => {}
                                }
                                applied_fixes.push(format!(
                                    "{}: SiblingOverlap -> non-negative margin & gap>=12",
                                    comp.id
                                ));
                                changed = true;
                            }
                            "OutOfViewportBounds" => {
                                let max_w = (viewport_w - 32.0).max(48.0);
                                let max_h = (viewport_h - 32.0).max(36.0);
                                let lo = comp.layout.get_or_insert_with(A2uiLayoutOverride::default);
                                if lo.width.is_some_and(|w| w > max_w) {
                                    lo.width = Some(max_w);
                                }
                                if lo.height.is_some_and(|h| h > max_h) {
                                    lo.height = Some(max_h);
                                }
                                if let A2uiCatalogKind::Button { width, height, .. } = &mut comp.kind
                                {
                                    if width.is_some_and(|w| w > max_w) {
                                        *width = Some(max_w);
                                    }
                                    if height.is_some_and(|h| h > max_h) {
                                        *height = Some(max_h);
                                    }
                                }
                                applied_fixes.push(format!(
                                    "{}: OutOfViewportBounds -> clamped to {:.0}x{:.0}",
                                    comp.id, max_w, max_h
                                ));
                                changed = true;
                            }
                            "INV-SPLAT-04" => {
                                if let A2uiCatalogKind::SplatView { a11y_summary, .. } =
                                    &mut comp.kind
                                {
                                    *a11y_summary = format!(
                                        "3D Gaussian Splat viewport {}",
                                        sanitize_c_identifier(&comp.id)
                                    );
                                    applied_fixes.push(format!(
                                        "{}: INV-SPLAT-04 -> populated a11ySummary",
                                        comp.id
                                    ));
                                    changed = true;
                                }
                            }
                            _ => {}
                        }
                        if !changed && !surf_snapshot.components.contains_key(&d.component_id) {
                            patched_map.remove(&d.component_id);
                        }
                    }

                    // Also normalize any parent container negative gap if SiblingOverlap was reported.
                    if feedback
                        .directives
                        .iter()
                        .any(|d| d.violation_kind == "SiblingOverlap")
                    {
                        for comp in surf_snapshot.components.values() {
                            if patched_map.contains_key(&comp.id) {
                                continue;
                            }
                            let mut c = comp.clone();
                            let mut container_changed = false;
                            match &mut c.kind {
                                A2uiCatalogKind::Column { gap, .. }
                                | A2uiCatalogKind::Row { gap, .. }
                                | A2uiCatalogKind::Grid { gap, .. }
                                | A2uiCatalogKind::Card { gap, .. }
                                    if *gap < 12.0 =>
                                {
                                    *gap = 12.0;
                                    container_changed = true;
                                }
                                _ => {}
                            }
                            if container_changed {
                                applied_fixes
                                    .push(format!("{}: container gap -> 12px", c.id));
                                patched_map.insert(c.id.clone(), c);
                            }
                        }
                    }

                    let patched: Vec<A2uiComponent> = patched_map
                        .into_values()
                        .filter(|c| !c.id.is_empty())
                        .collect();

                    if patched.is_empty() {
                        return Ok(GenUiRepairOutcome::Unfixable {
                            rounds: round,
                            applied_fixes,
                            rendered_triangles: 0,
                            reason: String::from("no deterministic auto-repair rule matched"),
                            feedback: Some(feedback),
                        });
                    }

                    self.apply_a2ui_message(A2uiMessage::UpdateComponents {
                        surface_id: surface_id.to_string(),
                        components: patched,
                    })
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        Err(String::from("repair loop exited unexpectedly"))
    }
}

fn collect_component_tree(
    surf: &A2uiSurface,
    comp_id: &str,
    depth: usize,
    visited: &mut BTreeSet<String>,
    out: &mut Vec<GenUiComponentSummary>,
) {
    if depth > 64 || !visited.insert(comp_id.to_string()) {
        return;
    }
    let Some(comp) = surf.components.get(comp_id) else {
        return;
    };
    let (comp_type, child_ids, data_pointers, inline_splat_count) = summarize_component(comp);
    let children_clone = child_ids.clone();
    out.push(GenUiComponentSummary {
        id: comp.id.clone(),
        component_type: comp_type.to_string(),
        depth,
        visible: comp.visible,
        child_ids,
        data_pointers,
        inline_splat_count,
    });
    for child in children_clone {
        collect_component_tree(surf, &child, depth + 1, visited, out);
    }
}

fn push_text_binding(tv: &A2uiTextValue, out: &mut Vec<String>) {
    match tv {
        A2uiTextValue::Call { call } => {
            for arg in &call.args {
                if let vux_genui::A2uiCallArg::Text(inner) = arg {
                    push_text_binding(inner, out);
                }
            }
        }
        A2uiTextValue::Index { .. } => {}
        A2uiTextValue::Bound { path } => out.push(path.clone()),
        A2uiTextValue::Literal(s) => {
            let mut rest = s.as_str();
            while let Some(start) = rest.find("{/") {
                let after = &rest[start + 1..];
                if let Some(end) = after.find('}') {
                    out.push(after[..end].to_string());
                    rest = &after[end + 1..];
                } else {
                    break;
                }
            }
        }
    }
}

fn summarize_component(comp: &A2uiComponent) -> (&'static str, Vec<String>, Vec<String>, usize) {
    let mut ptrs = Vec::new();
    match &comp.kind {
        A2uiCatalogKind::Column { children, .. } => ("Column", children.clone(), ptrs, 0),
        A2uiCatalogKind::Row { children, .. } => ("Row", children.clone(), ptrs, 0),
        A2uiCatalogKind::ScrollView { children, .. } => ("ScrollView", children.clone(), ptrs, 0),
        A2uiCatalogKind::Grid { children, .. } => ("Grid", children.clone(), ptrs, 0),
        A2uiCatalogKind::Card { children, .. } => ("Card", children.clone(), ptrs, 0),
        A2uiCatalogKind::Text { text, .. } => {
            push_text_binding(text, &mut ptrs);
            ("Text", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Badge { label, .. } => {
            push_text_binding(label, &mut ptrs);
            ("Badge", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Button { label, .. } => {
            push_text_binding(label, &mut ptrs);
            ("Button", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::CheckBox {
            label,
            checked_path,
            ..
        } => {
            push_text_binding(label, &mut ptrs);
            if let Some(p) = checked_path {
                ptrs.push(p.clone());
            }
            ("CheckBox", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Switch {
            label,
            checked_path,
            ..
        } => {
            push_text_binding(label, &mut ptrs);
            if let Some(p) = checked_path {
                ptrs.push(p.clone());
            }
            ("Switch", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::TextField { value, .. } => {
            if let Some(v) = value {
                push_text_binding(v, &mut ptrs);
            }
            ("TextField", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Slider {
            label, value_path, ..
        } => {
            push_text_binding(label, &mut ptrs);
            if let Some(p) = value_path {
                ptrs.push(p.clone());
            }
            ("Slider", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Progress { value_path, .. } => {
            if let Some(p) = value_path {
                ptrs.push(p.clone());
            }
            ("Progress", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Divider => ("Divider", Vec::new(), ptrs, 0),
        A2uiCatalogKind::Modal {
            title, children, ..
        } => {
            push_text_binding(title, &mut ptrs);
            ("Modal", children.clone(), ptrs, 0)
        }
        A2uiCatalogKind::SplatView {
            inline_splats_3d,
            inline_splats_2d,
            overlay_children,
            ..
        } => {
            let n3 = inline_splats_3d.as_ref().map_or(0, Vec::len);
            let n2 = inline_splats_2d.as_ref().map_or(0, Vec::len);
            ("SplatView", overlay_children.clone(), ptrs, n3 + n2)
        }
        A2uiCatalogKind::Table {
            rows,
            rows_path,
            ..
        } => {
            if let Some(p) = rows_path {
                ptrs.push(p.clone());
            }
            for row in rows {
                for cell in row {
                    push_text_binding(cell, &mut ptrs);
                }
            }
            ("Table", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::TreeView {
            items,
            selected_path,
            ..
        } => {
            if let Some(p) = selected_path {
                ptrs.push(p.clone());
            }
            for it in items {
                push_text_binding(&it.label, &mut ptrs);
            }
            ("TreeView", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Tabs {
            tabs,
            active_path,
            ..
        } => {
            if let Some(p) = active_path {
                ptrs.push(p.clone());
            }
            for t in tabs {
                push_text_binding(t, &mut ptrs);
            }
            ("Tabs", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Select {
            label,
            selected_path,
            ..
        } => {
            push_text_binding(label, &mut ptrs);
            if let Some(p) = selected_path {
                ptrs.push(p.clone());
            }
            ("Select", Vec::new(), ptrs, 0)
        }
        A2uiCatalogKind::Combobox {
            label,
            query_path,
            ..
        } => {
            push_text_binding(label, &mut ptrs);
            if let Some(p) = query_path {
                ptrs.push(p.clone());
            }
            ("Combobox", Vec::new(), ptrs, 0)
        }
    }
}
