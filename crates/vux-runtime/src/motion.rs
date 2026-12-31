//! Tier-1 Deterministic Spring Motion Engine (`SpringStepperQ30` + `EasingCurve` + `K-P-4`)
//! for `vux-runtime` (`VUX-SPEC-13` §4.2.1).
//!
//! Strictly preserves the acyclic crate DAG: imports only Ring-0 `vux_math` (`SpringParams`,
//! `SpringStepperQ30`, `EasingCurve`, `sample_easing`, `MotionProfile`, `resolve_motion_profile`)
//! with zero dependency on `vux-semantic` and zero `unsafe` code.

use serde::{Deserialize, Serialize};
use vux_math::{
    EasingCurve, MotionProfile, Q16, SpringParams, SpringStepperQ30, resolve_motion_profile,
    sample_easing,
};

use crate::scene::{UiNodeId, UiNodeKind, UiTree};

/// Pure 2D affine render transform applied without triggering Taffy layout rebuilds (`P2` + `P3`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RenderTransform2D {
    pub tx: f32,
    pub ty: f32,
    pub sx: f32,
    pub sy: f32,
    pub opacity: f32,
}

impl Default for RenderTransform2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl RenderTransform2D {
    pub const IDENTITY: Self = Self {
        tx: 0.0,
        ty: 0.0,
        sx: 1.0,
        sy: 1.0,
        opacity: 1.0,
    };

    /// Returns a finite-clamped copy safe for Vello affine submission.
    #[inline]
    pub fn sanitized(self) -> Self {
        Self {
            tx: if self.tx.is_finite() { self.tx } else { 0.0 },
            ty: if self.ty.is_finite() { self.ty } else { 0.0 },
            sx: if self.sx.is_finite() {
                self.sx.clamp(0.01, 16.0)
            } else {
                1.0
            },
            sy: if self.sy.is_finite() {
                self.sy.clamp(0.01, 16.0)
            } else {
                1.0
            },
            opacity: if self.opacity.is_finite() {
                self.opacity.clamp(0.0, 1.0)
            } else {
                1.0
            },
        }
    }

    #[inline]
    pub fn is_identity(self) -> bool {
        self.tx.abs() <= 1e-5
            && self.ty.abs() <= 1e-5
            && (self.sx - 1.0).abs() <= 1e-5
            && (self.sy - 1.0).abs() <= 1e-5
            && (self.opacity - 1.0).abs() <= 1e-5
    }
}

/// Animatable Tier-1 scalar properties driven by [`MotionController`] without layout invalidation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimProperty {
    TranslateX,
    TranslateY,
    ScaleX,
    ScaleY,
    Opacity,
    IconProgress,
    SlideProgress,
}

/// Serde-serializable Tier-1 DTO for persisted spring specs on [`UiTree`] (Ring-0
/// `vux_math::SpringParams` intentionally carries zero external crates / no `serde` derives).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RuntimeSpringSpec {
    pub property: AnimProperty,
    pub omega0: f64,
    pub zeta: f64,
    pub eps_pos: f64,
    pub eps_vel: f64,
    pub target: f64,
}

impl RuntimeSpringSpec {
    #[inline]
    pub fn to_spring_params(&self) -> SpringParams {
        SpringParams {
            omega0: self.omega0,
            zeta: self.zeta,
            eps_pos: self.eps_pos,
            eps_vel: self.eps_vel,
        }
    }

    #[inline]
    pub fn from_spring_params(property: AnimProperty, p: SpringParams, target: f64) -> Self {
        Self {
            property,
            omega0: p.omega0,
            zeta: p.zeta,
            eps_pos: p.eps_pos,
            eps_vel: p.eps_vel,
            target,
        }
    }

    /// Validates all numeric parameters and target finiteness via Ring-0 `SpringParams::validate`.
    pub fn validate(&self) -> Result<(), String> {
        if !self.target.is_finite() {
            return Err(format!("non-finite spring target: {}", self.target));
        }
        self.to_spring_params()
            .validate()
            .map_err(|e| format!("invalid SpringParams: {e:?}"))
    }
}

