//! Perceptual Depth Rendering Bridge: Beer-Lambert Aerial Perspective, Focus-Invariant
//! Parallax, `K-P-4` Motion Resolution, and `DIR-07` Dual-Tier Conformance (`VUX-SPEC-06`).
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`vux-math` only).
//! - Pure-integer `PerceptualConfigQ16` / `sample_node_perceptual_q16` compile unconditionally
//!   on bare-metal `thumbv6m-none-eabi` (`--no-default-features`, zero `f64`, zero `alloc`).
//! - `CONTRA-04` / `HH-3003`: Class 1B/3 analytical SDF backends consume `material.sdf_feather`
//!   derived from `r_blur`; Class 2 `svg_path` emits strictly `0` `feGaussianBlur` filters.
//! - `R-14` Accessibility Invariant: Beer-Lambert opacity NEVER hides or strips ARIA nodes.

#[cfg(all(feature = "f64", feature = "alloc"))]
use alloc::vec::Vec;

use vux_math::{
    ConformanceTier, DiffuminationParamsQ16, DiffuminationSampleQ16, EffectiveDisplayQ16,
    MotionProfile, ParallaxParamsQ16, ParallaxSampleQ16, Q16, VuxError, compute_parallax_q16,
    resolve_motion_profile, sample_diffumination_q16,
};

#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_bsp::{MAX_RENDER_BSP_DEPTH, RenderBsp3D};
#[cfg(all(feature = "f64", feature = "alloc"))]
use vux_math::{
    DiffuminationParams, DiffuminationSample, EffectiveDisplay, GradientStop, OklchColor,
    PaintStyle, ParallaxParams, PerceptualDiagCode, RenderPrimitive, Sha256Hasher,
    compute_parallax, require_finite, sample_diffumination,
};

#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::backend::{quantize_scene_to_q16, quantize_scene_to_q16_with_glyph_grid};
#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::screen_sor::{ProjectionResult, RuntimeTarget, VuxScreenGraph, project_screen};

// ============================================================================
// 1. Unconditional Pure-Integer Class 0/1A Perceptual Bridge (Zero `f64`)
// ============================================================================

/// Pure-integer Class 0/1A perceptual configuration (zero `f64`, zero `alloc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerceptualConfigQ16 {
    pub conformance_tier: ConformanceTier,
    pub ed: EffectiveDisplayQ16,
    pub diffumination: DiffuminationParamsQ16,
    pub parallax: ParallaxParamsQ16,
    pub ua_prefers_reduced: bool,
    pub motion_override: Option<MotionProfile>,
}

impl Default for PerceptualConfigQ16 {
    #[inline]
    fn default() -> Self {
        Self {
            conformance_tier: ConformanceTier::Certified,
            ed: EffectiveDisplayQ16::default(),
            diffumination: DiffuminationParamsQ16::default(),
            parallax: ParallaxParamsQ16 {
                focus_z: Q16::from_int(0),
                camera_to_focus_zc: Q16::from_int(600),
                gain: Q16::from_int(1),
            },
            ua_prefers_reduced: false,
            motion_override: None,
        }
    }
}

/// Pure-integer Class 0/1A per-node perceptual sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerceptualNodeSampleQ16 {
    pub effective_motion_profile: MotionProfile,
    pub conformance_tier: ConformanceTier,
    pub diffumination: DiffuminationSampleQ16,
    pub parallax: ParallaxSampleQ16,
}

