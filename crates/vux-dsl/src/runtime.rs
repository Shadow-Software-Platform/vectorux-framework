//! Real-Time Vector & Construct Entity Runtime (`RuntimeWorld`) (`VUX-SPEC-08` FR-DSL-04..09).
//!
//! Unifies:
//! - Unity / Unreal-style Entity-Component-Transform hierarchy (`spawn`, `destroy`, `Transform3D`,
//!   exact analytical `evaluate_sdf_world`, 3D `raycast`, 2D `hit_test_2d`, BSP-consistent occlusion
//!   checking, closed-form Spring ODE & KeyframeTrack `tick(dt)`).
//! - Live reactive synchronization with canonical `VuxScreenGraph`.
//! - 100% Non-Blocking `EventBus` with 5-tier `Capture -> AtTarget -> Bubble` propagation and
//!   `LegacyBlockingBridge` correlation-ID envelopes.
//! - Global Configurable Viewport Navigation FSM (`GlobalNavigationFsm`) with automatic
//!   `NavigationEnrichment` injection, screen switching, breadcrumbs, and 5-tier scoped context menus.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{
    Aabb3, ContourSeg2D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, Sha256Hasher,
    SpringState, Transform3D, Vec3, abs_f64, sdf_capsule_f64,
    sdf_extruded_rounded_rect_f64, sdf_rounded_box_f64, sdf_sphere_f64, sdf_superquadric_f64,
    sdf_torus_f64, spring_eval_f64, sqrt_f64, wcag_contrast_ratio,
};
use vux_render::{
    KeyframeChannel, LayoutRule, RuntimeTarget, ScreenNode, SpringBinding, SpringPreset,
    VectorFieldSpec, VuxScreenGraph, compute_primitive_aabb,
};

use crate::ast::{
    ActionStmt, DslEvalEnv, DslValue, ScopeLevel,
    evaluate_dsl_expr, norm_zero,
};
use crate::compiler::{CompiledDslBundle, CompiledScreen, EntityBlueprint, compile_dsl, compute_node_rect_2d};
use crate::events::{
    CorrelationId, CorrelationStatus, CorrelationTicket, EventBus, EventEnvelope, EventKind,
    LegacyBlockingBridge, PropagationPhase,
};
use crate::navigation::{
    BreadcrumbItem, GlobalNavigationFsm, NavigationEnrichment, NavigationOutcome,
};
use crate::scope::{ResolvedContextMenuItem, ScopeKey, ScopePath, ScopeStore};

/// Maximum cascade depth for single `pump_all()` drain to prevent infinite event loops.
pub const MAX_PUMP_ITERATIONS: usize = 4_096;

/// Programmatic non-blocking Rust callback attached to an event on a scope or entity.
pub type NativeEventCallback = Box<dyn FnMut(&EventEnvelope, &mut CallbackActions)>;

/// Programmatic host FFI callback invoked by DSL `CallCustom` actions (e.g. `submit(id)`).
pub type HostActionCallback = Box<dyn FnMut(&str, &[DslValue], &mut CallbackActions)>;

/// Non-blocking action buffer populated by native callbacks without holding mutable world borrows.
#[derive(Debug, Default)]
pub struct CallbackActions {
    pub emitted: Vec<(EventKind, BTreeMap<String, DslValue>, Option<CorrelationId>)>,
    pub respond_correlation: Option<(String, bool, BTreeMap<String, DslValue>)>,
    pub delayed_response: Option<(u64, String, bool, BTreeMap<String, DslValue>)>,
    pub navigate: Option<String>,
    pub stop_propagation: bool,
    pub prevent_default: bool,
    pub log: Vec<String>,
}

/// Live Unity/Unreal-grade Entity backed by exact analytical VectorUX equations.
#[derive(Debug, Clone)]
pub struct Entity {
    pub id: u32,
    pub dom_id: String,
    pub kind: String,
    pub classes: Vec<String>,
    pub scope_level: ScopeLevel,
    pub parent: Option<u32>,
    pub children: Vec<u32>,
    pub node: ScreenNode,
    pub visible: bool,
    pub enabled: bool,
    pub hovered: bool,
    pub focused: bool,
    pub active: bool,
    pub attrs: BTreeMap<String, DslValue>,
    pub reactive_provides: Vec<(String, crate::ast::Expr, bool)>,
    pub reactive_props: BTreeMap<String, crate::ast::Expr>,
    pub spring_state: Option<SpringState>,
    pub spring_target: f64,
    pub spring_elapsed_s: f64,
    pub spring_settled: bool,
}

impl Entity {
    /// Evaluates exact analytical 2D bounding rectangle `(x, y, w, h)` from live equations.
    pub fn rect_2d(&self, contour_segs: &[ContourSeg2D]) -> (f64, f64, f64, f64) {
        compute_node_rect_2d(&self.node, contour_segs)
    }

    /// Evaluates exact 3D AABB from live geometry + transform.
    pub fn aabb_3d(&self, contour_segs: &[ContourSeg2D]) -> Aabb3 {
        if let Some(geom) = self.node.geom {
            let b = compute_primitive_aabb(geom, contour_segs);
            let t = Vec3::new(
                self.node.transform.m[0][3],
                self.node.transform.m[1][3],
                self.node.transform.m[2][3],
            );
            let sx = abs_f64(self.node.transform.m[0][0]).max(1.0e-6);
            let sy = abs_f64(self.node.transform.m[1][1]).max(1.0e-6);
            let sz = abs_f64(self.node.transform.m[2][2]).max(1.0e-6);
            let c = (b.min + b.max) * 0.5 + t;
            let he = (b.max - b.min) * 0.5;
            let sh = Vec3::new(he.x * sx, he.y * sy, he.z * sz);
            Aabb3 {
                min: c - sh,
                max: c + sh,
            }
        } else {
            let (x, y, w, h) = self.rect_2d(contour_segs);
            let z = self.node.layout.depth_z();
            Aabb3 {
                min: Vec3::new(x, y, z - 0.5),
                max: Vec3::new(x + w, y + h, z + 0.5),
            }
        }
    }

    /// Evaluates exact closed-form analytical SDF `f(p)` in world coordinates (`<= 0` means inside).
    /// Scales around the primitive's geometric center (matching `aabb_3d` and `compute_node_rect_2d`!).
    pub fn evaluate_sdf_world(&self, p: Vec3, contour_segs: &[ContourSeg2D]) -> f64 {
        let Some(geom) = self.node.geom else {
            let aabb = self.aabb_3d(contour_segs);
            let c = (aabb.min + aabb.max) * 0.5;
            let he = (aabb.max - aabb.min) * 0.5;
            return sdf_rounded_box_f64(p - c, he, 0.0).unwrap_or(1.0e9);
        };
        let tr = Vec3::new(
            self.node.transform.m[0][3],
            self.node.transform.m[1][3],
            self.node.transform.m[2][3],
        );
        let sx = abs_f64(self.node.transform.m[0][0]).max(1.0e-6);
        let sy = abs_f64(self.node.transform.m[1][1]).max(1.0e-6);
        let sz = abs_f64(self.node.transform.m[2][2]).max(1.0e-6);
        let s_min = sx.min(sy).min(sz);

        // Scale in-place around the unscaled primitive center so `aabb_3d` and `evaluate_sdf_world` agree!
        let base_aabb = compute_primitive_aabb(geom, contour_segs);
        let base_c = (base_aabb.min + base_aabb.max) * 0.5;
        let rel = p - tr - base_c;
        let scaled = base_c + Vec3::new(rel.x / sx, rel.y / sy, rel.z / sz);

        match geom {
            PrimitiveGeom::Sphere { center, radius } => {
                sdf_sphere_f64(scaled - center, radius).unwrap_or(1.0e9) * s_min
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => sdf_rounded_box_f64(scaled - center, half_extents, radius).unwrap_or(1.0e9) * s_min,
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => {
                sdf_extruded_rounded_rect_f64(
                    scaled - center,
                    half_extents_xy,
                    corner_radius,
                    half_depth_z,
                    bevel_radius,
                )
                .unwrap_or(1.0e9)
                    * s_min
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                sdf_capsule_f64(scaled, a, b, radius).unwrap_or(1.0e9) * s_min
            }
            PrimitiveGeom::Torus {
                center,
                major_r,
                minor_r,
                ..
            } => sdf_torus_f64(scaled - center, major_r, minor_r).unwrap_or(1.0e9) * s_min,
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                ..
            } => {
                sdf_superquadric_f64(scaled - center, semi_axes, eps1, eps2)
                    .map(|(d, _)| d)
                    .unwrap_or(1.0e9)
                    * s_min
            }
            _ => {
                let aabb = self.aabb_3d(contour_segs);
                let c = (aabb.min + aabb.max) * 0.5;
                let he = (aabb.max - aabb.min) * 0.5;
                sdf_rounded_box_f64(p - c, he, 0.0).unwrap_or(1.0e9)
            }
        }
    }

    /// Exact center point of this entity in 3D world space.
    pub fn center_3d(&self, contour_segs: &[ContourSeg2D]) -> Vec3 {
        let b = self.aabb_3d(contour_segs);
        (b.min + b.max) * 0.5
    }
}

/// Complete real-time VectorUX runtime world.
pub struct RuntimeWorld {
    pub bundle: CompiledDslBundle,
    pub active_screen_id: String,
    pub entities: BTreeMap<u32, Entity>,
    pub entity_order: Vec<u32>,
    pub dom_index: BTreeMap<String, u32>,
    pub next_entity_id: u32,
    pub scopes: ScopeStore,
    pub nav: GlobalNavigationFsm,
    pub events: EventBus,
    pub blocking_bridge: LegacyBlockingBridge,
    pub active_target: RuntimeTarget,
    pub last_context_menu: Vec<ResolvedContextMenuItem>,
    pub last_context_menu_target: Option<u32>,
    pub active_context_menu_pos: Option<(f64, f64)>,
    pub custom_logs: Vec<String>,
    native_listeners: Vec<(ScopeKey, String, bool, NativeEventCallback)>,
    host_actions: BTreeMap<String, HostActionCallback>,
    pump_depth: u8,
    nav_depth: u8,
    leaving_viewport: Option<String>,
    viewport_injected_route_keys: BTreeMap<String, Vec<String>>,
}

impl RuntimeWorld {
    /// Compiles `.vuxdsl` source directly into a live interactive `RuntimeWorld`.
    pub fn from_dsl(source: &str) -> Self {
        let bundle = compile_dsl(source);
        Self::from_bundle(bundle)
    }

    /// Constructs a live `RuntimeWorld` from an already-compiled `CompiledDslBundle`.
    pub fn from_bundle(bundle: CompiledDslBundle) -> Self {
        let primary_id = bundle
            .primary_screen_id
            .clone()
            .unwrap_or_else(|| String::from("main"));
        let default_title = bundle
            .screens
            .get(&primary_id)
            .map(|s| s.title.clone())
            .unwrap_or_else(|| primary_id.clone());
        let active_target = bundle
            .screens
            .get(&primary_id)
            .map(|s| s.default_target)
            .unwrap_or(RuntimeTarget::AppUi);

        let base_env = DslEvalEnv {
            tokens: bundle.tokens.clone(),
            vars: BTreeMap::new(),
        };
        let nav = if let Some(nav_decl) = bundle.navigations.first() {
            GlobalNavigationFsm::from_decl(nav_decl, &base_env, &primary_id)
        } else {
            GlobalNavigationFsm::single_screen(&primary_id, default_title)
        };

        let mut world = Self {
            bundle,
            active_screen_id: nav.pointer.screen_id.clone(),
            entities: BTreeMap::new(),
            entity_order: Vec::new(),
            dom_index: BTreeMap::new(),
            next_entity_id: 1,
            scopes: ScopeStore::new(),
            nav,
            events: EventBus::new(),
            blocking_bridge: LegacyBlockingBridge::new(),
            active_target,
            last_context_menu: Vec::new(),
            last_context_menu_target: None,
            active_context_menu_pos: None,
            custom_logs: Vec::new(),
            native_listeners: Vec::new(),
            host_actions: BTreeMap::new(),
            pump_depth: 0,
            nav_depth: 0,
            leaving_viewport: None,
            viewport_injected_route_keys: BTreeMap::new(),
        };

        world.install_declared_contexts();
        let initial_screen = world.nav.pointer.screen_id.clone();
        world.load_screen(&initial_screen);
        world.sync_viewport_scope();
        world.recompute_reactive_bindings();

        // Emit non-blocking RuntimeBoot event enriched with initial navigation state
        let boot_path = world.scope_path_for_viewport();
        let nav_enr = world.current_nav_enrichment(&boot_path);
        world.events.publish(
            EventKind::RuntimeBoot,
            None,
            None,
            boot_path,
            BTreeMap::new(),
            nav_enr,
            None,
            None,
        );
        world.pump_all();
        world
    }

