//! Domain-Agnostic Pre-Render Semantic Verification Gate (`REQ-SEM-06`).

use vux_math::{MotionProfile, OklchColor, motion_parallax_scale, resolve_motion_profile, wcag_contrast_ratio};

use crate::cinematics::{CameraTrajectory, PerceptualFocusRig};
use crate::dataviz::{Analytical3DScene, project_scene_to_vector_canvas};
use crate::error::SemDiagCode;
use crate::forms::{FormModel, SemanticFieldKind, lower_form_to_element};
use crate::layout::{GridItemSpec, GridSpec, solve_responsive_grid};
use crate::navigation::{FocusTrapStack, SpatialGraph};
use vux_runtime::a11y::build_accesskit_tree_update;
use vux_runtime::layout::TaffyLayoutEngine;
use vux_runtime::scene::UiTree;
use vux_runtime::theme::Theme;

/// Single structured violation emitted by [`verify_semantic_*`] checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticGateViolation {
    pub code: SemDiagCode,
    pub layer: &'static str,
    pub target: String,
    pub detail: String,
}

/// Machine-readable gate verification receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticGateReport {
    pub passed: bool,
    pub checked_items: usize,
    pub violations: Vec<SemanticGateViolation>,
}

impl SemanticGateReport {
    fn from_violations(checked_items: usize, violations: Vec<SemanticGateViolation>) -> Self {
        Self {
            passed: violations.is_empty(),
            checked_items,
            violations,
        }
    }
}

/// Verifies responsive grid specification, viewport validity, WCAG 2.2 AA `24x24` target size floor,
/// and non-overlapping solved track bounds.
pub fn verify_semantic_grid(
    spec: &GridSpec,
    items: &[GridItemSpec],
    viewport_w: f64,
) -> SemanticGateReport {
    let mut violations = Vec::new();
    match solve_responsive_grid(spec, items, viewport_w) {
        Ok(tracks) => {
            for (idx, tr) in tracks.iter().enumerate() {
                if tr.w <= 0.0 || tr.h < 0.0 {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::InvalidDimension,
                        layer: "layout",
                        target: tr.key.clone(),
                        detail: format!("Solved track has invalid dimensions {}x{}", tr.w, tr.h),
                    });
                } else if tr.w < 24.0 || (tr.h > 0.0 && tr.h < 24.0) {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::TargetSizeViolation,
                        layer: "layout",
                        target: tr.key.clone(),
                        detail: format!(
                            "Solved track {:.1}x{:.1} violates WCAG 2.2 AA 24x24 target size floor",
                            tr.w, tr.h
                        ),
                    });
                }
                if let Some(item) = items.get(idx)
                    && item.min_height > 0.0
                    && item.min_height < 24.0
                {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::TargetSizeViolation,
                        layer: "layout",
                        target: item.key.clone(),
                        detail: format!(
                            "GridItemSpec min_height {:.1} < 24.0 WCAG 2.2 AA target floor",
                            item.min_height
                        ),
                    });
                }
                if tr.x < -1.0e-3 || tr.x + tr.w > viewport_w + 1.0e-3 {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::InvalidGridConstraint,
                        layer: "layout",
                        target: tr.key.clone(),
                        detail: format!(
                            "Solved track [{:.1}..{:.1}] overflows viewport width {:.1}",
                            tr.x,
                            tr.x + tr.w,
                            viewport_w
                        ),
                    });
                }
            }
            // Pairwise track AABB non-overlap verification.
            for i in 0..tracks.len() {
                let a = &tracks[i];
                for b in tracks.iter().skip(i + 1) {
                    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    if ox > 1.0e-3 && oy > 1.0e-3 {
                        violations.push(SemanticGateViolation {
                            code: SemDiagCode::InvalidGridConstraint,
                            layer: "layout",
                            target: format!("{}<->{}", a.key, b.key),
                            detail: format!(
                                "Solved grid tracks overlap by {:.2}x{:.2} px",
                                ox, oy
                            ),
                        });
                    }
                }
            }
            SemanticGateReport::from_violations(tracks.len().max(1), violations)
        }
        Err(err) => {
            violations.push(SemanticGateViolation {
                code: err.diag_code(),
                layer: "layout",
                target: String::from("grid"),
                detail: err.detail().to_string(),
            });
            SemanticGateReport::from_violations(items.len().max(1), violations)
        }
    }
}