/// Live per-node spring driver backed by Tier-0 [`SpringStepperQ30`] (exact Q2.30 fixed-point
/// recurrence) + finite `f64` target tracking, strictly gated by `K-P-4` [`MotionProfile`].
#[derive(Debug, Clone, PartialEq)]
pub struct NodeSpringDriver {
    pub node_id: UiNodeId,
    pub property: AnimProperty,
    pub params: SpringParams,
    pub stepper: SpringStepperQ30,
    pub current: f64,
    pub velocity: f64,
    pub target: f64,
    pub settled: bool,
    step_dt: f64,
    effective_zeta: f64,
    coord_scale: f64,
    u_q16: Q16,
    y_q16: Q16,
}

impl NodeSpringDriver {
    fn encode_q16_state(u: f64, v: f64, omega0: f64) -> (f64, Q16, Q16) {
        let y = if omega0 > 0.0 && omega0.is_finite() {
            v / omega0
        } else {
            0.0
        };
        let mag = u.abs().max(y.abs());
        // Keep normalized Q16 state inside canonical [-64, +64] (subset of D_Q = [-128, +128])
        // so high-precision small values (0..1) and large pixel offsets both avoid quantization or overflow.
        let coord_scale = (mag / 64.0).max(1.0 / 64.0);
        let to_q16 = |val: f64| -> Q16 {
            let scaled = (val / coord_scale) * 65536.0;
            let clamped = scaled.round().clamp(i32::MIN as f64, i32::MAX as f64);
            Q16(clamped as i32)
        };
        (coord_scale, to_q16(u), to_q16(y))
    }

    pub fn new(
        node_id: UiNodeId,
        property: AnimProperty,
        params: SpringParams,
        current: f64,
        target: f64,
        dt_s: f64,
        profile: MotionProfile,
    ) -> Result<Self, String> {
        params
            .validate()
            .map_err(|e| format!("invalid spring params: {e:?}"))?;
        if !current.is_finite() || !target.is_finite() || !dt_s.is_finite() || dt_s <= 0.0 {
            return Err(format!(
                "non-finite or non-positive spring inputs (current={current}, target={target}, dt_s={dt_s})"
            ));
        }
        let eff_params = Self::profile_params(params, profile);
        let init_u = current - target;
        let stepper = SpringStepperQ30::from_params(&eff_params, init_u, 0.0, dt_s)
            .map_err(|e| format!("SpringStepperQ30 init failed: {e:?}"))?;
        let (coord_scale, u_q16, y_q16) = Self::encode_q16_state(init_u, 0.0, eff_params.omega0);
        let settled = init_u.abs() <= eff_params.eps_pos;
        Ok(Self {
            node_id,
            property,
            params,
            stepper,
            current: if settled { target } else { current },
            velocity: 0.0,
            target,
            settled,
            step_dt: dt_s,
            effective_zeta: eff_params.zeta,
            coord_scale,
            u_q16,
            y_q16,
        })
    }

    #[inline]
    fn profile_params(params: SpringParams, profile: MotionProfile) -> SpringParams {
        match profile {
            MotionProfile::Reduce => SpringParams {
                zeta: params.zeta.max(1.0),
                ..params
            },
            MotionProfile::Full | MotionProfile::Still => params,
        }
    }

    /// Re-targets the spring while preserving continuous velocity.
    pub fn retarget(
        &mut self,
        params: SpringParams,
        new_target: f64,
        dt_s: f64,
        profile: MotionProfile,
    ) -> Result<(), String> {
        params
            .validate()
            .map_err(|e| format!("invalid spring params: {e:?}"))?;
        if !new_target.is_finite() || !dt_s.is_finite() || dt_s <= 0.0 {
            return Err(format!(
                "invalid retarget args (target={new_target}, dt_s={dt_s})"
            ));
        }
        self.params = params;
        self.target = new_target;
        let eff_params = Self::profile_params(params, profile);
        let u = self.current - self.target;
        self.stepper = SpringStepperQ30::from_params(&eff_params, u, self.velocity, dt_s)
            .map_err(|e| format!("SpringStepperQ30 retarget failed: {e:?}"))?;
        let (coord_scale, u_q16, y_q16) =
            Self::encode_q16_state(u, self.velocity, eff_params.omega0);
        self.step_dt = dt_s;
        self.effective_zeta = eff_params.zeta;
        self.coord_scale = coord_scale;
        self.u_q16 = u_q16;
        self.y_q16 = y_q16;
        self.settled = u.abs() <= eff_params.eps_pos && self.velocity.abs() <= eff_params.eps_vel;
        if self.settled {
            self.current = self.target;
            self.velocity = 0.0;
        }
        Ok(())
    }