/// Evaluates Beer-Lambert diffumination and focus-invariant parallax in pure integer `Q16.16`.
pub fn sample_node_perceptual_q16(
    config: &PerceptualConfigQ16,
    z: Q16,
    viewer_u: Q16,
    viewer_v: Q16,
) -> Result<PerceptualNodeSampleQ16, VuxError> {
    let resolved_profile = resolve_motion_profile(
        config.ua_prefers_reduced,
        config.ed.motion_profile,
        config.motion_override,
    );
    let resolved_ed = EffectiveDisplayQ16 {
        motion_profile: resolved_profile,
        ..config.ed
    };
    let diff = sample_diffumination_q16(&resolved_ed, &config.diffumination, z)?;
    let par = compute_parallax_q16(&resolved_ed, &config.parallax, z, viewer_u, viewer_v)?;
    Ok(PerceptualNodeSampleQ16 {
        effective_motion_profile: resolved_profile,
        conformance_tier: config.conformance_tier,
        diffumination: diff,
        parallax: par,
    })
}

// ============================================================================
// 2. Host `f64 + alloc` Perceptual Render Pipeline & `VuxScreenGraph` Bridge
// ============================================================================

/// Full-precision perceptual rendering configuration (`VUX-SPEC-06` §1.2, §3).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerceptualSceneConfig {
    pub conformance_tier: ConformanceTier,
    pub ed: EffectiveDisplay,
    pub diffumination: DiffuminationParams,
    pub parallax: ParallaxParams,
    pub ua_prefers_reduced: bool,
    pub motion_override: Option<MotionProfile>,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl Default for PerceptualSceneConfig {
    #[inline]
    fn default() -> Self {
        Self {
            conformance_tier: ConformanceTier::Certified,
            ed: EffectiveDisplay::default(),
            diffumination: DiffuminationParams::default(),
            parallax: ParallaxParams::default(),
            ua_prefers_reduced: false,
            motion_override: None,
        }
    }
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl PerceptualSceneConfig {
    /// Returns the `EffectiveDisplay` with `motion_profile` resolved via the `K-P-4` lattice.
    #[inline]
    pub const fn resolved_ed(&self) -> EffectiveDisplay {
        self.ed
            .with_resolved_motion(self.ua_prefers_reduced, self.motion_override)
    }
}

/// Per-primitive perceptual effect telemetry recorded during projection.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerceptualNodeEffect {
    pub prim_id: u32,
    pub z_eff: f64,
    pub delta: f64,
    pub alpha_air: f64,
    pub r_blur: f64,
    pub sigma_air: f64,
    pub parallax_dx: f64,
    pub parallax_dy: f64,
    pub out_of_scene_depth: bool,
    pub excessive_parallax: bool,
    pub effective_motion_profile: MotionProfile,
    pub conformance_tier: ConformanceTier,
}

/// Output of applying perceptual depth physics to a primitive list.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone, PartialEq)]
pub struct PerceptualSceneProjection {
    pub conformance_tier: ConformanceTier,
    pub resolved_ed: EffectiveDisplay,
    pub primitives: Vec<RenderPrimitive>,
    pub gradient_stops: Vec<GradientStop>,
    pub effects: Vec<PerceptualNodeEffect>,
    pub diagnostics: Vec<PerceptualDiagCode>,
}

/// Applies Beer-Lambert aerial perspective (`alpha_air`, `sigma_air`) to an `OklchColor`.
///
/// Scales OKLCH chroma `c` by `sigma_air` and opacity `a` by `alpha_air` while preserving
/// perceptual lightness `l` and hue `h`.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn apply_diffumination_to_oklch(color: OklchColor, sample: &DiffuminationSample) -> OklchColor {
    OklchColor::new(
        color.l,
        (color.c * sample.sigma_air).max(0.0),
        color.h,
        (color.a * sample.alpha_air).clamp(0.0, 1.0),
    )
}

/// Applies Beer-Lambert attenuation to a `PaintStyle` (`Solid` directly; gradient stops via
/// `apply_diffumination_to_gradient_stops`).
#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
pub fn apply_diffumination_to_paint(paint: PaintStyle, sample: &DiffuminationSample) -> PaintStyle {
    match paint {
        PaintStyle::Solid(c) => PaintStyle::Solid(apply_diffumination_to_oklch(c, sample)),
        other => other,
    }
}