/// Verifies form constraint specs, optional OKLCH contrast pair (`>= 4.5:1`), and AccessKit
/// `\u{2022}` masking on `MaskedSecret` fields.
pub fn verify_semantic_form(
    form: &FormModel,
    contrast_pair: Option<(OklchColor, OklchColor)>,
) -> SemanticGateReport {
    let mut violations = Vec::new();
    let count = form.field_ids().len().max(1);

    for id in form.field_ids() {
        if let Some(spec) = form.spec(id)
            && let Err(err) = spec.validate_spec()
        {
            violations.push(SemanticGateViolation {
                code: err.diag_code(),
                layer: "forms",
                target: id.clone(),
                detail: err.detail().to_string(),
            });
        }
        if let Some(state) = form.get(id)
            && let Err(err) = state.value.validate_finite()
        {
            violations.push(SemanticGateViolation {
                code: err.diag_code(),
                layer: "forms",
                target: id.clone(),
                detail: err.detail().to_string(),
            });
        }
    }

    if let Some((fg, bg)) = contrast_pair {
        match wcag_contrast_ratio(fg, bg) {
            Ok(cr) if cr >= 4.5 => {}
            Ok(cr) => violations.push(SemanticGateViolation {
                code: SemDiagCode::ContrastViolation,
                layer: "forms",
                target: String::from("contrast_pair"),
                detail: format!("WCAG contrast {cr:.2}:1 < 4.50:1"),
            }),
            Err(err) => violations.push(SemanticGateViolation {
                code: SemDiagCode::NonFiniteInput,
                layer: "forms",
                target: String::from("contrast_pair"),
                detail: format!("Invalid OKLCH contrast input: {err:?}"),
            }),
        }
    }

    // Verify MaskedSecret never leaks cleartext in AccessKit values.
    let has_secrets = form
        .field_ids()
        .iter()
        .filter_map(|id| form.spec(id))
        .any(|sp| matches!(sp.kind, SemanticFieldKind::MaskedSecret));
    if has_secrets {
        let tree = lower_form_to_element(form, None, "submit", "Submit").build_tree(&Theme::obsidian());
        let mut engine = TaffyLayoutEngine::new();
        let computed = engine.compute(&tree, 1024.0, 768.0);
        let update = build_accesskit_tree_update(&tree, &computed);
        for id in form.field_ids() {
            if let Some(spec) = form.spec(id)
                && matches!(spec.kind, SemanticFieldKind::MaskedSecret)
                && let Some(state) = form.get(id)
                && let crate::forms::FieldValue::Text(ref raw_secret) = state.value
                && !raw_secret.is_empty()
            {
                let Some(nid) = tree.find_by_key(&format!("field_{id}")) else {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::GateCheckFailed,
                        layer: "forms",
                        target: id.clone(),
                        detail: String::from("MaskedSecret field missing from lowered UiTree"),
                    });
                    continue;
                };
                let Some((_, ak_node)) = update.nodes.iter().find(|(ak_id, _)| ak_id.0 == nid) else {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::GateCheckFailed,
                        layer: "forms",
                        target: id.clone(),
                        detail: String::from("MaskedSecret field missing from AccessKit tree update"),
                    });
                    continue;
                };
                let exposed = ak_node.value().unwrap_or("");
                if exposed.is_empty()
                    || exposed == raw_secret
                    || exposed.chars().count() != raw_secret.chars().count()
                    || !exposed.chars().all(|c| c == '\u{2022}')
                {
                    violations.push(SemanticGateViolation {
                        code: SemDiagCode::GateCheckFailed,
                        layer: "forms",
                        target: id.clone(),
                        detail: String::from(
                            "MaskedSecret field did not mask AccessKit value with matching U+2022 bullets",
                        ),
                    });
                }
            }
        }
    }

    SemanticGateReport::from_violations(count, violations)
}

/// Verifies analytical 3D scene finiteness, camera bounds, and deterministic vector projection.
pub fn verify_semantic_dataviz(scene: &Analytical3DScene, w: f32, h: f32) -> SemanticGateReport {
    let mut violations = Vec::new();
    let count = (scene.primitives.len() + scene.series.len() + scene.splats.len()).max(1);
    if let Err(err) = project_scene_to_vector_canvas(scene, w, h, false) {
        violations.push(SemanticGateViolation {
            code: err.diag_code(),
            layer: "dataviz",
            target: String::from("scene"),
            detail: err.detail().to_string(),
        });
    }
    SemanticGateReport::from_violations(count, violations)
}

/// Verifies `SpatialGraph` `REACH-1`, `REACH-2`, coordinate uniqueness, and hierarchy acyclicity.
pub fn verify_semantic_navigation(graph: &SpatialGraph) -> SemanticGateReport {
    let mut violations = Vec::new();
    let count = graph.nodes.len().max(1);
    if let Err(err) = graph.verify() {
        violations.push(SemanticGateViolation {
            code: err.diag_code(),
            layer: "navigation",
            target: String::from("spatial_graph"),
            detail: err.detail().to_string(),
        });
    }
    SemanticGateReport::from_violations(count, violations)
}