    /// Advances this spring deterministically by one step `dt_s` honoring `K-P-4`.
    pub fn advance(&mut self, dt_s: f64, profile: MotionProfile) -> bool {
        if self.settled {
            return false;
        }
        if profile == MotionProfile::Still {
            self.current = self.target;
            self.velocity = 0.0;
            self.u_q16 = Q16(0);
            self.y_q16 = Q16(0);
            self.settled = true;
            return true;
        }
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return false;
        }
        let eff_params = Self::profile_params(self.params, profile);
        if (dt_s - self.step_dt).abs() > 1.0e-9
            || (eff_params.zeta - self.effective_zeta).abs() > 1.0e-9
        {
            let u = self.current - self.target;
            if let Ok(st) = SpringStepperQ30::from_params(&eff_params, u, self.velocity, dt_s) {
                self.stepper = st;
                let (cs, uq, yq) = Self::encode_q16_state(u, self.velocity, eff_params.omega0);
                self.coord_scale = cs;
                self.u_q16 = uq;
                self.y_q16 = yq;
                self.step_dt = dt_s;
                self.effective_zeta = eff_params.zeta;
            }
        }
        let (nu, ny) = self.stepper.step(self.u_q16, self.y_q16);
        self.u_q16 = nu;
        self.y_q16 = ny;
        if nu.0 == 0 && ny.0 == 0 {
            self.current = self.target;
            self.velocity = 0.0;
            self.settled = true;
            return true;
        }
        let u_next = (nu.0 as f64 / 65536.0) * self.coord_scale;
        let v_next = (ny.0 as f64 / 65536.0) * self.coord_scale * eff_params.omega0;
        if u_next.abs() <= eff_params.eps_pos && v_next.abs() <= eff_params.eps_vel {
            self.current = self.target;
            self.velocity = 0.0;
            self.settled = true;
        } else {
            self.current = self.target + u_next;
            self.velocity = v_next;
        }
        true
    }
}

/// Bounded easing transition (`vux_math::EasingCurve`).
#[derive(Debug, Clone, PartialEq)]
pub struct NodeEasingTransition {
    pub node_id: UiNodeId,
    pub property: AnimProperty,
    pub from: f64,
    pub to: f64,
    pub duration_s: f64,
    pub elapsed_s: f64,
    pub easing: EasingCurve,
}

impl NodeEasingTransition {
    pub fn new(
        node_id: UiNodeId,
        property: AnimProperty,
        from: f64,
        to: f64,
        duration_s: f64,
        easing: EasingCurve,
    ) -> Self {
        Self {
            node_id,
            property,
            from: if from.is_finite() { from } else { 0.0 },
            to: if to.is_finite() { to } else { 0.0 },
            duration_s: if duration_s.is_finite() && duration_s > 0.0 {
                duration_s
            } else {
                0.0
            },
            elapsed_s: 0.0,
            easing,
        }
    }

    pub fn is_complete(&self, profile: MotionProfile) -> bool {
        profile == MotionProfile::Still
            || self.duration_s <= 1.0e-12
            || self.elapsed_s >= self.duration_s - 1.0e-12
    }

    pub fn sample_value(&self, profile: MotionProfile) -> f64 {
        if self.is_complete(profile) {
            return self.to;
        }
        let u = (self.elapsed_s / self.duration_s).clamp(0.0, 1.0);
        let eased = sample_easing(self.easing, u).unwrap_or(u);
        self.from + (self.to - self.from) * eased
    }
}