    fn install_declared_contexts(&mut self) {
        // Default runtime-scope metadata & actions
        self.scopes.set_value(
            ScopeKey::runtime(),
            "engine",
            DslValue::Text(String::from("VectorUX")),
        );
        self.scopes.set_value(
            ScopeKey::runtime(),
            "conformance",
            DslValue::Text(String::from("CertifiedFullVector")),
        );

        let env = DslEvalEnv {
            tokens: self.bundle.tokens.clone(),
            vars: BTreeMap::new(),
        };
        let contexts = self.bundle.contexts.clone();
        for ctx in &contexts {
            let key = match ctx.scope {
                ScopeLevel::Runtime => ScopeKey::runtime(),
                ScopeLevel::Application => ScopeKey::application(),
                other => ScopeKey::new(other, ctx.target.clone().unwrap_or_else(|| String::from("*"))),
            };
            for pr in &ctx.provides {
                if let Ok(v) = evaluate_dsl_expr(&pr.value, &env) {
                    self.scopes.set_value(key.clone(), pr.key.clone(), v);
                }
            }
            for ev in &ctx.events {
                self.scopes.add_event_handler(key.clone(), ev.clone());
            }
            for item in &ctx.context_menu {
                self.scopes.add_menu_item(key.clone(), item.clone());
            }
        }

        // Register every viewport's provides & context_menu on its ScopeKey::viewport(id)
        let vps: Vec<_> = self.nav.viewports.values().cloned().collect();
        for vp in vps {
            let key = ScopeKey::viewport(&vp.id);
            for (k, v) in &vp.provides {
                self.scopes.set_value(key.clone(), k.clone(), v.clone());
            }
            for item in &vp.context_menu {
                self.scopes.add_menu_item(key.clone(), item.clone());
            }
        }
    }

    pub fn sync_viewport_scope(&mut self) {
        let vp_id = self.nav.pointer.viewport_id.clone();
        let vp_key = ScopeKey::viewport(&vp_id);
        // Remove stale route/query param keys injected on a previous visit to this viewport
        // and restore any declared viewport/screen defaults that were temporarily shadowed!
        if let Some(prev_keys) = self.viewport_injected_route_keys.remove(&vp_id)
            && !prev_keys.is_empty()
        {
            let b = self.scopes.ensure_scope(vp_key.clone());
            for old_k in &prev_keys {
                b.values.remove(old_k);
            }
            let base_env = DslEvalEnv {
                tokens: self.bundle.tokens.clone(),
                vars: BTreeMap::new(),
            };
            let contexts = self.bundle.contexts.clone();
            for ctx in &contexts {
                if ctx.scope == ScopeLevel::Viewport
                    && ctx.target.as_deref().unwrap_or("*") == vp_id.as_str()
                {
                    for pr in &ctx.provides {
                        if prev_keys.iter().any(|ok| ok == &pr.key)
                            && let Ok(v) = evaluate_dsl_expr(&pr.value, &base_env)
                        {
                            self.scopes.set_value(vp_key.clone(), pr.key.clone(), v);
                        }
                    }
                }
            }
            if let Some(vp_cfg) = self.nav.viewports.get(&vp_id).cloned() {
                for (k, v) in &vp_cfg.provides {
                    if prev_keys.iter().any(|ok| ok == k) {
                        self.scopes.set_value(vp_key.clone(), k.clone(), v.clone());
                    }
                }
            }
            if let Some(compiled) = self.bundle.screens.get(&self.active_screen_id).cloned() {
                for (k, v) in &compiled.screen_provides {
                    if prev_keys.iter().any(|ok| ok == k) {
                        self.scopes.set_value(vp_key.clone(), k.clone(), v.clone());
                    }
                }
            }
        }
        self.scopes.set_value(
            vp_key.clone(),
            "viewport.id",
            DslValue::Text(vp_id.clone()),
        );
        self.scopes.set_value(
            vp_key.clone(),
            "viewport.route",
            DslValue::Text(self.nav.pointer.active_route.clone()),
        );
        let mut injected = Vec::new();
        for (k, v) in &self.nav.pointer.route_params {
            let rk = format!("route.{}", k);
            self.scopes
                .set_value(vp_key.clone(), rk.clone(), DslValue::Text(v.clone()));
            self.scopes
                .set_value(vp_key.clone(), k.clone(), DslValue::Text(v.clone()));
            injected.push(rk);
            injected.push(k.clone());
        }
        if !injected.is_empty() {
            self.viewport_injected_route_keys.insert(vp_id, injected);
        }
    }

    /// Synchronizes viewport-scoped handlers, context menus, and screen provides for `screen_id`
    /// onto the active viewport key (used both on screen load and same-screen viewport transitions!).
    fn sync_screen_viewport_bindings(&mut self, screen_id: &str) {
        let Some(compiled) = self.bundle.screens.get(screen_id).cloned() else {
            return;
        };
        let vp_id = self.nav.pointer.viewport_id.clone();
        let vp_key = ScopeKey::viewport(&vp_id);
        self.scopes.clear_handlers_and_menus(&vp_key);
        let ctx_vp: Vec<_> = self
            .bundle
            .contexts
            .iter()
            .filter(|c| {
                c.scope == ScopeLevel::Viewport
                    && c.target.as_deref().unwrap_or("*") == vp_id.as_str()
            })
            .cloned()
            .collect();
        for ctx in &ctx_vp {
            for ev in &ctx.events {
                self.scopes.add_event_handler(vp_key.clone(), ev.clone());
            }
            for item in &ctx.context_menu {
                self.scopes.add_menu_item(vp_key.clone(), item.clone());
            }
        }
        if let Some(vp_cfg) = self.nav.viewports.get(&vp_id).cloned() {
            for item in &vp_cfg.context_menu {
                self.scopes.add_menu_item(vp_key.clone(), item.clone());
            }
        }
        for (k, v) in &compiled.screen_provides {
            self.scopes.set_value(vp_key.clone(), k.clone(), v.clone());
        }
        for ev in &compiled.screen_events {
            self.scopes.add_event_handler(vp_key.clone(), ev.clone());
        }
        for item in &compiled.screen_context_menu {
            self.scopes.add_menu_item(vp_key.clone(), item.clone());
        }
    }

    /// Loads entities, scopes, handlers, and context menus for `screen_id`.
    pub fn load_screen(&mut self, screen_id: &str) {
        let Some(compiled) = self.bundle.screens.get(screen_id).cloned() else {
            return;
        };
        self.active_screen_id = compiled.id.clone();
        self.active_target = compiled.default_target;
        self.entities.clear();
        self.entity_order.clear();
        self.dom_index.clear();
        self.next_entity_id = 1;
        // Clear old screen's Element/Group scopes so revisiting a screen never duplicates handlers/menus,
        // then restore declared targeted `context group <id>` / `context element <id>` bindings cleanly!
        self.scopes.clear_entity_scopes();
        let base_env = DslEvalEnv {
            tokens: self.bundle.tokens.clone(),
            vars: BTreeMap::new(),
        };
        let declared_entity_ctxs: Vec<_> = self
            .bundle
            .contexts
            .iter()
            .filter(|c| {
                matches!(c.scope, ScopeLevel::Group | ScopeLevel::Element)
                    && c.target.as_deref().unwrap_or("*") != "*"
            })
            .cloned()
            .collect();
        for ctx in &declared_entity_ctxs {
            if let Some(ref target_id) = ctx.target {
                let key = ScopeKey::new(ctx.scope, target_id);
                for pr in &ctx.provides {
                    if let Ok(v) = evaluate_dsl_expr(&pr.value, &base_env) {
                        self.scopes.set_value(key.clone(), pr.key.clone(), v);
                    }
                }
                for ev in &ctx.events {
                    self.scopes.add_event_handler(key.clone(), ev.clone());
                }
                for item in &ctx.context_menu {
                    self.scopes.add_menu_item(key.clone(), item.clone());
                }
            }
        }
        self.sync_screen_viewport_bindings(screen_id);

        let bp_map: BTreeMap<u32, EntityBlueprint> = compiled
            .entities
            .into_iter()
            .map(|bp| (bp.node_id, bp))
            .collect();

        for node in &compiled.graph.nodes {
            let bp = bp_map.get(&node.id);
            let dom_id = bp
                .map(|b| b.dom_id.clone())
                .unwrap_or_else(|| node.name.clone());
            let scope_level = bp.map(|b| b.scope_level).unwrap_or(ScopeLevel::Element);
            let spring_state = node.spring.map(|s| s.initial);
            let ent = Entity {
                id: node.id,
                dom_id: dom_id.clone(),
                kind: bp
                    .map(|b| b.kind.clone())
                    .unwrap_or_else(|| String::from("rect")),
                classes: bp.map(|b| b.classes.clone()).unwrap_or_default(),
                scope_level,
                parent: node.parent,
                children: Vec::new(),
                node: node.clone(),
                visible: bp.map(|b| b.visible).unwrap_or(true),
                enabled: bp.map(|b| b.enabled).unwrap_or(true),
                hovered: false,
                focused: false,
                active: false,
                attrs: bp.map(|b| b.attrs.clone()).unwrap_or_default(),
                reactive_provides: bp.map(|b| b.reactive_provides.clone()).unwrap_or_default(),
                reactive_props: bp.map(|b| b.reactive_props.clone()).unwrap_or_default(),
                spring_state,
                spring_target: 0.0,
                spring_elapsed_s: 0.0,
                spring_settled: true,
            };
            self.next_entity_id = self.next_entity_id.max(node.id.saturating_add(1));
            self.dom_index.insert(dom_id.clone(), node.id);
            self.entity_order.push(node.id);
            self.entities.insert(node.id, ent);

            // Bind entity's scoped provides, event handlers, and context menus
            let sk = ScopeKey::new(scope_level, &dom_id);
            self.scopes
                .set_value(sk.clone(), "self.id", DslValue::Text(dom_id.clone()));
            if let Some(b) = bp {
                for (k, v) in &b.provides {
                    self.scopes.set_value(sk.clone(), k.clone(), v.clone());
                }
                for ev in &b.events {
                    self.scopes.add_event_handler(sk.clone(), ev.clone());
                }
                for item in &b.context_menu {
                    self.scopes.add_menu_item(sk.clone(), item.clone());
                }
            }
        }

        // Populate parent -> children lists deterministically
        let links: Vec<(u32, u32)> = self
            .entity_order
            .iter()
            .filter_map(|&cid| self.entities.get(&cid).and_then(|e| e.parent.map(|p| (p, cid))))
            .collect();
        for (pid, cid) in links {
            if let Some(parent) = self.entities.get_mut(&pid) {
                parent.children.push(cid);
            }
        }
    }

    pub fn active_compiled_screen(&self) -> Option<&CompiledScreen> {
        self.bundle.screens.get(&self.active_screen_id)
    }

    pub fn contour_segs(&self) -> &[ContourSeg2D] {
        self.active_compiled_screen()
            .map(|s| s.graph.contour_segs.as_slice())
            .unwrap_or(&[])
    }

    /// Exports the live mutated world back into a validated canonical `VuxScreenGraph`!
    pub fn to_screen_graph(&self) -> VuxScreenGraph {
        let mut graph = self
            .active_compiled_screen()
            .map(|s| s.graph.clone())
            .unwrap_or_else(|| VuxScreenGraph {
                schema_version: vux_render::SCREEN_SOR_SCHEMA_VERSION,
                id: self.active_screen_id.clone(),
                title: self.active_screen_id.clone(),
                mode_hint: vux_render::BuilderMode::Engineer,
                camera: vux_math::Camera3D {
                    eye: Vec3::new(0.0, 0.0, 36.0),
                    target: Vec3::ZERO,
                    up: Vec3::Y,
                    fov_y_rad: 42.0 * (vux_math::PI / 180.0),
                    z_near: 0.1,
                    z_far: 500.0,
                    zoom: 1.0,
                    orthographic: true,
                },
                background: OklchColor::new(0.14, 0.02, 4.45, 1.0),
                design_viewport: vux_math::Viewport {
                    width: 1280,
                    height: 720,
                    dpi_scale: 1.0,
                    bit_depth: 8,
                },
                nodes: Vec::new(),
                gradient_stops: Vec::new(),
                contour_segs: Vec::new(),
                snap_blocks: Vec::new(),
                state_machine: vux_render::StateMachineSpec::default(),
                keyframes: Vec::new(),
                conformance_tier: vux_math::ConformanceTier::Certified,
                bsp_occlusion_bound: None,
            });

        graph.nodes = self
            .entity_order
            .iter()
            .filter_map(|id| self.entities.get(id))
            .filter(|e| e.visible)
            .map(|e| e.node.clone())
            .collect();
        graph
    }

    // ========================================================================
    // Unity / Unreal Entity Lifecycle & Exact Analytical Spatial Queries
    // ========================================================================