/// Verifies perceptual focus rig, optional trajectory, and strict `K-P-4` motion bounds.
pub fn verify_semantic_motion(
    rig: &PerceptualFocusRig,
    trajectory: Option<&CameraTrajectory>,
    observed_parallax_shift: f64,
    ua_prefers_reduced: bool,
) -> SemanticGateReport {
    let mut violations = Vec::new();
    if let Err(err) = rig.validate() {
        violations.push(SemanticGateViolation {
            code: err.diag_code(),
            layer: "cinematics",
            target: String::from("perceptual_focus_rig"),
            detail: err.detail().to_string(),
        });
    }
    if let Some(tr) = trajectory
        && let Err(err) = tr.validate()
    {
        violations.push(SemanticGateViolation {
            code: err.diag_code(),
            layer: "cinematics",
            target: String::from("camera_trajectory"),
            detail: err.detail().to_string(),
        });
    }

    let eff = resolve_motion_profile(ua_prefers_reduced, rig.display.motion_profile, None);
    let expected_scale = motion_parallax_scale(eff);
    // K-P-4 / L-3003 nausea ceiling: Full <= 200 ED-units, Reduce <= 200 * 0.3 = 60 ED-units, Still == 0.
    const PARALLAX_MAX_FULL_ED: f64 = 200.0;
    let reduce_cap = PARALLAX_MAX_FULL_ED * expected_scale;
    if !observed_parallax_shift.is_finite() {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::NonFiniteInput,
            layer: "cinematics",
            target: String::from("parallax"),
            detail: format!("Observed parallax shift is non-finite: {observed_parallax_shift}"),
        });
    } else if eff == MotionProfile::Still && observed_parallax_shift.abs() > 0.0 {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::MotionProfileViolation,
            layer: "cinematics",
            target: String::from("motion_profile"),
            detail: format!(
                "MotionProfile::Still requires parallax == 0.0, observed {observed_parallax_shift}"
            ),
        });
    } else if eff == MotionProfile::Reduce
        && (expected_scale > 0.3 + 1e-12 || observed_parallax_shift.abs() > reduce_cap + 1e-9)
    {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::MotionProfileViolation,
            layer: "cinematics",
            target: String::from("motion_profile"),
            detail: format!(
                "MotionProfile::Reduce exceeded parallax cap {reduce_cap:.2} (observed {observed_parallax_shift:.3}, scale {expected_scale:.3})"
            ),
        });
    } else if eff == MotionProfile::Full && observed_parallax_shift.abs() > PARALLAX_MAX_FULL_ED + 1e-9 {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::MotionProfileViolation,
            layer: "cinematics",
            target: String::from("motion_profile"),
            detail: format!(
                "MotionProfile::Full exceeded L-3003 nausea parallax ceiling {PARALLAX_MAX_FULL_ED:.1} (observed {observed_parallax_shift:.3})"
            ),
        });
    }

    SemanticGateReport::from_violations(1 + usize::from(trajectory.is_some()), violations)
}

/// Verifies focus trap restoration integrity and AccessKit dialog role on live UI trees.
pub fn verify_semantic_focus_trap(tree: &UiTree, traps: &FocusTrapStack) -> SemanticGateReport {
    let mut violations = Vec::new();
    let has_open_modal = tree.active_modal_root().is_some();
    if has_open_modal && traps.depth() == 0 {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::GateCheckFailed,
            layer: "navigation",
            target: String::from("focus_trap"),
            detail: String::from("Open modal detected without an active FocusTrapStack entry"),
        });
    }
    if let Some(frame) = traps.active_trap()
        && let Some(ref ret_key) = frame.return_focus_key
        && tree.find_by_key(ret_key).is_none()
    {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::UnknownNode,
            layer: "navigation",
            target: ret_key.clone(),
            detail: format!(
                "Active focus trap '{}' return_focus_key '{ret_key}' not present in UiTree",
                frame.trap_id
            ),
        });
    }
    if !has_open_modal
        && let Some(fid) = tree.focused_node
        && tree.get(fid).is_none()
    {
        violations.push(SemanticGateViolation {
            code: SemDiagCode::UnknownNode,
            layer: "navigation",
            target: format!("node_{fid}"),
            detail: String::from("UiTree::focused_node points to a non-existent node"),
        });
    }
    SemanticGateReport::from_violations(1 + traps.depth(), violations)
}