/// Deterministic Tier-1 motion coordinator honoring `K-P-4` [`resolve_motion_profile`].
#[derive(Debug, Clone)]
pub struct MotionController {
    pub app_profile: MotionProfile,
    pub ua_prefers_reduced: bool,
    pub override_profile: Option<MotionProfile>,
    pub springs: Vec<NodeSpringDriver>,
    pub transitions: Vec<NodeEasingTransition>,
}

impl Default for MotionController {
    fn default() -> Self {
        Self::new()
    }
}

impl MotionController {
    pub fn new() -> Self {
        Self {
            app_profile: MotionProfile::Full,
            ua_prefers_reduced: false,
            override_profile: None,
            springs: Vec::new(),
            transitions: Vec::new(),
        }
    }

    #[inline]
    pub const fn effective_profile(&self) -> MotionProfile {
        resolve_motion_profile(
            self.ua_prefers_reduced,
            self.app_profile,
            self.override_profile,
        )
    }

    /// Registers or retargets a [`SpringStepperQ30`]-backed spring driver for `(node_id, prop)`.
    pub fn set_spring_target(
        &mut self,
        node_id: UiNodeId,
        prop: AnimProperty,
        params: SpringParams,
        current: f64,
        target: f64,
        dt_s: f64,
    ) -> Result<(), String> {
        let profile = self.effective_profile();
        if let Some(existing) = self
            .springs
            .iter_mut()
            .find(|s| s.node_id == node_id && s.property == prop)
        {
            existing.retarget(params, target, dt_s, profile)?;
            return Ok(());
        }
        let driver = NodeSpringDriver::new(node_id, prop, params, current, target, dt_s, profile)?;
        self.springs.push(driver);
        Ok(())
    }

    /// Queues a bounded [`EasingCurve`] transition (replacing any existing transition on the same `(node_id, property)`).
    pub fn start_transition(&mut self, tr: NodeEasingTransition) {
        self.transitions
            .retain(|existing| !(existing.node_id == tr.node_id && existing.property == tr.property));
        self.transitions.push(tr);
    }

    /// Attaches persisted [`RuntimeSpringSpec`] entries from `tree.node_spring_specs` (e.g.
    /// bridged from `VUX-DSL` `SpringBinding`s) into active [`NodeSpringDriver`]s.
    pub fn attach_from_tree(&mut self, tree: &UiTree, dt_s: f64) -> usize {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            1.0 / 60.0
        };
        let mut attached = 0usize;
        for (&nid, spec) in &tree.node_spring_specs {
            if spec.validate().is_err() {
                continue;
            }
            let already_matching = self.springs.iter().any(|s| {
                s.node_id == nid
                    && s.property == spec.property
                    && (s.target - spec.target).abs() <= 1.0e-9
            });
            if already_matching {
                continue;
            }
            let cur = current_property_value(tree, nid, spec.property);
            if self
                .set_spring_target(nid, spec.property, spec.to_spring_params(), cur, spec.target, dt)
                .is_ok()
            {
                attached += 1;
            }
        }
        attached
    }

    /// Advances all springs and easing transitions deterministically by `dt_s`, mutating `UiTree`
    /// affine transforms / icon / slide progress and bumping ONLY `tree.affine_version`!
    ///
    /// - Under [`MotionProfile::Still`]: snaps immediately to target in 1 step (`settled == true`, 0 overshoot).
    /// - Under [`MotionProfile::Reduce`]: enforces critical/overdamping (`zeta >= 1.0`) to eliminate overshoot.
    pub fn step(&mut self, tree: &mut UiTree, dt_s: f64) -> usize {
        if !dt_s.is_finite() || dt_s < 0.0 {
            return 0;
        }
        let profile = self.effective_profile();
        let mut updates: Vec<(UiNodeId, AnimProperty, f64)> = Vec::new();

        for driver in &mut self.springs {
            if driver.advance(dt_s, profile) {
                updates.push((driver.node_id, driver.property, driver.current));
            }
        }

        let mut keep_tr = Vec::with_capacity(self.transitions.len());
        for mut tr in self.transitions.drain(..) {
            if profile == MotionProfile::Still {
                tr.elapsed_s = tr.duration_s;
            } else {
                tr.elapsed_s = (tr.elapsed_s + dt_s).min(tr.duration_s);
            }
            let val = tr.sample_value(profile);
            updates.push((tr.node_id, tr.property, val));
            if !tr.is_complete(profile) {
                keep_tr.push(tr);
            }
        }
        self.transitions = keep_tr;

        let mutated = updates.len();
        if mutated > 0 {
            for (nid, prop, val) in updates {
                apply_property_to_tree(tree, nid, prop, val);
            }
            tree.bump_affine_version();
        }
        mutated
    }

    /// Returns `true` if any spring is unsettled or any easing transition is still running.
    #[inline]
    pub fn has_active_motion(&self) -> bool {
        self.springs.iter().any(|s| !s.settled) || !self.transitions.is_empty()
    }

    /// Removes settled springs whose node no longer exists in `tree`.
    pub fn gc_detached(&mut self, tree: &UiTree) {
        self.springs.retain(|s| tree.nodes.contains_key(&s.node_id));
        self.transitions
            .retain(|t| tree.nodes.contains_key(&t.node_id));
    }
}