/// Applies Beer-Lambert attenuation to a slice of `GradientStop`s.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn apply_diffumination_to_gradient_stops(
    stops: &[GradientStop],
    sample: &DiffuminationSample,
) -> Vec<GradientStop> {
    let mut out = Vec::with_capacity(stops.len());
    for s in stops {
        out.push(GradientStop {
            offset: s.offset,
            color: apply_diffumination_to_oklch(s.color, sample),
        });
    }
    out
}

/// Helper: clones and attenuates gradient stops for any `LinearGradient`/`RadialGradient` paint
/// with 32-bit overflow-safe bounds checking (covers BOTH `fill` and `stroke`, `BUG-ADV3-02`).
#[cfg(all(feature = "f64", feature = "alloc"))]
fn attenuate_gradient_paint(
    paint: &mut PaintStyle,
    source_stops: &[GradientStop],
    out_stops: &mut Vec<GradientStop>,
    diff: &DiffuminationSample,
) -> Result<(), VuxError> {
    let span = match *paint {
        PaintStyle::LinearGradient {
            stops_offset,
            stops_len,
            ..
        }
        | PaintStyle::RadialGradient {
            stops_offset,
            stops_len,
            ..
        } => Some((stops_offset as usize, stops_len as usize)),
        _ => None,
    };
    if let Some((off, len)) = span
        && let Some(end) = off.checked_add(len)
        && end <= source_stops.len()
        && diff.delta > 0.0
    {
        let new_off = u32::try_from(out_stops.len()).map_err(|_| VuxError::DomainOverflow)?;
        let atten = apply_diffumination_to_gradient_stops(&source_stops[off..end], diff);
        out_stops.extend_from_slice(&atten);
        match paint {
            PaintStyle::LinearGradient { stops_offset, .. }
            | PaintStyle::RadialGradient { stops_offset, .. } => {
                *stops_offset = new_off;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Applies Beer-Lambert diffumination and focus-invariant parallax to a single `RenderPrimitive`.
///
/// Uses the primitive AABB center Z as `z_eff`:
/// - Validates finiteness of primitive AABB, translation, and `sdf_feather` (`BUG-ADV3-01`).
/// - Attenuates OKLCH chroma (`sigma_air`) and alpha (`alpha_air`) on solid fill/stroke.
/// - Sets `material.sdf_feather = material.sdf_feather.max(r_blur)` for analytical SDF blur
///   in Class 1B/3 (`CONTRA-04`), while `svg_path` emits `0` `feGaussianBlur` filters (`HH-3003`).
/// - Translates world X/Y (`transform.m[0][3]`, `m[1][3]`) and `aabb` by `(parallax_dx, parallax_dy)`.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn apply_perceptual_depth_to_primitive(
    prim: &RenderPrimitive,
    config: &PerceptualSceneConfig,
    viewer_u: f64,
    viewer_v: f64,
) -> Result<(RenderPrimitive, PerceptualNodeEffect), VuxError> {
    prim.aabb.min.require_finite()?;
    prim.aabb.max.require_finite()?;
    require_finite(prim.transform.m[0][3])?;
    require_finite(prim.transform.m[1][3])?;
    require_finite(prim.material.sdf_feather)?;

    let resolved_ed = config.resolved_ed();
    let sum_z = prim.aabb.min.z + prim.aabb.max.z;
    let z_eff = if sum_z.is_finite() {
        0.5 * sum_z
    } else {
        0.5 * prim.aabb.min.z + 0.5 * prim.aabb.max.z
    };
    let diff = sample_diffumination(&resolved_ed, &config.diffumination, z_eff)?;
    let par = compute_parallax(&resolved_ed, &config.parallax, z_eff, viewer_u, viewer_v)?;

    let mut out = *prim;
    out.material.fill = apply_diffumination_to_paint(out.material.fill, &diff);
    out.material.stroke = apply_diffumination_to_paint(out.material.stroke, &diff);
    if diff.r_blur > out.material.sdf_feather {
        out.material.sdf_feather = diff.r_blur;
    }
    if diff.alpha_air < 1.0 - 1.0e-12 {
        out.material.opaque = false;
    }

    out.transform.m[0][3] += par.dx;
    out.transform.m[1][3] += par.dy;
    out.aabb.min.x += par.dx;
    out.aabb.max.x += par.dx;
    out.aabb.min.y += par.dy;
    out.aabb.max.y += par.dy;
    require_finite(out.transform.m[0][3])?;
    require_finite(out.transform.m[1][3])?;
    out.aabb.min.require_finite()?;
    out.aabb.max.require_finite()?;

    let effect = PerceptualNodeEffect {
        prim_id: prim.id,
        z_eff,
        delta: diff.delta,
        alpha_air: diff.alpha_air,
        r_blur: diff.r_blur,
        sigma_air: diff.sigma_air,
        parallax_dx: par.dx,
        parallax_dy: par.dy,
        out_of_scene_depth: diff.out_of_scene_depth,
        excessive_parallax: par.excessive_parallax,
        effective_motion_profile: resolved_ed.motion_profile,
        conformance_tier: config.conformance_tier,
    };
    Ok((out, effect))
}

/// Applies perceptual depth physics to a full slice of `RenderPrimitive`s and collects
/// deduplicated `L-3002`, `L-3003`, and `CERT-0001` diagnostics.
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn apply_perceptual_scene_to_primitives(
    primitives: &[RenderPrimitive],
    gradient_stops: &[GradientStop],
    config: &PerceptualSceneConfig,
    viewer_u: f64,
    viewer_v: f64,
) -> Result<PerceptualSceneProjection, VuxError> {
    let resolved_ed = config.resolved_ed();
    resolved_ed.validate()?;
    config.diffumination.validate()?;
    config.parallax.validate()?;
    require_finite(viewer_u)?;
    require_finite(viewer_v)?;

    let mut out_prims = Vec::with_capacity(primitives.len());
    let mut out_stops = gradient_stops.to_vec();
    let mut effects = Vec::with_capacity(primitives.len());
    let mut diagnostics = Vec::new();

    if !config.conformance_tier.is_certified() {
        diagnostics.push(PerceptualDiagCode::CompatAdapterActive);
    }

    let mut saw_out_of_scene = false;
    let mut saw_excessive_parallax = false;

    for prim in primitives {
        let (mut tp, eff) = apply_perceptual_depth_to_primitive(prim, config, viewer_u, viewer_v)?;
        if eff.delta > 0.0
            && (matches!(
                tp.material.fill,
                PaintStyle::LinearGradient { .. } | PaintStyle::RadialGradient { .. }
            ) || matches!(
                tp.material.stroke,
                PaintStyle::LinearGradient { .. } | PaintStyle::RadialGradient { .. }
            ))
        {
            let diff = sample_diffumination(&resolved_ed, &config.diffumination, eff.z_eff)?;
            attenuate_gradient_paint(&mut tp.material.fill, gradient_stops, &mut out_stops, &diff)?;
            attenuate_gradient_paint(&mut tp.material.stroke, gradient_stops, &mut out_stops, &diff)?;
        }
        if eff.out_of_scene_depth {
            saw_out_of_scene = true;
        }
        if eff.excessive_parallax {
            saw_excessive_parallax = true;
        }
        out_prims.push(tp);
        effects.push(eff);
    }

    if saw_out_of_scene {
        diagnostics.push(PerceptualDiagCode::OutOfSceneDepth);
    }
    if saw_excessive_parallax {
        diagnostics.push(PerceptualDiagCode::ParallaxExcessive);
    }

    Ok(PerceptualSceneProjection {
        conformance_tier: config.conformance_tier,
        resolved_ed,
        primitives: out_prims,
        gradient_stops: out_stops,
        effects,
        diagnostics,
    })
}

/// Projects a `VuxScreenGraph` cleanly for `target` and overlays `PerceptualSceneConfig`
/// while strictly upholding:
/// - Single-SoR Immutability (`graph.sha256()` unchanged).
/// - `R-14` Accessibility Invariant (`ProjectionResult::aria_tree` is NEVER hidden or trimmed
///   as a function of Beer-Lambert opacity or depth).
/// - Post-perceptual consistency: rebuilds `proj.bsp`, refreshes `proj.q16_input`, and updates
///   `proj.projection_sha256` from the parallax-shifted & diffuminated primitives (`BUG-ADV3-02`).
#[cfg(all(feature = "f64", feature = "alloc"))]
pub fn project_screen_with_perceptual(
    graph: &VuxScreenGraph,
    target: RuntimeTarget,
    time_s: f64,
    state_id: u8,
    config: &PerceptualSceneConfig,
    viewer_u: f64,
    viewer_v: f64,
) -> Result<(ProjectionResult, PerceptualSceneProjection), VuxError> {
    let mut proj = project_screen(graph, target, time_s, state_id)?;
    let perc = apply_perceptual_scene_to_primitives(
        &proj.primitives,
        &proj.gradient_stops,
        config,
        viewer_u,
        viewer_v,
    )?;
    proj.primitives = perc.primitives.clone();
    proj.gradient_stops = perc.gradient_stops.clone();

    // Rebuild Tier 2 RenderBsp3D from post-parallax primitive AABBs.
    proj.bsp = if proj.primitives.is_empty() {
        None
    } else {
        Some(RenderBsp3D::build_static(&proj.primitives, 2.5)?)
    };
    proj.diagnostics.bsp_max_depth = proj.bsp.as_ref().map_or(0, |b| b.max_depth);
    proj.diagnostics.bsp_depth_ok =
        usize::from(proj.diagnostics.bsp_max_depth) <= MAX_RENDER_BSP_DEPTH;

    // Refresh Class 0/1A Q16 snapshot if previously quantized.
    if proj.q16_input.is_some() {
        let ri = proj.as_render_input();
        proj.q16_input = match target {
            RuntimeTarget::PhysicalBraille => quantize_scene_to_q16_with_glyph_grid(
                &ri,
                (proj.viewport.width as f64) * 2.0,
                (proj.viewport.height as f64) * 4.0,
            )
            .ok(),
            _ => quantize_scene_to_q16(&ri).ok(),
        };
    }

    // Recompute deterministic projection_sha256 binding base projection + perceptual overlay.
    let mut h = Sha256Hasher::new();
    h.update(&proj.projection_sha256);
    h.update(perc.conformance_tier.as_str().as_bytes());
    h.update(perc.resolved_ed.motion_profile.as_str().as_bytes());
    h.update(&perc.resolved_ed.width.to_bits().to_le_bytes());
    h.update(&perc.resolved_ed.height.to_bits().to_le_bytes());
    h.update(&perc.resolved_ed.rho_dpi.to_bits().to_le_bytes());
    h.update(&perc.resolved_ed.viewing_distance_mm.to_bits().to_le_bytes());
    for eff in &perc.effects {
        h.update(&eff.prim_id.to_le_bytes());
        h.update(&eff.alpha_air.to_bits().to_le_bytes());
        h.update(&eff.r_blur.to_bits().to_le_bytes());
        h.update(&eff.sigma_air.to_bits().to_le_bytes());
        h.update(&eff.parallax_dx.to_bits().to_le_bytes());
        h.update(&eff.parallax_dy.to_bits().to_le_bytes());
    }
    for stop in &proj.gradient_stops {
        h.update(&stop.offset.to_bits().to_le_bytes());
        h.update(&stop.color.l.to_bits().to_le_bytes());
        h.update(&stop.color.c.to_bits().to_le_bytes());
        h.update(&stop.color.h.to_bits().to_le_bytes());
        h.update(&stop.color.a.to_bits().to_le_bytes());
    }
    proj.projection_sha256 = h.finalize();

    Ok((proj, perc))
}