    /// Dynamically spawns a new vector entity into the live runtime (`FR-DSL-04`).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_entity(
        &mut self,
        dom_id: impl Into<String>,
        kind: impl Into<String>,
        parent: Option<u32>,
        geom: PrimitiveGeom,
        fill: OklchColor,
        text: Option<String>,
        scope_level: ScopeLevel,
    ) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id = self.next_entity_id.saturating_add(1);
        let dom = dom_id.into();
        let kind_s = kind.into();
        let aabb = compute_primitive_aabb(geom, self.contour_segs());
        let w = (aabb.max.x - aabb.min.x).max(1.0);
        let h = (aabb.max.y - aabb.min.y).max(1.0);
        let z = (aabb.min.z + aabb.max.z) * 0.5;
        let text_spec = text.map(|content| vux_render::ScreenTextSpec {
            content,
            style: vux_font::FontStyle {
                mode: vux_font::FontMode::Mode2MultiMasterClosed,
                direction: vux_font::TextDirection::Ltr,
                size_em: 13.0,
                weight: 400,
                slant_rad: 0.0,
                extrude_depth: 0.0,
                tracking: 0.0,
            },
            color: if fill.l >= 0.55 {
                OklchColor::new(0.12, 0.015, fill.h, 1.0)
            } else {
                OklchColor::new(0.97, 0.01, fill.h, 1.0)
            },
            offset: Vec3::new(0.0, 0.0, 0.1),
        });
        let node = ScreenNode {
            id,
            name: dom.clone(),
            role: String::from("region"),
            aria_label: dom.clone(),
            focusable: kind_s == "button" || kind_s == "input",
            tab_index: None,
            parent,
            layout: LayoutRule::Fixed {
                x: aabb.min.x,
                y: aabb.min.y,
                w,
                h,
                depth_z: z,
            },
            geom: Some(geom),
            material: MaterialStyle {
                fill: PaintStyle::Solid(fill),
                stroke: PaintStyle::Solid(OklchColor::new(0.45, 0.03, fill.h, 1.0)),
                stroke_width: 1.0,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: fill.a >= 0.999,
                zero_thickness_cull: false,
            },
            transform: Transform3D::IDENTITY,
            text: text_spec,
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: Some(format!("{}:{}", self.active_screen_id, dom)),
            fractional_order: vux_render::fractional_index_for_ordinal(self.entity_order.len()),
        };
        let mut attrs = BTreeMap::new();
        attrs.insert(String::from("x"), DslValue::Number(norm_zero(aabb.min.x)));
        attrs.insert(String::from("y"), DslValue::Number(norm_zero(aabb.min.y)));
        attrs.insert(String::from("w"), DslValue::Number(norm_zero(w)));
        attrs.insert(String::from("h"), DslValue::Number(norm_zero(h)));
        let ent = Entity {
            id,
            dom_id: dom.clone(),
            kind: kind_s,
            classes: Vec::new(),
            scope_level,
            parent,
            children: Vec::new(),
            node,
            visible: true,
            enabled: true,
            hovered: false,
            focused: false,
            active: false,
            attrs,
            reactive_provides: Vec::new(),
            reactive_props: BTreeMap::new(),
            spring_state: None,
            spring_target: 0.0,
            spring_elapsed_s: 0.0,
            spring_settled: true,
        };
        if let Some(pid) = parent
            && let Some(p) = self.entities.get_mut(&pid) {
                p.children.push(id);
            }
        self.dom_index.insert(dom.clone(), id);
        self.entity_order.push(id);
        self.entities.insert(id, ent);
        let sk = ScopeKey::new(scope_level, &dom);
        self.scopes
            .set_value(sk, "self.id", DslValue::Text(dom.clone()));

        let path = self.scope_path_for_entity(id);
        let enr = self.current_nav_enrichment(&path);
        self.events.publish(
            EventKind::ConstructCreated,
            Some(id),
            Some(dom),
            path,
            BTreeMap::new(),
            enr,
            None,
            None,
        );
        id
    }

    /// Destroys an entity and its descendant subtree cleanly (zero dangling links/scopes).
    pub fn destroy_entity(&mut self, id: u32) -> bool {
        let Some(ent) = self.entities.get(&id).cloned() else {
            return false;
        };
        let children = ent.children.clone();
        for ch in children {
            self.destroy_entity(ch);
        }
        if let Some(pid) = ent.parent
            && let Some(p) = self.entities.get_mut(&pid) {
                p.children.retain(|&c| c != id);
            }
        let path = self.scope_path_for_entity(id);
        let enr = self.current_nav_enrichment(&path);
        self.entities.remove(&id);
        self.entity_order.retain(|&eid| eid != id);
        self.dom_index.remove(&ent.dom_id);
        self.scopes
            .remove_scope(&ScopeKey::new(ent.scope_level, &ent.dom_id));
        self.events.publish(
            EventKind::ConstructDestroyed,
            Some(id),
            Some(ent.dom_id),
            path,
            BTreeMap::new(),
            enr,
            None,
            None,
        );
        true
    }

    pub fn entity_by_id(&self, id: u32) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn entity_by_id_mut(&mut self, id: u32) -> Option<&mut Entity> {
        self.entities.get_mut(&id)
    }

    pub fn entity_by_dom_id(&self, dom_id: &str) -> Option<&Entity> {
        let clean = dom_id.strip_prefix('#').unwrap_or(dom_id);
        let id = *self.dom_index.get(clean)?;
        self.entities.get(&id)
    }

    /// Exact analytical 2D hit-test returning the topmost (highest Z, then latest paint order)
    /// visible entity containing `(x, y)`.
    pub fn hit_test_2d(&self, x: f64, y: f64) -> Option<u32> {
        let segs = self.contour_segs();
        let mut best: Option<(u32, f64, usize)> = None;
        for (order_idx, &eid) in self.entity_order.iter().enumerate() {
            let Some(ent) = self.entities.get(&eid) else {
                continue;
            };
            if !ent.visible {
                continue;
            }
            let aabb = ent.aabb_3d(segs);
            if x >= aabb.min.x && x <= aabb.max.x && y >= aabb.min.y && y <= aabb.max.y {
                // Verify exact analytical SDF at the entity's Z midpoint!
                let z_mid = (aabb.min.z + aabb.max.z) * 0.5;
                let d = ent.evaluate_sdf_world(Vec3::new(x, y, z_mid), segs);
                if d <= 0.5 {
                    let front_z = aabb.max.z;
                    let better = match best {
                        None => true,
                        Some((_, bz, bo)) => {
                            front_z > bz + 1.0e-9
                                || (abs_f64(front_z - bz) <= 1.0e-9 && order_idx > bo)
                        }
                    };
                    if better {
                        best = Some((eid, front_z, order_idx));
                    }
                }
            }
        }
        best.map(|(id, _, _)| id)
    }

    /// Exact analytical 3D sphere-tracing raycast returning `(entity_id, hit_t, hit_point)`.
    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f64) -> Option<(u32, f64, Vec3)> {
        let len = sqrt_f64(dir.x * dir.x + dir.y * dir.y + dir.z * dir.z);
        if len <= 1.0e-12 || !max_dist.is_finite() || max_dist <= 0.0 {
            return None;
        }
        let d_norm = Vec3::new(dir.x / len, dir.y / len, dir.z / len);
        let segs = self.contour_segs();
        let mut best_hit: Option<(u32, f64, Vec3)> = None;

        for &eid in &self.entity_order {
            let Some(ent) = self.entities.get(&eid) else {
                continue;
            };
            if !ent.visible || ent.node.geom.is_none() {
                continue;
            }
            let mut t = 0.0;
            for _ in 0..64 {
                let p = origin + d_norm * t;
                let dist = ent.evaluate_sdf_world(p, segs);
                if dist <= 1.0e-3 {
                    let better = match best_hit {
                        None => true,
                        Some((_, bt, _)) => t < bt,
                    };
                    if better {
                        best_hit = Some((eid, norm_zero(t), p));
                    }
                    break;
                }
                t += dist.max(0.01);
                if t > max_dist {
                    break;
                }
            }
        }
        best_hit
    }

    /// Determines analytically whether an entity's center is occluded by another opaque non-descendant entity
    /// with strictly higher front Z (`front_z > target.max_z`, or equal Z painted later).
    pub fn find_occluder(&self, target_id: u32) -> Option<u32> {
        let target = self.entities.get(&target_id)?;
        if !target.visible {
            return None;
        }
        let segs = self.contour_segs();
        let t_aabb = target.aabb_3d(segs);
        let cx = (t_aabb.min.x + t_aabb.max.x) * 0.5;
        let cy = (t_aabb.min.y + t_aabb.max.y) * 0.5;
        let t_order = self
            .entity_order
            .iter()
            .position(|&id| id == target_id)
            .unwrap_or(0);

        for (idx, &eid) in self.entity_order.iter().enumerate() {
            if eid == target_id || self.is_descendant(eid, target_id) {
                continue;
            }
            let Some(other) = self.entities.get(&eid) else {
                continue;
            };
            if !other.visible || !other.node.material.opaque {
                continue;
            }
            let o_aabb = other.aabb_3d(segs);
            let covers_xy = cx >= o_aabb.min.x
                && cx <= o_aabb.max.x
                && cy >= o_aabb.min.y
                && cy <= o_aabb.max.y;
            if !covers_xy {
                continue;
            }
            let in_front = o_aabb.max.z > t_aabb.max.z + 1.0e-6
                || (abs_f64(o_aabb.max.z - t_aabb.max.z) <= 1.0e-6 && idx > t_order);
            if in_front {
                let z_mid = (o_aabb.min.z + o_aabb.max.z) * 0.5;
                if other.evaluate_sdf_world(Vec3::new(cx, cy, z_mid), segs) <= 0.5 {
                    return Some(eid);
                }
            }
        }
        None
    }

    pub fn is_descendant(&self, candidate_id: u32, ancestor_id: u32) -> bool {
        let mut cur = self.entities.get(&candidate_id).and_then(|e| e.parent);
        let mut hops = 0usize;
        while let Some(pid) = cur {
            if pid == ancestor_id {
                return true;
            }
            hops += 1;
            if hops > self.entities.len() {
                break;
            }
            cur = self.entities.get(&pid).and_then(|e| e.parent);
        }
        false
    }

    /// Computes live WCAG 2.1 contrast ratio of an entity's text against its effective background.
    pub fn entity_wcag_contrast(&self, id: u32) -> Option<f64> {
        let ent = self.entities.get(&id)?;
        let txt = ent.node.text.as_ref()?;
        let bg = match ent.node.material.fill {
            PaintStyle::Solid(c) if c.a >= 0.5 => c,
            _ => {
                // Walk ancestors to find opaque fill, else screen background
                let mut cur = ent.parent;
                let mut found = None;
                while let Some(pid) = cur {
                    if let Some(p) = self.entities.get(&pid) {
                        if let PaintStyle::Solid(c) = p.node.material.fill
                            && c.a >= 0.5 {
                                found = Some(c);
                                break;
                            }
                        cur = p.parent;
                    } else {
                        break;
                    }
                }
                found.unwrap_or_else(|| {
                    self.active_compiled_screen()
                        .map(|s| s.graph.background)
                        .unwrap_or(OklchColor::new(0.14, 0.02, 4.45, 1.0))
                })
            }
        };
        wcag_contrast_ratio(txt.color, bg).ok()
    }

    // ========================================================================
    // 5-Tier Hierarchical Scope Path & Context Menu Resolution
    // ========================================================================

    /// Builds exact 5-tier `ScopePath` `[Runtime, Application, Viewport, Group*, Element?]`.
    pub fn scope_path_for_viewport(&self) -> ScopePath {
        ScopePath::new(vec![
            ScopeKey::runtime(),
            ScopeKey::application(),
            ScopeKey::viewport(&self.nav.pointer.viewport_id),
        ])
    }

    pub fn scope_path_for_entity(&self, entity_id: u32) -> ScopePath {
        let mut chain = vec![
            ScopeKey::runtime(),
            ScopeKey::application(),
            ScopeKey::viewport(&self.nav.pointer.viewport_id),
        ];
        let mut lineage = Vec::new();
        let mut cur = Some(entity_id);
        let mut guard = 0usize;
        while let Some(eid) = cur {
            if guard > self.entities.len() {
                break;
            }
            guard += 1;
            if let Some(ent) = self.entities.get(&eid) {
                lineage.push(ScopeKey::new(ent.scope_level, &ent.dom_id));
                cur = ent.parent;
            } else {
                break;
            }
        }
        lineage.reverse();
        chain.extend(lineage);
        ScopePath::new(chain)
    }

    /// Resolves a contextual value walking innermost -> outermost along the entity's 5-tier scope chain.
    pub fn resolve_scope_value(&self, entity_id: Option<u32>, key: &str) -> Option<DslValue> {
        let path = entity_id
            .map(|id| self.scope_path_for_entity(id))
            .unwrap_or_else(|| self.scope_path_for_viewport());
        let nav_enr = self.current_nav_enrichment(&path);
        let nav_vars = nav_enr.to_scope_vars();
        if let Some(v) = self.scopes.resolve_value(&path, key) {
            return Some(v.clone());
        }
        nav_vars.get(key).cloned().or_else(|| self.bundle.tokens.get(key).cloned())
    }

    /// Produces the live `NavigationEnrichment` snapshot for a given scope path.
    pub fn current_nav_enrichment(&self, scope_path: &ScopePath) -> NavigationEnrichment {
        let env = self
            .scopes
            .build_eval_env(scope_path, &self.bundle.tokens, &BTreeMap::new());
        self.nav.produce_enrichment(&env, scope_path)
    }

    /// Resolves the complete right-click contextual menu at `entity_id` (or active viewport if `None`),
    /// merging `Element -> Group* -> Viewport -> Application -> Runtime` items filtered by guards!
    pub fn resolve_context_menu(&mut self, entity_id: Option<u32>) -> Vec<ResolvedContextMenuItem> {
        let path = entity_id
            .map(|id| self.scope_path_for_entity(id))
            .unwrap_or_else(|| self.scope_path_for_viewport());
        let nav_enr = self.current_nav_enrichment(&path);
        let nav_vars = nav_enr.to_scope_vars();
        let items = self
            .scopes
            .resolve_context_menu(&path, &self.bundle.tokens, &nav_vars);
        self.last_context_menu = items.clone();
        self.last_context_menu_target = entity_id;

        let mut payload = BTreeMap::new();
        payload.insert(String::from("item_count"), DslValue::Number(items.len() as f64));
        self.events.publish(
            EventKind::ContextMenuResolved,
            entity_id,
            entity_id.and_then(|id| self.entities.get(&id).map(|e| e.dom_id.clone())),
            path,
            payload,
            nav_enr,
            None,
            None,
        );
        items
    }

    /// Triggers a resolved contextual menu item by label or ID!
    pub fn execute_context_menu_item(&mut self, label_or_id: &str) -> bool {
        let found = self
            .last_context_menu
            .iter()
            .find(|item| item.label == label_or_id || item.id == label_or_id)
            .cloned();
        let Some(item) = found else {
            return false;
        };
        if let Some(action) = item.action {
            let target_eid = self
                .last_context_menu_target
                .filter(|id| self.entities.contains_key(id));
            let path = target_eid
                .map(|id| self.scope_path_for_entity(id))
                .unwrap_or_else(|| self.scope_path_for_viewport());
            let nav_enr = self.current_nav_enrichment(&path);
            let env = self
                .scopes
                .build_eval_env(&path, &self.bundle.tokens, &nav_enr.to_scope_vars());
            self.execute_action_stmt(&action, target_eid, &path, &env, None, None);
            self.pump_all();
        }
        true
    }

    // ========================================================================
    // Non-Blocking Event Dispatch, Native Listeners & Legacy Correlation Bridge
    // ========================================================================

    /// Attaches a programmatic non-blocking Rust listener to any of the 5 runtime scopes (AtTarget/Bubble)!
    pub fn on_scope_event(
        &mut self,
        scope: ScopeKey,
        event_name: impl Into<String>,
        callback: NativeEventCallback,
    ) {
        self.native_listeners
            .push((scope, event_name.into(), false, callback));
    }

    /// Attaches a real Capture-phase programmatic Rust listener executing BEFORE AtTarget & Bubble!
    pub fn on_scope_event_capture(
        &mut self,
        scope: ScopeKey,
        event_name: impl Into<String>,
        callback: NativeEventCallback,
    ) {
        self.native_listeners
            .push((scope, event_name.into(), true, callback));
    }

    /// Registers a real host Rust/FFI action callback invoked by DSL `CallCustom` actions.
    pub fn register_action(
        &mut self,
        action_name: impl Into<String>,
        callback: HostActionCallback,
    ) {
        self.host_actions.insert(action_name.into(), callback);
    }

    /// Mutates application reactive state and immediately recomputes all bound reactive entity properties!
    pub fn set_state(&mut self, name: impl Into<String>, value: DslValue) {
        self.scopes
            .set_value(ScopeKey::application(), name.into(), value);
        self.recompute_reactive_bindings();
    }

    /// Re-evaluates all retained reactive `provide` & property expressions (`$var`, `"{$var}"`)
    /// against live scope state in parent-before-child order so component props propagate live!
    pub fn recompute_reactive_bindings(&mut self) {
        let ids: Vec<u32> = self.entity_order.clone();
        for id in ids {
            let (parent_id, scope_level, dom_id, r_provides, r_props) = match self.entities.get(&id) {
                Some(e) if !e.reactive_provides.is_empty() || !e.reactive_props.is_empty() => (
                    e.parent,
                    e.scope_level,
                    e.dom_id.clone(),
                    e.reactive_provides.clone(),
                    e.reactive_props.clone(),
                ),
                _ => continue,
            };
            if !r_provides.is_empty() {
                let parent_path = match parent_id {
                    Some(pid) => self.scope_path_for_entity(pid),
                    None => self.scope_path_for_viewport(),
                };
                let p_nav_enr = self.current_nav_enrichment(&parent_path);
                let p_env = self.scopes.build_eval_env(
                    &parent_path,
                    &self.bundle.tokens,
                    &p_nav_enr.to_scope_vars(),
                );
                let sk = ScopeKey::new(scope_level, &dom_id);
                // Seed `pass_env` with parent env, plus tier wildcard `ScopeKey(scope_level, "*")`
                // when entering a new `ScopeLevel` tier (matching `ScopeStore::build_eval_env`),
                // plus static non-reactive keys on `sk` (never stale previous-pass reactive values!).
                let mut pass_env = p_env.clone();
                if parent_path.chain.last().map(|k| k.level) != Some(scope_level)
                    && let Some(wb) = self.scopes.get_binding(&ScopeKey::new(scope_level, "*"))
                {
                    for (wk, wv) in &wb.values {
                        pass_env.vars.insert(wk.clone(), wv.clone());
                    }
                }
                let live_sk_vals: BTreeMap<String, DslValue> = self
                    .scopes
                    .get_binding(&sk)
                    .map(|b| b.values.clone())
                    .unwrap_or_default();
                for (ek, ev) in &live_sk_vals {
                    if !r_provides.iter().any(|(rk, _, _)| rk == ek) {
                        pass_env.vars.insert(ek.clone(), ev.clone());
                    }
                }
                for (idx, (k, expr, eval_in_parent)) in r_provides.iter().enumerate() {
                    let is_last_for_k = !r_provides[idx + 1..].iter().any(|(rk, _, _)| rk == k);
                    if !crate::compiler::expr_is_reactive(expr) && is_last_for_k {
                        // Preserve live runtime-mutated static state (`set count = $count + 1`)
                        // at its exact declaration position without pre-shadowing earlier provides,
                        // even when an earlier shadowed param/provide for `k` was reactive!
                        if let Some(live_v) = live_sk_vals.get(k) {
                            pass_env.vars.insert(k.clone(), live_v.clone());
                            continue;
                        }
                    }
                    let res = if *eval_in_parent {
                        evaluate_dsl_expr(expr, &p_env)
                    } else {
                        evaluate_dsl_expr(expr, &pass_env)
                    };
                    if let Ok(val) = res {
                        pass_env.vars.insert(k.clone(), val.clone());
                        if is_last_for_k {
                            self.scopes.set_value(sk.clone(), k.clone(), val);
                        }
                    }
                }
            }
            if !r_props.is_empty() {
                let path = self.scope_path_for_entity(id);
                let nav_enr = self.current_nav_enrichment(&path);
                let env = self.scopes.build_eval_env(
                    &path,
                    &self.bundle.tokens,
                    &nav_enr.to_scope_vars(),
                );
                for (prop, expr) in r_props {
                    if let Ok(val) = evaluate_dsl_expr(&expr, &env) {
                        self.apply_entity_prop(id, &prop, &val);
                    }
                }
            }
        }
    }

    /// Interactive widget state mutation: toggles `checked` strictly on enabled visible
    /// `checkbox`/`switch` entities and emits `ValueChanged`.
    pub fn toggle_entity(&mut self, id: u32) -> Option<bool> {
        let ent = self.entities.get(&id)?;
        if !ent.enabled || !ent.visible || !matches!(ent.kind.as_str(), "checkbox" | "switch") {
            return None;
        }
        let next = !ent.attrs.get("checked").is_some_and(DslValue::as_bool);
        self.apply_entity_prop(id, "checked", &DslValue::Bool(next));
        let mut payload = BTreeMap::new();
        payload.insert(String::from("checked"), DslValue::Bool(next));
        payload.insert(String::from("value"), DslValue::Bool(next));
        self.dispatch_event(EventKind::ValueChanged, Some(id), payload);
        Some(next)
    }

    /// Interactive widget state mutation: clamps slider `value` strictly on enabled visible
    /// `slider` entities to `[min, max]` (canonicalizing `-0.0`) and emits `ValueChanged`.
    pub fn set_slider_value(&mut self, id: u32, raw_value: f64) -> Option<f64> {
        if !raw_value.is_finite() {
            return None;
        }
        let ent = self.entities.get(&id)?;
        if !ent.enabled || !ent.visible || ent.kind != "slider" {
            return None;
        }
        let min = ent.attrs.get("min").and_then(DslValue::as_f64).unwrap_or(0.0);
        let max = ent.attrs.get("max").and_then(DslValue::as_f64).unwrap_or(1.0);
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        let clamped = norm_zero(raw_value.clamp(lo, hi));
        self.apply_entity_prop(id, "value", &DslValue::Number(clamped));
        let mut payload = BTreeMap::new();
        payload.insert(String::from("value"), DslValue::Number(clamped));
        self.dispatch_event(EventKind::ValueChanged, Some(id), payload);
        Some(clamped)
    }

    /// Interactive widget state mutation: types text strictly into enabled visible `input`/`textarea` entities
    /// and emits `TextInput`.
    pub fn type_into_input(&mut self, id: u32, text: &str) -> bool {
        let Some(ent) = self.entities.get(&id) else {
            return false;
        };
        if !ent.enabled
            || !ent.visible
            || !matches!(ent.kind.as_str(), "input" | "textarea" | "search")
        {
            return false;
        }
        self.apply_entity_prop(id, "text", &DslValue::Text(String::from(text)));
        self.apply_entity_prop(id, "value", &DslValue::Text(String::from(text)));
        let mut payload = BTreeMap::new();
        payload.insert(String::from("text"), DslValue::Text(String::from(text)));
        payload.insert(String::from("value"), DslValue::Text(String::from(text)));
        self.dispatch_event(EventKind::TextInput, Some(id), payload);
        true
    }

    /// Publishes an interaction or custom event non-blockingly and pumps until settled.
    pub fn dispatch_event(
        &mut self,
        kind: EventKind,
        target_entity_id: Option<u32>,
        payload: BTreeMap<String, DslValue>,
    ) -> u64 {
        let path = target_entity_id
            .map(|id| self.scope_path_for_entity(id))
            .unwrap_or_else(|| self.scope_path_for_viewport());
        let dom = target_entity_id
            .and_then(|id| self.entities.get(&id).map(|e| e.dom_id.clone()));
        let nav_enr = self.current_nav_enrichment(&path);
        let eid = self.events.publish(
            kind,
            target_entity_id,
            dom,
            path,
            payload,
            nav_enr,
            None,
            None,
        );
        self.pump_all();
        eid
    }

    /// Legacy Blocking Envelope API: submits a request wrapped in a strictly non-blocking
    /// internal `CorrelationId` envelope without blocking internal VectorUX execution!
    pub fn submit_legacy_blocking_request(
        &mut self,
        request_kind: impl Into<String>,
        target_entity_id: Option<u32>,
        payload: BTreeMap<String, DslValue>,
        timeout_ticks: u64,
    ) -> CorrelationTicket {
        let req = request_kind.into();
        let ticket =
            self.blocking_bridge
                .open_envelope(req.clone(), self.events.current_tick, timeout_ticks);
        let path = target_entity_id
            .map(|id| self.scope_path_for_entity(id))
            .unwrap_or_else(|| self.scope_path_for_viewport());
        let dom = target_entity_id
            .and_then(|id| self.entities.get(&id).map(|e| e.dom_id.clone()));
        let nav_enr = self.current_nav_enrichment(&path);
        self.events.publish(
            EventKind::CorrelatedRequest(req),
            target_entity_id,
            dom,
            path,
            payload,
            nav_enr,
            Some(ticket.correlation_id.clone()),
            None,
        );
        ticket
    }

    /// Sends a non-blocking correlated response back to the waiting legacy consumer envelope!
    pub fn send_correlated_response(
        &mut self,
        correlation_id: CorrelationId,
        ok: bool,
        mut payload: BTreeMap<String, DslValue>,
        delay_ticks: u64,
    ) -> u64 {
        payload.insert(String::from("_ok"), DslValue::Bool(ok));
        let path = self.scope_path_for_viewport();
        let nav_enr = self.current_nav_enrichment(&path);
        self.events.schedule_after_ticks(
            delay_ticks,
            EventKind::CorrelatedResponse,
            None,
            None,
            path,
            payload,
            nav_enr,
            Some(correlation_id),
            None,
        )
    }

    /// Legacy blocking adapter driver: pumps the non-blocking runtime tick-by-tick until the exact
    /// `ticket.correlation_id` resolves OR its deterministic deadline expires. Inside remains 100% non-blocking!
    pub fn await_legacy_blocking(
        &mut self,
        ticket: &CorrelationTicket,
        dt_per_tick_s: f64,
    ) -> CorrelationStatus {
        let max_steps = ticket
            .deadline_tick
            .saturating_sub(self.events.current_tick)
            .saturating_add(2)
            .min(10_000);
        for _ in 0..max_steps {
            self.pump_all();
            if let Some(status) = self.blocking_bridge.poll(&ticket.correlation_id.token).cloned()
                && !matches!(status, CorrelationStatus::Pending)
            {
                if matches!(status, CorrelationStatus::TimedOut { .. }) {
                    self.events.internal_blocking_stalls =
                        self.events.internal_blocking_stalls.saturating_add(1);
                }
                return status;
            }
            self.tick(dt_per_tick_s);
        }
        let final_status = self
            .blocking_bridge
            .poll(&ticket.correlation_id.token)
            .cloned()
            .unwrap_or(CorrelationStatus::TimedOut {
                deadline_tick: ticket.deadline_tick,
            });
        // Real non-vacuous stall telemetry: record blocking stall if legacy bridge timed out/stalled!
        if matches!(
            final_status,
            CorrelationStatus::TimedOut { .. } | CorrelationStatus::Pending
        ) {
            self.events.internal_blocking_stalls =
                self.events.internal_blocking_stalls.saturating_add(1);
        }
        final_status
    }

    /// Drains all currently queued non-blocking events (`Capture -> AtTarget -> Bubble` across all 5 scopes).
    /// Re-entrancy guarded (`pump_depth <= 8`) so recursive event cascades cannot overflow the stack.
    pub fn pump_all(&mut self) -> usize {
        if self.pump_depth >= 8 {
            return 0;
        }
        self.pump_depth += 1;
        let mut processed = 0usize;
        while processed < MAX_PUMP_ITERATIONS {
            let Some(mut env) = self.events.pop_next() else {
                break;
            };
            processed += 1;

            // Handle correlated response envelope completion immediately & non-blockingly!
            if env.kind == EventKind::CorrelatedResponse
                && let Some(ref cid) = env.correlation_id {
                    let ok = env
                        .payload
                        .get("_ok")
                        .map(DslValue::as_bool)
                        .unwrap_or(true);
                    self.blocking_bridge.complete_envelope(
                        &cid.token,
                        ok,
                        env.payload.clone(),
                        self.events.current_tick,
                    );
                }

            // Refresh navigation enrichment right before delivery so handlers always see authoritative state
            env.nav_enrichment = self.current_nav_enrichment(&env.scope_path);

            let chain = env.scope_path.chain.clone();
            let ev_name = String::from(env.kind.as_event_name());

            // Phase 1: Capture (Runtime -> Application -> Viewport -> Group* -> parent of Element)
            if chain.len() > 1 {
                for sk in &chain[..chain.len() - 1] {
                    if env.propagation_stopped {
                        break;
                    }
                    self.deliver_at_scope(&mut env, PropagationPhase::Capture, sk, &ev_name);
                }
            }
            // Phase 2: AtTarget
            if !env.propagation_stopped
                && let Some(leaf) = chain.last() {
                    self.deliver_at_scope(&mut env, PropagationPhase::AtTarget, leaf, &ev_name);
                }
            // Phase 3: Bubble (parent of Element -> ... -> Runtime)
            if chain.len() > 1 {
                for sk in chain[..chain.len() - 1].iter().rev() {
                    if env.propagation_stopped {
                        break;
                    }
                    self.deliver_at_scope(&mut env, PropagationPhase::Bubble, sk, &ev_name);
                }
            }

            self.events.record_history(env);
        }
        self.pump_depth -= 1;
        processed
    }

    fn apply_callback_actions(
        &mut self,
        env: &mut EventEnvelope,
        actions: CallbackActions,
    ) {
        if actions.stop_propagation {
            env.propagation_stopped = true;
        }
        if actions.prevent_default {
            env.default_prevented = true;
        }
        for msg in actions.log {
            self.custom_logs.push(msg);
        }
        for (kind, payload, cid) in actions.emitted {
            let enr = self.current_nav_enrichment(&env.scope_path);
            self.events.publish(
                kind,
                env.target_entity_id,
                env.target_dom_id.clone(),
                env.scope_path.clone(),
                payload,
                enr,
                cid.or_else(|| env.correlation_id.clone()),
                Some(env.event_id),
            );
        }
        if let Some((tok, ok, payload)) = actions.respond_correlation {
            let cid = env
                .correlation_id
                .clone()
                .filter(|c| c.token == tok)
                .unwrap_or(CorrelationId { seq: 0, token: tok });
            self.send_correlated_response(cid, ok, payload, 0);
        }
        if let Some((delay, tok, ok, payload)) = actions.delayed_response {
            let cid = env
                .correlation_id
                .clone()
                .filter(|c| c.token == tok)
                .unwrap_or(CorrelationId { seq: 0, token: tok });
            self.send_correlated_response(cid, ok, payload, delay);
        }
        if let Some(nav_target) = actions.navigate {
            let _ = self.navigate(&nav_target);
        }
    }

    fn deliver_at_scope(
        &mut self,
        env: &mut EventEnvelope,
        phase: PropagationPhase,
        scope_key: &ScopeKey,
        ev_name: &str,
    ) {
        self.events.record_delivery(env, phase, scope_key);

        // 1. Capture-phase native Rust listeners run STRICTLY BEFORE declarative & bubble handlers
        //    (each listener gets an isolated `CallbackActions` so multiple listeners never clobber each other!).
        if phase == PropagationPhase::Capture || phase == PropagationPhase::AtTarget {
            let mut cap_batch: Vec<CallbackActions> = Vec::new();
            for (l_scope, l_ev, is_capture, cb) in &mut self.native_listeners {
                if !*is_capture {
                    continue;
                }
                let scope_matches = *l_scope == *scope_key
                    || (l_scope.level == scope_key.level && l_scope.id == "*");
                let ev_matches = l_ev == ev_name || l_ev == "*";
                if scope_matches && ev_matches {
                    let mut single = CallbackActions::default();
                    cb(env, &mut single);
                    cap_batch.push(single);
                }
            }
            for acts in cap_batch {
                self.apply_callback_actions(env, acts);
            }
            if env.propagation_stopped || phase == PropagationPhase::Capture {
                return;
            }
        }

        // 2. Declarative DSL event handlers attached to this scope (AtTarget & Bubble)
        let handlers = self.scopes.handlers_for_scope(scope_key);
        if !handlers.is_empty() {
            let mut extra = env.nav_enrichment.to_scope_vars();
            for (k, v) in &env.payload {
                extra.insert(k.clone(), v.clone());
            }
            for h in handlers {
                if env.propagation_stopped {
                    break;
                }
                if h.event_name != ev_name && h.event_name != "*" {
                    continue;
                }
                if let Some(ref f) = h.filter {
                    let key_match = env
                        .payload
                        .get("key")
                        .and_then(DslValue::as_str)
                        .map(|k| k == f)
                        .unwrap_or(false);
                    if !key_match {
                        continue;
                    }
                }
                // Rebuild guard env freshly before each handler so earlier scope mutations are visible!
                if let Some(ref g) = h.guard {
                    let guard_env = self.scopes.build_eval_env(
                        &env.scope_path,
                        &self.bundle.tokens,
                        &extra,
                    );
                    if !evaluate_dsl_expr(g, &guard_env)
                        .map(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        continue;
                    }
                }
                for act in &h.actions {
                    if env.propagation_stopped {
                        break;
                    }
                    let step_env = self.scopes.build_eval_env(
                        &env.scope_path,
                        &self.bundle.tokens,
                        &extra,
                    );
                    let (stop_p, prev_d) = self.execute_action_stmt(
                        act,
                        env.target_entity_id,
                        &env.scope_path,
                        &step_env,
                        env.correlation_id.clone(),
                        Some(env.event_id),
                    );
                    if let ActionStmt::SetVar { name, .. } = act {
                        // Drop any colliding transient payload/nav extra so subsequent actions/guards read the updated scope var!
                        extra.remove(name);
                    }
                    if stop_p {
                        env.propagation_stopped = true;
                    }
                    if prev_d {
                        env.default_prevented = true;
                    }
                }
            }
        }

        if env.propagation_stopped {
            return;
        }

        // 3. Bubble/AtTarget native Rust non-blocking callbacks attached to this scope
        let mut actions_batch: Vec<CallbackActions> = Vec::new();
        for (l_scope, l_ev, is_capture, cb) in &mut self.native_listeners {
            if *is_capture {
                continue;
            }
            let scope_matches = *l_scope == *scope_key
                || (l_scope.level == scope_key.level && l_scope.id == "*");
            let ev_matches = l_ev == ev_name || l_ev == "*";
            if scope_matches && ev_matches {
                let mut single = CallbackActions::default();
                cb(env, &mut single);
                actions_batch.push(single);
            }
        }
        for acts in actions_batch {
            self.apply_callback_actions(env, acts);
        }
    }

    fn execute_action_stmt(
        &mut self,
        stmt: &ActionStmt,
        target_entity: Option<u32>,
        path: &ScopePath,
        eval_env: &DslEvalEnv,
        correlation_id: Option<CorrelationId>,
        causation_id: Option<u64>,
    ) -> (bool, bool) {
        let mut stop_prop = false;
        let mut prev_def = false;
        match stmt {
            ActionStmt::Emit { event, payload, .. } => {
                let mut map = BTreeMap::new();
                for (k, ex) in payload {
                    if let Ok(v) = evaluate_dsl_expr(ex, eval_env) {
                        map.insert(k.clone(), v);
                    }
                }
                let enr = self.current_nav_enrichment(path);
                self.events.publish(
                    EventKind::from_name(event),
                    target_entity,
                    target_entity.and_then(|id| self.entities.get(&id).map(|e| e.dom_id.clone())),
                    path.clone(),
                    map,
                    enr,
                    correlation_id,
                    causation_id,
                );
            }
            ActionStmt::Navigate { target, .. } => {
                let _ = self.navigate(target);
            }
            ActionStmt::NavigateBack { .. } => {
                let _ = self.navigate_back();
            }
            ActionStmt::NavigateForward { .. } => {
                let _ = self.navigate_forward();
            }
            ActionStmt::PushModal { target, .. } => {
                self.push_modal(target.clone());
            }
            ActionStmt::PopModal { .. } => {
                let _ = self.pop_modal();
            }
            ActionStmt::SetVar { name, value, .. } => {
                if let Ok(v) = evaluate_dsl_expr(value, eval_env) {
                    // Update innermost defining scope along `path` checking tier wildcards strictly at tier
                    // boundaries (matching `ScopeStore::resolve_value` precedence!).
                    let mut target_scope = None;
                    let len = path.chain.len();
                    for rev_i in (0..len).rev() {
                        let sk = &path.chain[rev_i];
                        if sk.id != "*" && self.scopes.has_value(sk, name) {
                            target_scope = Some(sk.clone());
                            break;
                        }
                        let is_outermost_of_tier =
                            rev_i == 0 || path.chain[rev_i - 1].level != sk.level;
                        if is_outermost_of_tier {
                            let wild = ScopeKey::new(sk.level, "*");
                            if self.scopes.has_value(&wild, name) {
                                target_scope = Some(wild);
                                break;
                            }
                        }
                    }
                    let target_scope = target_scope.unwrap_or_else(ScopeKey::application);
                    self.scopes.set_value(target_scope, name.clone(), v);
                    self.recompute_reactive_bindings();
                }
            }
            ActionStmt::SetProp {
                selector,
                prop,
                value,
                ..
            } => {
                if let Ok(v) = evaluate_dsl_expr(value, eval_env) {
                    let ids: Vec<u32> = if let Some(sel) = selector {
                        crate::query::match_selector(self, sel)
                    } else if let Some(tid) = target_entity {
                        vec![tid]
                    } else {
                        Vec::new()
                    };
                    for id in ids {
                        self.apply_entity_prop(id, prop, &v);
                    }
                }
            }
            ActionStmt::AddClass {
                selector,
                class_name,
                ..
            } => {
                let ids: Vec<u32> = if let Some(sel) = selector {
                    crate::query::match_selector(self, sel)
                } else if let Some(tid) = target_entity {
                    vec![tid]
                } else {
                    Vec::new()
                };
                for id in ids {
                    if let Some(e) = self.entities.get_mut(&id)
                        && !e.classes.contains(class_name) {
                            e.classes.push(class_name.clone());
                        }
                }
            }
            ActionStmt::RemoveClass {
                selector,
                class_name,
                ..
            } => {
                let ids: Vec<u32> = if let Some(sel) = selector {
                    crate::query::match_selector(self, sel)
                } else if let Some(tid) = target_entity {
                    vec![tid]
                } else {
                    Vec::new()
                };
                for id in ids {
                    if let Some(e) = self.entities.get_mut(&id) {
                        e.classes.retain(|c| c != class_name);
                    }
                }
            }
            ActionStmt::RespondCorrelation { payload, .. } => {
                if let Some(cid) = correlation_id {
                    let mut map = BTreeMap::new();
                    for (k, ex) in payload {
                        if let Ok(v) = evaluate_dsl_expr(ex, eval_env) {
                            map.insert(k.clone(), v);
                        }
                    }
                    self.send_correlated_response(cid, true, map, 0);
                }
            }
            ActionStmt::CallCustom { name, args, .. } => {
                // Preserve exact positional arity (`Null` on failed arg eval) so host FFI indices never shift!
                let eval_vals: Vec<DslValue> = args
                    .iter()
                    .map(|a| evaluate_dsl_expr(a, eval_env).unwrap_or(DslValue::Null))
                    .collect();
                let rendered: Vec<String> = eval_vals
                    .iter()
                    .map(DslValue::to_display_string)
                    .collect();
                self.custom_logs
                    .push(format!("{}({})", name, rendered.join(", ")));

                // Invoke registered real host FFI callback if present!
                if let Some(mut cb) = self.host_actions.remove(name) {
                    let mut actions = CallbackActions::default();
                    cb(name, &eval_vals, &mut actions);
                    self.host_actions.insert(name.clone(), cb);
                    stop_prop = actions.stop_propagation;
                    prev_def = actions.prevent_default;
                    for msg in actions.log {
                        self.custom_logs.push(msg);
                    }
                    for (kind, payload, cid) in actions.emitted {
                        let enr = self.current_nav_enrichment(path);
                        self.events.publish(
                            kind,
                            target_entity,
                            target_entity
                                .and_then(|id| self.entities.get(&id).map(|e| e.dom_id.clone())),
                            path.clone(),
                            payload,
                            enr,
                            cid.or_else(|| correlation_id.clone()),
                            causation_id,
                        );
                    }
                    if let Some((tok, ok, payload)) = actions.respond_correlation {
                        let cid = correlation_id
                            .clone()
                            .filter(|c| c.token == tok)
                            .unwrap_or(CorrelationId { seq: 0, token: tok });
                        self.send_correlated_response(cid, ok, payload, 0);
                    }
                    if let Some((delay, tok, ok, payload)) = actions.delayed_response {
                        let cid = correlation_id
                            .clone()
                            .filter(|c| c.token == tok)
                            .unwrap_or(CorrelationId { seq: 0, token: tok });
                        self.send_correlated_response(cid, ok, payload, delay);
                    }
                    if let Some(nav_target) = actions.navigate {
                        let _ = self.navigate(&nav_target);
                    }
                }
            }
        }
        (stop_prop, prev_def)
    }

    fn shift_entity_and_descendants(&mut self, root_id: u32, dx: f64, dy: f64) {
        let mut stack = vec![root_id];
        let mut visited = alloc::collections::BTreeSet::new();
        while let Some(eid) = stack.pop() {
            if !visited.insert(eid) {
                continue;
            }
            if let Some(ent) = self.entities.get_mut(&eid) {
                ent.node.transform.m[0][3] = norm_zero(ent.node.transform.m[0][3] + dx);
                ent.node.transform.m[1][3] = norm_zero(ent.node.transform.m[1][3] + dy);
                if eid != root_id {
                    if let Some(DslValue::Number(ax)) = ent.attrs.get_mut("x") {
                        *ax = norm_zero(*ax + dx);
                    }
                    if let Some(DslValue::Number(ay)) = ent.attrs.get_mut("y") {
                        *ay = norm_zero(*ay + dy);
                    }
                }
                match ent.node.layout {
                    LayoutRule::Fixed {
                        ref mut x,
                        ref mut y,
                        ..
                    }
                    | LayoutRule::StackRow {
                        ref mut x,
                        ref mut y,
                        ..
                    }
                    | LayoutRule::StackCol {
                        ref mut x,
                        ref mut y,
                        ..
                    } => {
                        *x = norm_zero(*x + dx);
                        *y = norm_zero(*y + dy);
                    }
                    LayoutRule::Anchor {
                        ref mut offset_x,
                        ref mut offset_y,
                        ..
                    } => {
                        *offset_x = norm_zero(*offset_x + dx);
                        *offset_y = norm_zero(*offset_y + dy);
                    }
                    _ => {}
                }
                for &cid in &ent.children {
                    stack.push(cid);
                }
            }
        }
    }

    pub fn apply_entity_prop(&mut self, id: u32, prop: &str, val: &DslValue) {
        if !self.entities.contains_key(&id) {
            return;
        }
        // Snapshot current analytical bounding rect before geometric mutations
        let (cur_x, cur_y, cur_w, cur_h) = {
            let segs = self.contour_segs();
            self.entities[&id].rect_2d(segs)
        };
        if let Some(ent) = self.entities.get_mut(&id) {
            ent.attrs.insert(String::from(prop), val.clone());
        }
        match prop {
            "x" => {
                if let Some(nx) = val.as_f64()
                    && nx.is_finite()
                {
                    let dx = nx - cur_x;
                    self.shift_entity_and_descendants(id, dx, 0.0);
                }
                return;
            }
            "y" => {
                if let Some(ny) = val.as_f64()
                    && ny.is_finite()
                {
                    let dy = ny - cur_y;
                    self.shift_entity_and_descendants(id, 0.0, dy);
                }
                return;
            }
            _ => {}
        }

        let Some(ent) = self.entities.get_mut(&id) else {
            return;
        };
        match prop {
            "text" | "label" => {
                let s = val.to_display_string();
                if let Some(ref mut t) = ent.node.text {
                    t.content = s;
                } else {
                    ent.node.text = Some(vux_render::ScreenTextSpec {
                        content: s,
                        style: vux_font::FontStyle {
                            mode: vux_font::FontMode::Mode2MultiMasterClosed,
                            direction: vux_font::TextDirection::Ltr,
                            size_em: 13.0,
                            weight: 400,
                            slant_rad: 0.0,
                            extrude_depth: 0.0,
                            tracking: 0.0,
                        },
                        color: OklchColor::new(0.96, 0.01, 4.4, 1.0),
                        offset: Vec3::new(0.0, 0.0, 0.2),
                    });
                }
            }
            "fill" | "bg" | "background" => {
                if let Some(c) = val.as_color() {
                    ent.node.material.fill = PaintStyle::Solid(c);
                    ent.node.material.opaque = c.a >= 0.999;
                }
            }
            "stroke" => {
                if let Some(c) = val.as_color() {
                    ent.node.material.stroke = PaintStyle::Solid(c);
                }
            }
            "opacity" => {
                if let Some(a) = val.as_f64()
                    && a.is_finite()
                    && let PaintStyle::Solid(mut c) = ent.node.material.fill {
                        c.a = a.clamp(0.0, 1.0);
                        ent.node.material.fill = PaintStyle::Solid(c);
                        ent.node.material.opaque = c.a >= 0.999;
                    }
            }
            "visible" => {
                ent.visible = val.as_bool();
            }
            "enabled" => {
                ent.enabled = val.as_bool();
            }
            "disabled" => {
                ent.enabled = !val.as_bool();
            }
            "scale" => {
                if let Some(s) = val.as_f64()
                    && s.is_finite()
                {
                    let sc = s.clamp(0.01, 100.0);
                    ent.node.transform.m[0][0] = sc;
                    ent.node.transform.m[1][1] = sc;
                    ent.node.transform.m[2][2] = sc;
                }
            }
            "w" | "width" => {
                if let Some(nw) = val.as_f64()
                    && nw.is_finite()
                    && nw > 0.0
                {
                    let target_w = nw.max(1.0);
                    let sx = abs_f64(ent.node.transform.m[0][0]).max(1.0e-6);
                    let sy = abs_f64(ent.node.transform.m[1][1]).max(1.0e-6);
                    let clamped_half = ((target_w / sx) * 0.5).max(0.5);
                    let actual_w = clamped_half * sx * 2.0;
                    let dx_center = (actual_w - cur_w) * 0.5;
                    if let LayoutRule::Fixed { ref mut w, .. } = ent.node.layout {
                        *w = actual_w;
                    }
                    if let Some(ref mut g) = ent.node.geom {
                        match g {
                            PrimitiveGeom::ExtrudedRoundedRect {
                                center,
                                half_extents_xy,
                                corner_radius,
                                half_depth_z,
                                bevel_radius,
                            } => {
                                half_extents_xy[0] = clamped_half;
                                center.x = norm_zero(center.x + dx_center);
                                let max_r = half_extents_xy[0].min(half_extents_xy[1]);
                                *corner_radius = corner_radius.min(max_r);
                                *bevel_radius = bevel_radius.min(*corner_radius).min(*half_depth_z);
                            }
                            PrimitiveGeom::RoundedBox {
                                center,
                                half_extents,
                                radius,
                            } => {
                                half_extents.x = clamped_half;
                                center.x = norm_zero(center.x + dx_center);
                                *radius = radius.min(half_extents.x.min(half_extents.y).min(half_extents.z));
                            }
                            PrimitiveGeom::Superellipse(se) => {
                                se.a = clamped_half;
                                se.center.x = norm_zero(se.center.x + dx_center);
                            }
                            PrimitiveGeom::ColorSlice2D {
                                center,
                                half_extents,
                                ..
                            } => {
                                half_extents.x = clamped_half;
                                center.x = norm_zero(center.x + dx_center);
                            }
                            PrimitiveGeom::Sphere { center, radius } => {
                                let old_r = *radius;
                                *radius = clamped_half;
                                center.x = norm_zero(center.x + dx_center);
                                center.y = norm_zero(center.y + (clamped_half - old_r) * sy);
                            }
                            PrimitiveGeom::Capsule { a, b, radius } => {
                                let old_r = *radius;
                                let old_cx = (a.x + b.x) * 0.5;
                                let old_cy = (a.y + b.y) * 0.5;
                                let old_half_y = (abs_f64(b.y - a.y) * 0.5) + old_r;
                                let is_vertical =
                                    abs_f64(b.y - a.y) > abs_f64(b.x - a.x) + 1.0e-9;
                                let new_cx = old_cx + dx_center;
                                if is_vertical {
                                    if clamped_half <= old_half_y {
                                        let new_r = clamped_half;
                                        let seg_half_y = (old_half_y - new_r).max(0.0);
                                        *radius = new_r;
                                        a.x = norm_zero(new_cx);
                                        b.x = norm_zero(new_cx);
                                        if a.y <= b.y {
                                            a.y = norm_zero(old_cy - seg_half_y);
                                            b.y = norm_zero(old_cy + seg_half_y);
                                        } else {
                                            b.y = norm_zero(old_cy - seg_half_y);
                                            a.y = norm_zero(old_cy + seg_half_y);
                                        }
                                    } else {
                                        let new_r = old_half_y;
                                        let seg_half_x = (clamped_half - new_r).max(0.0);
                                        *radius = new_r;
                                        a.x = norm_zero(new_cx - seg_half_x);
                                        b.x = norm_zero(new_cx + seg_half_x);
                                        a.y = norm_zero(old_cy);
                                        b.y = norm_zero(old_cy);
                                    }
                                } else if clamped_half >= old_r {
                                    let seg_half_x = (clamped_half - old_r).max(0.0);
                                    if a.x <= b.x {
                                        a.x = norm_zero(new_cx - seg_half_x);
                                        b.x = norm_zero(new_cx + seg_half_x);
                                    } else {
                                        b.x = norm_zero(new_cx - seg_half_x);
                                        a.x = norm_zero(new_cx + seg_half_x);
                                    }
                                } else {
                                    let new_r = clamped_half;
                                    let seg_half_y = (old_half_y - new_r).max(0.0);
                                    *radius = new_r;
                                    a.x = norm_zero(new_cx);
                                    b.x = norm_zero(new_cx);
                                    a.y = norm_zero(old_cy - seg_half_y);
                                    b.y = norm_zero(old_cy + seg_half_y);
                                }
                            }
                            PrimitiveGeom::QuadPanel {
                                corners, thickness, ..
                            } => {
                                let pad = abs_f64(*thickness) * 0.5;
                                let corner_half = (clamped_half - pad).max(0.0);
                                let q_actual_w = (corner_half + pad) * sx * 2.0;
                                let q_dx = (q_actual_w - cur_w) * 0.5;
                                let min_x = corners.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
                                let max_x = corners.iter().map(|c| c.x).fold(f64::NEG_INFINITY, f64::max);
                                let old_cx = (min_x + max_x) * 0.5;
                                let old_half = (max_x - min_x) * 0.5;
                                let new_cx = old_cx + q_dx;
                                if old_half > 1.0e-9 {
                                    for c in corners.iter_mut() {
                                        c.x = norm_zero(new_cx + ((c.x - old_cx) / old_half) * corner_half);
                                    }
                                } else {
                                    corners[0].x = norm_zero(new_cx - corner_half);
                                    corners[3].x = corners[0].x;
                                    corners[1].x = norm_zero(new_cx + corner_half);
                                    corners[2].x = corners[1].x;
                                }
                            }
                            PrimitiveGeom::Torus {
                                center,
                                major_r,
                                minor_r,
                                ..
                            } => {
                                let old_out = *major_r + *minor_r;
                                let ratio = (*minor_r / old_out.max(1.0e-6)).clamp(0.1, 0.45);
                                *minor_r = (clamped_half * ratio).max(0.1);
                                *major_r = (clamped_half - *minor_r).max(0.1);
                                let new_out = *major_r + *minor_r;
                                center.x = norm_zero(center.x + (new_out - old_out) * sx);
                                center.y = norm_zero(center.y + (new_out - old_out) * sy);
                            }
                            PrimitiveGeom::Superquadric {
                                center, semi_axes, ..
                            } => {
                                semi_axes.x = clamped_half;
                                center.x = norm_zero(center.x + dx_center);
                            }
                            PrimitiveGeom::Line(l) => {
                                let old_cx = (l.p0.x + l.p1.x) * 0.5;
                                let new_cx = old_cx + dx_center;
                                if l.p0.x <= l.p1.x {
                                    l.p0.x = norm_zero(new_cx - clamped_half);
                                    l.p1.x = norm_zero(new_cx + clamped_half);
                                } else {
                                    l.p1.x = norm_zero(new_cx - clamped_half);
                                    l.p0.x = norm_zero(new_cx + clamped_half);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            "h" | "height" => {
                if let Some(nh) = val.as_f64()
                    && nh.is_finite()
                    && nh > 0.0
                {
                    let target_h = nh.max(1.0);
                    let sx = abs_f64(ent.node.transform.m[0][0]).max(1.0e-6);
                    let sy = abs_f64(ent.node.transform.m[1][1]).max(1.0e-6);
                    let clamped_half = ((target_h / sy) * 0.5).max(0.5);
                    let actual_h = clamped_half * sy * 2.0;
                    let dy_center = (actual_h - cur_h) * 0.5;
                    if let LayoutRule::Fixed { ref mut h, .. } = ent.node.layout {
                        *h = actual_h;
                    }
                    if let Some(ref mut g) = ent.node.geom {
                        match g {
                            PrimitiveGeom::ExtrudedRoundedRect {
                                center,
                                half_extents_xy,
                                corner_radius,
                                half_depth_z,
                                bevel_radius,
                            } => {
                                half_extents_xy[1] = clamped_half;
                                center.y = norm_zero(center.y + dy_center);
                                let max_r = half_extents_xy[0].min(half_extents_xy[1]);
                                *corner_radius = corner_radius.min(max_r);
                                *bevel_radius = bevel_radius.min(*corner_radius).min(*half_depth_z);
                            }
                            PrimitiveGeom::RoundedBox {
                                center,
                                half_extents,
                                radius,
                            } => {
                                half_extents.y = clamped_half;
                                center.y = norm_zero(center.y + dy_center);
                                *radius = radius.min(half_extents.x.min(half_extents.y).min(half_extents.z));
                            }
                            PrimitiveGeom::Superellipse(se) => {
                                se.b = clamped_half;
                                se.center.y = norm_zero(se.center.y + dy_center);
                            }
                            PrimitiveGeom::ColorSlice2D {
                                center,
                                half_extents,
                                ..
                            } => {
                                half_extents.y = clamped_half;
                                center.y = norm_zero(center.y + dy_center);
                            }
                            PrimitiveGeom::Sphere { center, radius } => {
                                let old_r = *radius;
                                *radius = clamped_half;
                                center.y = norm_zero(center.y + dy_center);
                                center.x = norm_zero(center.x + (clamped_half - old_r) * sx);
                            }
                            PrimitiveGeom::Capsule { a, b, radius } => {
                                let old_r = *radius;
                                let old_cx = (a.x + b.x) * 0.5;
                                let old_cy = (a.y + b.y) * 0.5;
                                let old_half_x = (abs_f64(b.x - a.x) * 0.5) + old_r;
                                let is_horizontal =
                                    abs_f64(b.x - a.x) > abs_f64(b.y - a.y) + 1.0e-9;
                                let new_cy = old_cy + dy_center;
                                if is_horizontal {
                                    if clamped_half <= old_half_x {
                                        let new_r = clamped_half;
                                        let seg_half_x = (old_half_x - new_r).max(0.0);
                                        *radius = new_r;
                                        a.y = norm_zero(new_cy);
                                        b.y = norm_zero(new_cy);
                                        if a.x <= b.x {
                                            a.x = norm_zero(old_cx - seg_half_x);
                                            b.x = norm_zero(old_cx + seg_half_x);
                                        } else {
                                            b.x = norm_zero(old_cx - seg_half_x);
                                            a.x = norm_zero(old_cx + seg_half_x);
                                        }
                                    } else {
                                        let new_r = old_half_x;
                                        let seg_half_y = (clamped_half - new_r).max(0.0);
                                        *radius = new_r;
                                        a.x = norm_zero(old_cx);
                                        b.x = norm_zero(old_cx);
                                        a.y = norm_zero(new_cy - seg_half_y);
                                        b.y = norm_zero(new_cy + seg_half_y);
                                    }
                                } else if clamped_half >= old_r {
                                    let seg_half_y = (clamped_half - old_r).max(0.0);
                                    if a.y <= b.y {
                                        a.y = norm_zero(new_cy - seg_half_y);
                                        b.y = norm_zero(new_cy + seg_half_y);
                                    } else {
                                        b.y = norm_zero(new_cy - seg_half_y);
                                        a.y = norm_zero(new_cy + seg_half_y);
                                    }
                                } else {
                                    let new_r = clamped_half;
                                    let seg_half_x = (old_half_x - new_r).max(0.0);
                                    *radius = new_r;
                                    a.y = norm_zero(new_cy);
                                    b.y = norm_zero(new_cy);
                                    a.x = norm_zero(old_cx - seg_half_x);
                                    b.x = norm_zero(old_cx + seg_half_x);
                                }
                            }
                            PrimitiveGeom::QuadPanel {
                                corners, thickness, ..
                            } => {
                                let pad = abs_f64(*thickness) * 0.5;
                                let corner_half = (clamped_half - pad).max(0.0);
                                let q_actual_h = (corner_half + pad) * sy * 2.0;
                                let q_dy = (q_actual_h - cur_h) * 0.5;
                                let min_y = corners.iter().map(|c| c.y).fold(f64::INFINITY, f64::min);
                                let max_y = corners.iter().map(|c| c.y).fold(f64::NEG_INFINITY, f64::max);
                                let old_cy = (min_y + max_y) * 0.5;
                                let old_half = (max_y - min_y) * 0.5;
                                let new_cy = old_cy + q_dy;
                                if old_half > 1.0e-9 {
                                    for c in corners.iter_mut() {
                                        c.y = norm_zero(new_cy + ((c.y - old_cy) / old_half) * corner_half);
                                    }
                                } else {
                                    corners[0].y = norm_zero(new_cy - corner_half);
                                    corners[1].y = corners[0].y;
                                    corners[2].y = norm_zero(new_cy + corner_half);
                                    corners[3].y = corners[2].y;
                                }
                            }
                            PrimitiveGeom::Torus {
                                center,
                                major_r,
                                minor_r,
                                ..
                            } => {
                                let old_out = *major_r + *minor_r;
                                let ratio = (*minor_r / old_out.max(1.0e-6)).clamp(0.1, 0.45);
                                *minor_r = (clamped_half * ratio).max(0.1);
                                *major_r = (clamped_half - *minor_r).max(0.1);
                                let new_out = *major_r + *minor_r;
                                center.y = norm_zero(center.y + (new_out - old_out) * sy);
                                center.x = norm_zero(center.x + (new_out - old_out) * sx);
                            }
                            PrimitiveGeom::Superquadric {
                                center, semi_axes, ..
                            } => {
                                semi_axes.y = clamped_half;
                                center.y = norm_zero(center.y + dy_center);
                            }
                            PrimitiveGeom::Line(l) => {
                                let old_cy = (l.p0.y + l.p1.y) * 0.5;
                                let new_cy = old_cy + dy_center;
                                if l.p0.y <= l.p1.y {
                                    l.p0.y = norm_zero(new_cy - clamped_half);
                                    l.p1.y = norm_zero(new_cy + clamped_half);
                                } else {
                                    l.p1.y = norm_zero(new_cy - clamped_half);
                                    l.p0.y = norm_zero(new_cy + clamped_half);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            "text_color" | "color" => {
                if let Some(c) = val.as_color()
                    && let Some(ref mut t) = ent.node.text
                {
                    t.color = c;
                }
            }
            "checked" | "value" | "min" | "max" => {
                // Persisted in `ent.attrs` above for reactive queries & vux-runtime bridge
            }
            _ => {}
        }
    }

    // ========================================================================
    // Global Navigation Operations (Auto-Emitting Enriched Events!)
    // ========================================================================

    pub fn navigate(&mut self, trigger: &str) -> NavigationOutcome {
        let vp_path = self.scope_path_for_viewport();
        let eval_env =
            self.scopes
                .build_eval_env(&vp_path, &self.bundle.tokens, &BTreeMap::new());
        let old_pointer = self.nav.pointer.clone();

        let (outcome, actions) = self.nav.trigger(trigger, &eval_env);
        self.handle_nav_outcome(&outcome, &old_pointer, actions);
        outcome
    }

    pub fn navigate_route(&mut self, path: &str) -> NavigationOutcome {
        let old_pointer = self.nav.pointer.clone();
        let outcome = self.nav.navigate_route(path);
        self.handle_nav_outcome(&outcome, &old_pointer, Vec::new());
        outcome
    }

    pub fn go_to_viewport(&mut self, viewport_id: &str) -> NavigationOutcome {
        let old_pointer = self.nav.pointer.clone();
        let outcome = self.nav.goto_viewport(viewport_id, BTreeMap::new(), None, "direct");
        self.handle_nav_outcome(&outcome, &old_pointer, Vec::new());
        outcome
    }

    pub fn click_breadcrumb(&mut self, index: usize) -> NavigationOutcome {
        let old_pointer = self.nav.pointer.clone();
        let outcome = self.nav.click_breadcrumb(index);
        self.handle_nav_outcome(&outcome, &old_pointer, Vec::new());
        outcome
    }

    pub fn navigate_back(&mut self) -> NavigationOutcome {
        let old_pointer = self.nav.pointer.clone();
        let outcome = self.nav.back();
        self.handle_nav_outcome(&outcome, &old_pointer, Vec::new());
        outcome
    }

    pub fn navigate_forward(&mut self) -> NavigationOutcome {
        let old_pointer = self.nav.pointer.clone();
        let outcome = self.nav.forward();
        self.handle_nav_outcome(&outcome, &old_pointer, Vec::new());
        outcome
    }

    pub fn push_modal(&mut self, modal_id: impl Into<String>) {
        self.nav.push_modal(modal_id);
        self.sync_viewport_scope();
        let path = self.scope_path_for_viewport();
        let enr = self.current_nav_enrichment(&path);
        self.events.publish(
            EventKind::NavHistoryChanged,
            None,
            None,
            path,
            BTreeMap::new(),
            enr,
            None,
            None,
        );
        self.pump_all();
    }

    pub fn pop_modal(&mut self) -> Option<String> {
        let popped = self.nav.pop_modal();
        if popped.is_some() {
            self.sync_viewport_scope();
            let path = self.scope_path_for_viewport();
            let enr = self.current_nav_enrichment(&path);
            self.events.publish(
                EventKind::NavHistoryChanged,
                None,
                None,
                path,
                BTreeMap::new(),
                enr,
                None,
                None,
            );
            self.pump_all();
        }
        popped
    }

    fn handle_nav_outcome(
        &mut self,
        outcome: &NavigationOutcome,
        old_pointer: &crate::navigation::ViewportPointer,
        actions: Vec<ActionStmt>,
    ) {
        if self.nav_depth >= 32 {
            return;
        }
        self.nav_depth += 1;
        let old_vp = old_pointer.viewport_id.as_str();
        let old_screen = old_pointer.screen_id.as_str();
        match outcome {
            NavigationOutcome::Transitioned { from, to, trigger } => {
                let mut payload = BTreeMap::new();
                payload.insert(String::from("from"), DslValue::Text(from.clone()));
                payload.insert(String::from("to"), DslValue::Text(to.clone()));
                payload.insert(String::from("trigger"), DslValue::Text(trigger.clone()));

                // 1. Run `old_vp.on_leave` and emit `NavLeft` BEFORE unmounting `old_screen`,
                //    with nav pointer faithfully restored to the exact departing route & route_params!
                let new_pointer = self.nav.pointer.clone();
                let target_vp_seq = new_pointer.viewport_transition_seq;
                let already_leaving = self.leaving_viewport.as_deref() == Some(old_vp);
                if !already_leaving {
                    self.nav.pointer.viewport_id = old_pointer.viewport_id.clone();
                    self.nav.pointer.screen_id = old_pointer.screen_id.clone();
                    self.nav.pointer.active_route = old_pointer.active_route.clone();
                    self.nav.pointer.route_params = old_pointer.route_params.clone();
                    let old_path = ScopePath::new(vec![
                        ScopeKey::runtime(),
                        ScopeKey::application(),
                        ScopeKey::viewport(old_vp),
                    ]);
                    let old_enr = self.current_nav_enrichment(&old_path);
                    let old_nav_vars = old_enr.to_scope_vars();
                    let leave_actions = self
                        .nav
                        .viewports
                        .get(old_vp)
                        .map(|c| c.on_leave.clone())
                        .unwrap_or_default();
                    let prev_leaving = self.leaving_viewport.replace(String::from(old_vp));
                    for act in &leave_actions {
                        if self.nav.pointer.viewport_transition_seq > target_vp_seq {
                            break;
                        }
                        let step_env = self.scopes.build_eval_env(
                            &old_path,
                            &self.bundle.tokens,
                            &old_nav_vars,
                        );
                        let _ = self.execute_action_stmt(act, None, &old_path, &step_env, None, None);
                    }
                    if self.nav.pointer.viewport_transition_seq > target_vp_seq {
                        self.leaving_viewport = prev_leaving;
                        self.nav_depth -= 1;
                        return;
                    }
                    self.events.publish(
                        EventKind::NavLeft,
                        None,
                        None,
                        old_path,
                        payload.clone(),
                        old_enr,
                        None,
                        None,
                    );
                    // Pump departing events while `leaving_viewport` remains armed (defeats NavLeft re-entry recursion!)
                    self.pump_all();
                    self.leaving_viewport = prev_leaving;
                    // If an `on_leave` / `NavLeft` handler triggered a newer viewport redirect, do NOT clobber it!
                    if self.nav.pointer.viewport_transition_seq > target_vp_seq {
                        self.nav_depth -= 1;
                        return;
                    }
                }
                // Preserve any modal_stack mutations performed by `on_leave` / `NavLeft` listeners!
                let live_modals = core::mem::take(&mut self.nav.pointer.modal_stack);
                let live_tc = self.nav.pointer.transition_count.max(new_pointer.transition_count);
                self.nav.pointer = new_pointer;
                self.nav.pointer.modal_stack = live_modals;
                self.nav.pointer.transition_count = live_tc;

                // 2. Mount target screen & synchronize new viewport scope (including same-screen viewport switches!)
                if self.nav.pointer.screen_id != old_screen
                    && self.bundle.screens.contains_key(&self.nav.pointer.screen_id)
                {
                    let next_sc = self.nav.pointer.screen_id.clone();
                    self.load_screen(&next_sc);
                } else if self.nav.pointer.viewport_id != old_vp
                    && self.bundle.screens.contains_key(&self.nav.pointer.screen_id)
                {
                    let cur_sc = self.nav.pointer.screen_id.clone();
                    self.sync_screen_viewport_bindings(&cur_sc);
                }
                self.sync_viewport_scope();
                self.recompute_reactive_bindings();
                let new_path = self.scope_path_for_viewport();
                let enr = self.current_nav_enrichment(&new_path);

                self.events.publish(
                    EventKind::NavEntered,
                    None,
                    None,
                    new_path.clone(),
                    payload.clone(),
                    enr.clone(),
                    None,
                    None,
                );
                self.events.publish(
                    EventKind::BreadcrumbUpdated,
                    None,
                    None,
                    new_path.clone(),
                    payload,
                    enr.clone(),
                    None,
                    None,
                );
                let enter_nav_vars = enr.to_scope_vars();
                let mut enter_actions = actions;
                if let Some(new_cfg) = self.nav.viewports.get(to) {
                    enter_actions.extend(new_cfg.on_enter.clone());
                }
                for act in &enter_actions {
                    if self.nav.pointer.viewport_transition_seq > target_vp_seq {
                        break;
                    }
                    let step_env = self.scopes.build_eval_env(
                        &new_path,
                        &self.bundle.tokens,
                        &enter_nav_vars,
                    );
                    let _ = self.execute_action_stmt(act, None, &new_path, &step_env, None, None);
                }
                self.pump_all();
            }
            NavigationOutcome::BlockedByGuard { from, trigger } => {
                let path = self.scope_path_for_viewport();
                let enr = self.current_nav_enrichment(&path);
                let mut payload = BTreeMap::new();
                payload.insert(String::from("from"), DslValue::Text(from.clone()));
                payload.insert(String::from("trigger"), DslValue::Text(trigger.clone()));
                self.events.publish(
                    EventKind::NavBlocked,
                    None,
                    None,
                    path,
                    payload,
                    enr,
                    None,
                    None,
                );
                self.pump_all();
            }
            _ => {}
        }
        self.nav_depth -= 1;
    }

    pub fn breadcrumbs(&self) -> Vec<BreadcrumbItem> {
        self.nav.compute_breadcrumbs()
    }

    // ========================================================================
    // Deterministic Kinematics, Keyframes & Tick Advancement
    // ========================================================================

    /// Triggers an analytical spring impulse on `entity_id` toward `target_offset`.
    pub fn impulse_spring(&mut self, entity_id: u32, initial_offset: f64, initial_vel: f64) {
        let init_st = SpringState::new(
            Vec3::new(initial_offset, 0.0, 0.0),
            Vec3::new(initial_vel, 0.0, 0.0),
        );
        if let Some(ent) = self.entities.get_mut(&entity_id) {
            if ent.node.spring.is_none() {
                ent.node.spring = Some(SpringBinding::from_preset(SpringPreset::Snappy, init_st));
            } else if let Some(ref mut sb) = ent.node.spring {
                sb.initial = init_st;
            }
            ent.spring_state = Some(init_st);
            ent.spring_elapsed_s = 0.0;
            ent.spring_settled = false;
        }
    }

    /// Advances simulation time by `dt_s`, stepping closed-form 3-branch Spring ODEs,
    /// KeyframeTracks, delayed non-blocking events, and correlation deadlines!
    pub fn tick(&mut self, dt_s: f64) {
        let dt = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.016
        };
        self.events.advance_tick(dt);
        let sim_t = self.events.sim_time_s;

        // 1. Step closed-form 3-branch Spring ODEs (`vux_math::spring_eval_f64`)
        let mut newly_settled = Vec::new();
        for (&id, ent) in &mut self.entities {
            if let Some(sb) = ent.node.spring
                && !ent.spring_settled {
                    ent.spring_elapsed_s += dt;
                    if let Ok(st) = spring_eval_f64(&sb.params, &sb.initial, ent.spring_elapsed_s) {
                        ent.spring_state = Some(st);
                        // Physically apply spring ODE displacement to entity world transform!
                        ent.node.transform.m[0][3] = norm_zero(st.pos.x);
                        ent.node.transform.m[1][3] = norm_zero(st.pos.y);
                        ent.node.transform.m[2][3] = norm_zero(st.pos.z);
                        let pos_norm = abs_f64(st.pos.x).max(abs_f64(st.pos.y)).max(abs_f64(st.pos.z));
                        let vel_norm = abs_f64(st.vel.x).max(abs_f64(st.vel.y)).max(abs_f64(st.vel.z));
                        let settled = pos_norm <= sb.params.eps_pos && vel_norm <= sb.params.eps_vel;
                        if settled {
                            ent.spring_settled = true;
                            newly_settled.push((id, ent.dom_id.clone()));
                        }
                    }
                }
        }
        for (id, dom) in newly_settled {
            let path = self.scope_path_for_entity(id);
            let enr = self.current_nav_enrichment(&path);
            self.events.publish(
                EventKind::SpringSettled,
                Some(id),
                Some(dom),
                path,
                BTreeMap::new(),
                enr,
                None,
                None,
            );
        }

        // 2. Evaluate KeyframeTracks cleanly
        let tracks = self
            .active_compiled_screen()
            .map(|s| s.graph.keyframes.clone())
            .unwrap_or_default();
        for track in &tracks {
            if let Ok(Some(val)) = track.evaluate(sim_t)
                && let Some(ent) = self.entities.get_mut(&track.node_id) {
                    match track.channel {
                        KeyframeChannel::TranslateX => ent.node.transform.m[0][3] = norm_zero(val),
                        KeyframeChannel::TranslateY => ent.node.transform.m[1][3] = norm_zero(val),
                        KeyframeChannel::TranslateZ => ent.node.transform.m[2][3] = norm_zero(val),
                        KeyframeChannel::ScaleUniform => {
                            let sc = val.clamp(0.01, 100.0);
                            ent.node.transform.m[0][0] = sc;
                            ent.node.transform.m[1][1] = sc;
                            ent.node.transform.m[2][2] = sc;
                        }
                        KeyframeChannel::Opacity => {
                            if let PaintStyle::Solid(mut c) = ent.node.material.fill {
                                c.a = val.clamp(0.0, 1.0);
                                ent.node.material.fill = PaintStyle::Solid(c);
                                ent.node.material.opaque = c.a >= 0.999;
                            }
                        }
                        _ => {}
                    }
                }
        }

        // 3. Expire any overdue legacy blocking correlation envelopes
        let _ = self.blocking_bridge.expire_deadlines(self.events.current_tick);

        // 4. Pump all due non-blocking events
        self.pump_all();
    }

    /// Computes a deterministic FIPS 180-4 SHA-256 fingerprint of the entire live RuntimeWorld state!
    pub fn state_sha256(&self) -> [u8; 32] {
        let mut h = Sha256Hasher::new();
        h.update(b"vux-runtime-world/1.0");
        h.update(self.nav.pointer.viewport_id.as_bytes());
        h.update(self.nav.pointer.active_route.as_bytes());
        h.update(&self.nav.pointer.transition_count.to_le_bytes());
        h.update(&self.events.current_tick.to_le_bytes());
        h.update(&self.events.total_dispatched.to_le_bytes());
        let segs = self.contour_segs();
        for &id in &self.entity_order {
            if let Some(e) = self.entities.get(&id) {
                h.update(&e.id.to_le_bytes());
                h.update(e.dom_id.as_bytes());
                h.update(&[u8::from(e.visible), u8::from(e.enabled), u8::from(e.focused)]);
                let (x, y, w, h_v) = e.rect_2d(segs);
                h.update(&norm_zero(x).to_le_bytes());
                h.update(&norm_zero(y).to_le_bytes());
                h.update(&norm_zero(w).to_le_bytes());
                h.update(&norm_zero(h_v).to_le_bytes());
                for c in &e.classes {
                    h.update(c.as_bytes());
                }
            }
        }
        h.finalize()
    }
}

/// Helper to translate a `PrimitiveGeom` in place cleanly.
pub fn translate_primitive_geom(geom: PrimitiveGeom, delta: Vec3) -> PrimitiveGeom {
    match geom {
        PrimitiveGeom::Line(l) => PrimitiveGeom::Line(vux_math::Line3::new(l.p0 + delta, l.p1 + delta)),
        PrimitiveGeom::QuadBezier(q) => PrimitiveGeom::QuadBezier(vux_math::QuadBezier3::new(
            q.p0 + delta,
            q.p1 + delta,
            q.p2 + delta,
        )),
        PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(vux_math::CubicBezier3::new(
            c.p0 + delta,
            c.p1 + delta,
            c.p2 + delta,
            c.p3 + delta,
        )),
        PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(
            vux_math::RationalConicArc3::new(a.p0 + delta, a.p1 + delta, a.p2 + delta, a.w0, a.w1, a.w2),
        ),
        PrimitiveGeom::Superellipse(mut s) => {
            s.center = s.center + delta;
            PrimitiveGeom::Superellipse(s)
        }
        PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
            center: center + delta,
            radius,
        },
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => PrimitiveGeom::RoundedBox {
            center: center + delta,
            half_extents,
            radius,
        },
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => PrimitiveGeom::ExtrudedRoundedRect {
            center: center + delta,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        },
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            half_depth_z,
            fill_rule_evenodd,
        } => PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center: z_center + delta.z,
            half_depth_z,
            fill_rule_evenodd,
        },
        PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
            a: a + delta,
            b: b + delta,
            radius,
        },
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            minor_r,
        } => PrimitiveGeom::Torus {
            center: center + delta,
            normal,
            major_r,
            minor_r,
        },
        PrimitiveGeom::Superquadric {
            center,
            semi_axes,
            eps1,
            eps2,
            leaf_id,
        } => PrimitiveGeom::Superquadric {
            center: center + delta,
            semi_axes,
            eps1,
            eps2,
            leaf_id,
        },
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            thickness,
        } => PrimitiveGeom::QuadPanel {
            corners: [
                corners[0] + delta,
                corners[1] + delta,
                corners[2] + delta,
                corners[3] + delta,
            ],
            corner_radius,
            thickness,
        },
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            hue_rad,
        } => PrimitiveGeom::ColorSlice2D {
            center: center + delta,
            half_extents,
            hue_rad,
        },
    }
}

/// Attaches a `VectorFieldSpec` helper export.
pub fn attach_field_to_entity(world: &mut RuntimeWorld, entity_id: u32, field: VectorFieldSpec) {
    if let Some(ent) = world.entities.get_mut(&entity_id) {
        ent.node.field = Some(field);
    }
}