fn current_property_value(tree: &UiTree, node_id: UiNodeId, prop: AnimProperty) -> f64 {
    match prop {
        AnimProperty::TranslateX => tree
            .node_transforms
            .get(&node_id)
            .map_or(0.0, |t| t.tx as f64),
        AnimProperty::TranslateY => tree
            .node_transforms
            .get(&node_id)
            .map_or(0.0, |t| t.ty as f64),
        AnimProperty::ScaleX => tree
            .node_transforms
            .get(&node_id)
            .map_or(1.0, |t| t.sx as f64),
        AnimProperty::ScaleY => tree
            .node_transforms
            .get(&node_id)
            .map_or(1.0, |t| t.sy as f64),
        AnimProperty::Opacity => tree
            .node_transforms
            .get(&node_id)
            .map_or(1.0, |t| t.opacity as f64),
        AnimProperty::IconProgress => tree
            .nodes
            .get(&node_id)
            .and_then(|n| match &n.kind {
                UiNodeKind::VectorIcon { anim, .. } => Some(anim.progress as f64),
                _ => None,
            })
            .unwrap_or(0.0),
        AnimProperty::SlideProgress => tree
            .nodes
            .get(&node_id)
            .and_then(|n| match &n.kind {
                UiNodeKind::SlideToConfirm { progress, .. } => Some(*progress as f64),
                _ => None,
            })
            .unwrap_or(0.0),
    }
}

fn apply_property_to_tree(tree: &mut UiTree, node_id: UiNodeId, prop: AnimProperty, val: f64) {
    if !val.is_finite() || !tree.nodes.contains_key(&node_id) {
        return;
    }
    match prop {
        AnimProperty::TranslateX => {
            tree.node_transforms.entry(node_id).or_default().tx = val as f32;
        }
        AnimProperty::TranslateY => {
            tree.node_transforms.entry(node_id).or_default().ty = val as f32;
        }
        AnimProperty::ScaleX => {
            tree.node_transforms.entry(node_id).or_default().sx = (val as f32).clamp(0.01, 16.0);
        }
        AnimProperty::ScaleY => {
            tree.node_transforms.entry(node_id).or_default().sy = (val as f32).clamp(0.01, 16.0);
        }
        AnimProperty::Opacity => {
            tree.node_transforms.entry(node_id).or_default().opacity =
                (val as f32).clamp(0.0, 1.0);
        }
        AnimProperty::IconProgress => {
            if let Some(node) = tree.nodes.get_mut(&node_id)
                && let UiNodeKind::VectorIcon { anim, .. } = &mut node.kind
            {
                anim.progress = (val as f32).clamp(0.0, 1.0);
            }
        }
        AnimProperty::SlideProgress => {
            if let Some(node) = tree.nodes.get_mut(&node_id)
                && let UiNodeKind::SlideToConfirm {
                    progress,
                    confirmed,
                    ..
                } = &mut node.kind
                && !*confirmed
            {
                *progress = (val as f32).clamp(0.0, 1.0);
            }
        }
    }
}
