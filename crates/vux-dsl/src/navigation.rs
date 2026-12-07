//! Global Configurable Viewport Navigation State Machine & Event Enrichment Producer
//! (`VUX-SPEC-08` FR-DSL-07 & FR-DSL-08).
//!
//! Capabilities:
//! - Authoritative global `ViewportPointer` tracking the active `ViewportConfig` (screen,
//!   route, extracted route params, camera, viewport dimensions, runtime target, theme,
//!   motion profile, scroll offset, focused entity).
//! - Complete navigation topology: directed transitions, guarded transitions, wildcard global
//!   transitions (`any -> help`), hierarchical parent viewports (auto-computing exact clickable
//!   **breadcrumbs**), modal overlay push/pop stack, and browser-grade `back()`/`forward()`/`replace()`
//!   history (`MAX_NAV_HISTORY = 256`).
//! - Static graph verifier (`verify_navigation_graph`) checking determinism, reachability,
//!   parent acyclicity, and full outgoing transition coverage.
//! - Dedicated `NavigationEventProducer` enriching every `EventEnvelope` with `NavigationEnrichment`
//!   so breadcrumbs and right-click contextual menus stay automatically synchronized with state!

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{Camera3D, MotionProfile, Vec3, Viewport};
use vux_render::RuntimeTarget;

use crate::ast::{
    ActionStmt, ContextMenuItemDef, DslEvalEnv, DslValue, NavTransitionDef, NavigationDecl,
    evaluate_dsl_expr,
};
use crate::scope::ScopePath;

/// Hard cap on browser-style navigation history stack (`NFR-DSL-05`).
pub const MAX_NAV_HISTORY: usize = 256;

/// Complete configuration of a single navigable viewport state.
#[derive(Debug, Clone)]
pub struct ViewportConfig {
    pub id: String,
    pub title: String,
    pub route: String,
    pub screen_id: String,
    pub parent_viewport: Option<String>,
    pub design_viewport: Viewport,
    pub target: RuntimeTarget,
    pub theme: String,
    pub motion_profile: MotionProfile,
    pub camera: Camera3D,
    pub transitions: Vec<NavTransitionDef>,
    pub context_menu: Vec<ContextMenuItemDef>,
    pub provides: BTreeMap<String, DslValue>,
    pub on_enter: Vec<ActionStmt>,
    pub on_leave: Vec<ActionStmt>,
}

impl ViewportConfig {
    pub fn minimal(id: impl Into<String>, title: impl Into<String>, screen_id: impl Into<String>) -> Self {
        let id_s = id.into();
        let route = format!("/{}", id_s);
        Self {
            id: id_s,
            title: title.into(),
            route,
            screen_id: screen_id.into(),
            parent_viewport: None,
            design_viewport: Viewport {
                width: 1280,
                height: 720,
                dpi_scale: 1.0,
                bit_depth: 8,
            },
            target: RuntimeTarget::AppUi,
            theme: String::from("default"),
            motion_profile: MotionProfile::Full,
            camera: Camera3D {
                eye: Vec3::new(0.0, 0.0, 36.0),
                target: Vec3::ZERO,
                up: Vec3::Y,
                fov_y_rad: 42.0 * (vux_math::PI / 180.0),
                z_near: 0.1,
                z_far: 500.0,
                zoom: 1.0,
                orthographic: true,
            },
            transitions: Vec::new(),
            context_menu: Vec::new(),
            provides: BTreeMap::new(),
            on_enter: Vec::new(),
            on_leave: Vec::new(),
        }
    }
}

/// Live global pointer referencing the user's active viewport configuration & runtime pose.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewportPointer {
    pub viewport_id: String,
    pub screen_id: String,
    pub active_route: String,
    pub route_params: BTreeMap<String, String>,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub focused_entity: Option<String>,
    pub modal_stack: Vec<String>,
    pub transition_count: u64,
    /// Monotonically increments ONLY on viewport transitions (`goto_viewport`/`back`/`forward`),
    /// NOT on `push_modal`/`pop_modal`, so modal changes inside `on_leave` never abort transitions.
    pub viewport_transition_seq: u64,
}

/// Single breadcrumb entry derived deterministically from the hierarchical viewport parent chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreadcrumbItem {
    pub viewport_id: String,
    pub label: String,
    pub route: String,
    pub is_current: bool,
}

/// An outgoing navigation transition currently available from the active viewport state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableNavigation {
    pub trigger: String,
    pub target: String,
    pub is_global: bool,
    pub guard_satisfied: bool,
}

/// Navigational enrichment payload automatically attached to EVERY event by `NavigationEventProducer`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NavigationEnrichment {
    pub current_viewport_id: String,
    pub current_title: String,
    pub current_screen_id: String,
    pub current_route: String,
    pub route_params: BTreeMap<String, String>,
    pub breadcrumbs: Vec<BreadcrumbItem>,
    pub available_navigations: Vec<AvailableNavigation>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub modal_depth: usize,
    pub active_modal: Option<String>,
    pub active_scope_chain: String,
}

impl NavigationEnrichment {
    /// Exposes navigational state as scoped variables (`nav.viewport`, `nav.route`, `nav.can_back`,
    /// `nav.modal_depth`, plus all `:param` route params) for `when:` guards in context menus & handlers!
    pub fn to_scope_vars(&self) -> BTreeMap<String, DslValue> {
        let mut vars = BTreeMap::new();
        vars.insert(
            String::from("nav.viewport"),
            DslValue::Text(self.current_viewport_id.clone()),
        );
        vars.insert(
            String::from("viewport"),
            DslValue::Text(self.current_viewport_id.clone()),
        );
        vars.insert(
            String::from("nav.route"),
            DslValue::Text(self.current_route.clone()),
        );
        vars.insert(
            String::from("nav.title"),
            DslValue::Text(self.current_title.clone()),
        );
        vars.insert(String::from("nav.can_back"), DslValue::Bool(self.can_go_back));
        vars.insert(
            String::from("nav.can_forward"),
            DslValue::Bool(self.can_go_forward),
        );
        vars.insert(
            String::from("nav.modal_depth"),
            DslValue::Number(self.modal_depth as f64),
        );
        vars.insert(
            String::from("nav.breadcrumb_depth"),
            DslValue::Number(self.breadcrumbs.len() as f64),
        );
        for (k, v) in &self.route_params {
            vars.insert(format!("route.{}", k), DslValue::Text(v.clone()));
            vars.insert(k.clone(), DslValue::Text(v.clone()));
        }
        vars
    }
}

/// History entry for browser-grade Back / Forward traversal.
#[derive(Debug, Clone, PartialEq)]
struct HistoryEntry {
    viewport_id: String,
    route: String,
    route_params: BTreeMap<String, String>,
}

/// Static graph verification report for `GlobalNavigationFsm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationGraphAudit {
    pub total_viewports: usize,
    pub reachable_viewports: usize,
    pub unreachable_viewports: Vec<String>,
    pub dead_end_viewports: Vec<String>,
    pub dangling_targets: Vec<String>,
    pub non_deterministic_triggers: Vec<String>,
    pub parent_cycle_detected: bool,
    pub total_transitions: usize,
    pub valid: bool,
}

/// Result of attempting a navigation transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationOutcome {
    Transitioned {
        from: String,
        to: String,
        trigger: String,
    },
    BlockedByGuard {
        from: String,
        trigger: String,
    },
    UnknownTrigger {
        from: String,
        trigger: String,
    },
    UnknownViewport {
        target: String,
    },
    HistoryBoundary {
        direction: &'static str,
    },
}

/// Authoritative Global Configurable Viewport Navigation State Machine.
#[derive(Debug, Clone)]
pub struct GlobalNavigationFsm {
    pub id: String,
    pub initial_viewport: String,
    pub viewports: BTreeMap<String, ViewportConfig>,
    pub global_transitions: Vec<NavTransitionDef>,
    pub pointer: ViewportPointer,
    history: Vec<HistoryEntry>,
    history_cursor: usize,
}

impl GlobalNavigationFsm {
    /// Builds a `GlobalNavigationFsm` directly from a parsed `NavigationDecl` and evaluation environment.
    pub fn from_decl(
        decl: &NavigationDecl,
        env: &DslEvalEnv,
        default_screen_id: &str,
    ) -> Self {
        let mut viewports = BTreeMap::new();
        let mut first_id: Option<String> = None;

        for vp in &decl.viewports {
            if first_id.is_none() {
                first_id = Some(vp.id.clone());
            }
            let mut cfg = ViewportConfig::minimal(&vp.id, &vp.id, default_screen_id);
            for p in vp.header_props.iter().chain(vp.props.iter()) {
                let val = evaluate_dsl_expr(&p.value, env).unwrap_or(DslValue::Null);
                match p.key.as_str() {
                    "title" => {
                        if let Some(s) = val.as_str() {
                            cfg.title = String::from(s);
                        }
                    }
                    "route" => {
                        if let Some(s) = val.as_str() {
                            cfg.route = String::from(s);
                        }
                    }
                    "screen" => {
                        if let Some(s) = val.as_str() {
                            cfg.screen_id = String::from(s);
                        }
                    }
                    "parent" => {
                        if let Some(s) = val.as_str() {
                            cfg.parent_viewport = Some(String::from(s));
                        }
                    }
                    "theme" => {
                        if let Some(s) = val.as_str() {
                            cfg.theme = String::from(s);
                        }
                    }
                    "target" => {
                        if let Some(s) = val.as_str()
                            && let Some(rt) = RuntimeTarget::from_name(s) {
                                cfg.target = rt;
                            }
                    }
                    "viewport" => {
                        if let DslValue::Vec2([w, h]) = val {
                            cfg.design_viewport.width = w.clamp(16.0, 7680.0) as u32;
                            cfg.design_viewport.height = h.clamp(16.0, 4320.0) as u32;
                        }
                    }
                    "motion_profile" => {
                        if let Some(s) = val.as_str() {
                            cfg.motion_profile = match s {
                                "still" => MotionProfile::Still,
                                "reduce" => MotionProfile::Reduce,
                                _ => MotionProfile::Full,
                            };
                        }
                    }
                    _ => {}
                }
            }
            for pr in &vp.provides {
                if let Ok(v) = evaluate_dsl_expr(&pr.value, env) {
                    cfg.provides.insert(pr.key.clone(), v);
                }
            }
            cfg.transitions = vp.transitions.clone();
            cfg.context_menu = vp.context_menu.clone();
            cfg.on_enter = vp.on_enter.clone();
            cfg.on_leave = vp.on_leave.clone();
            viewports.insert(vp.id.clone(), cfg);
        }

        let initial = decl
            .initial_viewport
            .clone()
            .filter(|id| viewports.contains_key(id))
            .or(first_id)
            .unwrap_or_else(|| String::from("root"));

        if !viewports.contains_key(&initial) {
            viewports.insert(
                initial.clone(),
                ViewportConfig::minimal(&initial, &initial, default_screen_id),
            );
        }

        let init_cfg = viewports.get(&initial).expect("initial viewport present");
        let pointer = ViewportPointer {
            viewport_id: initial.clone(),
            screen_id: init_cfg.screen_id.clone(),
            active_route: init_cfg.route.clone(),
            route_params: BTreeMap::new(),
            scroll_x: 0.0,
            scroll_y: 0.0,
            focused_entity: None,
            modal_stack: Vec::new(),
            transition_count: 0,
            viewport_transition_seq: 0,
        };
        let history = vec![HistoryEntry {
            viewport_id: initial.clone(),
            route: init_cfg.route.clone(),
            route_params: BTreeMap::new(),
        }];

        Self {
            id: decl.id.clone(),
            initial_viewport: initial,
            viewports,
            global_transitions: decl.global_transitions.clone(),
            pointer,
            history,
            history_cursor: 0,
        }
    }

    /// Creates a minimal default single-viewport FSM when a `.vuxdsl` has no explicit `navigation` block.
    pub fn single_screen(screen_id: impl Into<String>, title: impl Into<String>) -> Self {
        let sid = screen_id.into();
        let cfg = ViewportConfig::minimal(&sid, title, &sid);
        let mut viewports = BTreeMap::new();
        let route = cfg.route.clone();
        viewports.insert(sid.clone(), cfg);
        Self {
            id: String::from("default_nav"),
            initial_viewport: sid.clone(),
            viewports,
            global_transitions: Vec::new(),
            pointer: ViewportPointer {
                viewport_id: sid.clone(),
                screen_id: sid.clone(),
                active_route: route.clone(),
                route_params: BTreeMap::new(),
                scroll_x: 0.0,
                scroll_y: 0.0,
                focused_entity: None,
                modal_stack: Vec::new(),
                transition_count: 0,
                viewport_transition_seq: 0,
            },
            history: vec![HistoryEntry {
                viewport_id: sid,
                route,
                route_params: BTreeMap::new(),
            }],
            history_cursor: 0,
        }
    }

    /// Registers or updates a viewport configuration dynamically at runtime.
    pub fn register_viewport(&mut self, cfg: ViewportConfig) {
        self.viewports.insert(cfg.id.clone(), cfg);
    }

    /// Returns a reference to the currently active `ViewportConfig`.
    pub fn current_config(&self) -> Option<&ViewportConfig> {
        self.viewports.get(&self.pointer.viewport_id)
    }

    /// Computes exact ordered breadcrumbs (Root -> ... -> Current Viewport) with cycle guard.
    pub fn compute_breadcrumbs(&self) -> Vec<BreadcrumbItem> {
        let mut rev = Vec::new();
        let mut visited = BTreeSet::new();
        let mut cur_id = Some(self.pointer.viewport_id.clone());
        while let Some(id) = cur_id {
            if !visited.insert(id.clone()) {
                break;
            }
            if let Some(cfg) = self.viewports.get(&id) {
                let is_cur = id == self.pointer.viewport_id;
                rev.push(BreadcrumbItem {
                    viewport_id: cfg.id.clone(),
                    label: cfg.title.clone(),
                    route: if is_cur {
                        self.pointer.active_route.clone()
                    } else {
                        cfg.route.clone()
                    },
                    is_current: is_cur,
                });
                cur_id = cfg.parent_viewport.clone();
            } else {
                break;
            }
        }
        rev.reverse();
        rev
    }

    /// Lists all outgoing transitions from the active viewport (including wildcard global transitions)
    /// annotated with live guard satisfaction.
    pub fn available_navigations(&self, env: &DslEvalEnv) -> Vec<AvailableNavigation> {
        let mut out = Vec::new();
        if let Some(cfg) = self.current_config() {
            for tr in &cfg.transitions {
                let ok = tr
                    .guard
                    .as_ref()
                    .map(|g| evaluate_dsl_expr(g, env).map(|v| v.as_bool()).unwrap_or(false))
                    .unwrap_or(true);
                out.push(AvailableNavigation {
                    trigger: tr.trigger.clone(),
                    target: tr.target.clone(),
                    is_global: false,
                    guard_satisfied: ok,
                });
            }
        }
        for tr in &self.global_transitions {
            let ok = tr
                .guard
                .as_ref()
                .map(|g| evaluate_dsl_expr(g, env).map(|v| v.as_bool()).unwrap_or(false))
                .unwrap_or(true);
            out.push(AvailableNavigation {
                trigger: tr.trigger.clone(),
                target: tr.target.clone(),
                is_global: true,
                guard_satisfied: ok,
            });
        }
        out
    }

    /// Produces a complete `NavigationEnrichment` snapshot for attaching to any `EventEnvelope`.
    pub fn produce_enrichment(
        &self,
        env: &DslEvalEnv,
        scope_path: &ScopePath,
    ) -> NavigationEnrichment {
        let title = self
            .current_config()
            .map(|c| c.title.clone())
            .unwrap_or_else(|| self.pointer.viewport_id.clone());
        NavigationEnrichment {
            current_viewport_id: self.pointer.viewport_id.clone(),
            current_title: title,
            current_screen_id: self.pointer.screen_id.clone(),
            current_route: self.pointer.active_route.clone(),
            route_params: self.pointer.route_params.clone(),
            breadcrumbs: self.compute_breadcrumbs(),
            available_navigations: self.available_navigations(env),
            can_go_back: self.can_go_back(),
            can_go_forward: self.can_go_forward(),
            modal_depth: self.pointer.modal_stack.len(),
            active_modal: self.pointer.modal_stack.last().cloned(),
            active_scope_chain: scope_path.format_chain(),
        }
    }

    #[inline]
    pub fn can_go_back(&self) -> bool {
        self.history_cursor > 0
    }

    #[inline]
    pub fn can_go_forward(&self) -> bool {
        self.history_cursor + 1 < self.history.len()
    }

    /// Fires a named navigation trigger (or direct target viewport name if no explicit trigger matches).
    pub fn trigger(
        &mut self,
        trigger_name: &str,
        env: &DslEvalEnv,
    ) -> (NavigationOutcome, Vec<ActionStmt>) {
        let from = self.pointer.viewport_id.clone();

        // Check viewport-local transitions first, then global wildcard transitions
        let mut matched: Option<NavTransitionDef> = None;
        let mut blocked = false;
        if let Some(cfg) = self.viewports.get(&from) {
            for tr in &cfg.transitions {
                if tr.trigger == trigger_name {
                    let ok = tr
                        .guard
                        .as_ref()
                        .map(|g| evaluate_dsl_expr(g, env).map(|v| v.as_bool()).unwrap_or(false))
                        .unwrap_or(true);
                    if ok {
                        matched = Some(tr.clone());
                        break;
                    } else {
                        blocked = true;
                    }
                }
            }
        }
        if matched.is_none() {
            for tr in &self.global_transitions {
                if tr.trigger == trigger_name {
                    let ok = tr
                        .guard
                        .as_ref()
                        .map(|g| evaluate_dsl_expr(g, env).map(|v| v.as_bool()).unwrap_or(false))
                        .unwrap_or(true);
                    if ok {
                        matched = Some(tr.clone());
                        break;
                    } else {
                        blocked = true;
                    }
                }
            }
        }

        if let Some(tr) = matched {
            if tr.target == "back()" {
                let outcome = self.back();
                return (outcome, tr.actions);
            }
            if tr.target == "forward()" {
                let outcome = self.forward();
                return (outcome, tr.actions);
            }
            let outcome = self.goto_viewport(&tr.target, BTreeMap::new(), None, trigger_name);
            return (outcome, tr.actions);
        }

        if blocked {
            return (
                NavigationOutcome::BlockedByGuard {
                    from,
                    trigger: String::from(trigger_name),
                },
                Vec::new(),
            );
        }

        // Direct jump if `trigger_name` is itself a registered viewport ID (e.g. `navigate(settings)`)
        if self.viewports.contains_key(trigger_name) {
            let outcome = self.goto_viewport(trigger_name, BTreeMap::new(), None, trigger_name);
            return (outcome, Vec::new());
        }

        (
            NavigationOutcome::UnknownTrigger {
                from,
                trigger: String::from(trigger_name),
            },
            Vec::new(),
        )
    }

    /// Navigates directly to a named viewport with optional route params & route override.
    pub fn goto_viewport(
        &mut self,
        target_id: &str,
        params: BTreeMap<String, String>,
        route_override: Option<String>,
        trigger: &str,
    ) -> NavigationOutcome {
        let Some(cfg) = self.viewports.get(target_id).cloned() else {
            return NavigationOutcome::UnknownViewport {
                target: String::from(target_id),
            };
        };
        let from = self.pointer.viewport_id.clone();
        let active_route = route_override.unwrap_or_else(|| materialize_route(&cfg.route, &params));
        self.pointer.viewport_id = cfg.id.clone();
        self.pointer.screen_id = cfg.screen_id.clone();
        self.pointer.active_route = active_route.clone();
        self.pointer.route_params = params.clone();
        self.pointer.scroll_x = 0.0;
        self.pointer.scroll_y = 0.0;
        self.pointer.transition_count = self.pointer.transition_count.saturating_add(1);
        self.pointer.viewport_transition_seq = self.pointer.viewport_transition_seq.saturating_add(1);

        // Truncate forward stack & push new history entry (bounded by MAX_NAV_HISTORY)
        if self.history_cursor + 1 < self.history.len() {
            self.history.truncate(self.history_cursor + 1);
        }
        if self.history.len() >= MAX_NAV_HISTORY {
            self.history.remove(0);
            self.history_cursor = self.history_cursor.saturating_sub(1);
        }
        self.history.push(HistoryEntry {
            viewport_id: cfg.id.clone(),
            route: active_route,
            route_params: params,
        });
        self.history_cursor = self.history.len() - 1;

        NavigationOutcome::Transitioned {
            from,
            to: cfg.id,
            trigger: String::from(trigger),
        }
    }

    /// Deep-link route navigation matching parameterized patterns (e.g., `/dashboard/:id`).
    pub fn navigate_route(&mut self, path: &str) -> NavigationOutcome {
        let clean = path.split('?').next().unwrap_or(path);
        let mut query_params = BTreeMap::new();
        if let Some(q) = path.split('?').nth(1) {
            for pair in q.split('&') {
                if let Some((k, v)) = pair.split_once('=')
                    && !k.is_empty() {
                        query_params.insert(String::from(k), String::from(v));
                    }
            }
        }
        let mut best_match: Option<(String, BTreeMap<String, String>, usize)> = None;
        for (id, cfg) in &self.viewports {
            if let Some((mut params, static_score)) = match_route_pattern(&cfg.route, clean) {
                for (k, v) in &query_params {
                    params.entry(k.clone()).or_insert_with(|| v.clone());
                }
                let better = match &best_match {
                    None => true,
                    Some((_, _, best_score)) => static_score > *best_score,
                };
                if better {
                    best_match = Some((id.clone(), params, static_score));
                }
            }
        }
        if let Some((vp_id, params, _)) = best_match {
            self.goto_viewport(&vp_id, params, Some(String::from(path)), "route")
        } else {
            NavigationOutcome::UnknownViewport {
                target: String::from(path),
            }
        }
    }

    /// Navigates by clicking a breadcrumb index (0 = root).
    pub fn click_breadcrumb(&mut self, index: usize) -> NavigationOutcome {
        let crumbs = self.compute_breadcrumbs();
        if let Some(crumb) = crumbs.get(index) {
            self.goto_viewport(&crumb.viewport_id, BTreeMap::new(), None, "breadcrumb")
        } else {
            NavigationOutcome::UnknownViewport {
                target: format!("breadcrumb[{}]", index),
            }
        }
    }

    /// Navigates backward in viewport history.
    pub fn back(&mut self) -> NavigationOutcome {
        if self.history_cursor == 0 {
            return NavigationOutcome::HistoryBoundary { direction: "back" };
        }
        let from = self.pointer.viewport_id.clone();
        self.history_cursor -= 1;
        let entry = self.history[self.history_cursor].clone();
        if let Some(cfg) = self.viewports.get(&entry.viewport_id) {
            self.pointer.viewport_id = cfg.id.clone();
            self.pointer.screen_id = cfg.screen_id.clone();
            self.pointer.active_route = entry.route;
            self.pointer.route_params = entry.route_params;
            self.pointer.transition_count = self.pointer.transition_count.saturating_add(1);
            self.pointer.viewport_transition_seq =
                self.pointer.viewport_transition_seq.saturating_add(1);
            NavigationOutcome::Transitioned {
                from,
                to: cfg.id.clone(),
                trigger: String::from("back()"),
            }
        } else {
            NavigationOutcome::UnknownViewport {
                target: entry.viewport_id,
            }
        }
    }

    /// Navigates forward in viewport history.
    pub fn forward(&mut self) -> NavigationOutcome {
        if self.history_cursor + 1 >= self.history.len() {
            return NavigationOutcome::HistoryBoundary {
                direction: "forward",
            };
        }
        let from = self.pointer.viewport_id.clone();
        self.history_cursor += 1;
        let entry = self.history[self.history_cursor].clone();
        if let Some(cfg) = self.viewports.get(&entry.viewport_id) {
            self.pointer.viewport_id = cfg.id.clone();
            self.pointer.screen_id = cfg.screen_id.clone();
            self.pointer.active_route = entry.route;
            self.pointer.route_params = entry.route_params;
            self.pointer.transition_count = self.pointer.transition_count.saturating_add(1);
            self.pointer.viewport_transition_seq =
                self.pointer.viewport_transition_seq.saturating_add(1);
            NavigationOutcome::Transitioned {
                from,
                to: cfg.id.clone(),
                trigger: String::from("forward()"),
            }
        } else {
            NavigationOutcome::UnknownViewport {
                target: entry.viewport_id,
            }
        }
    }

    /// Pushes a modal overlay viewport while preserving the underlying viewport pointer.
    pub fn push_modal(&mut self, modal_id: impl Into<String>) {
        self.pointer.modal_stack.push(modal_id.into());
        self.pointer.transition_count = self.pointer.transition_count.saturating_add(1);
    }

    /// Pops the topmost modal overlay if any.
    pub fn pop_modal(&mut self) -> Option<String> {
        let popped = self.pointer.modal_stack.pop();
        if popped.is_some() {
            self.pointer.transition_count = self.pointer.transition_count.saturating_add(1);
        }
        popped
    }

    /// Runs static reachability, parent-acyclicity, and determinism verification across the entire navigation graph.
    pub fn verify_navigation_graph(&self) -> NavigationGraphAudit {
        let mut reachable = BTreeSet::new();
        let mut queue = vec![self.initial_viewport.clone()];
        let mut total_transitions = self.global_transitions.len();

        while let Some(cur) = queue.pop() {
            if !reachable.insert(cur.clone()) {
                continue;
            }
            if let Some(cfg) = self.viewports.get(&cur) {
                for tr in &cfg.transitions {
                    if self.viewports.contains_key(&tr.target) && !reachable.contains(&tr.target) {
                        queue.push(tr.target.clone());
                    }
                }
                if let Some(ref p) = cfg.parent_viewport
                    && self.viewports.contains_key(p) && !reachable.contains(p) {
                        queue.push(p.clone());
                    }
            }
            for gtr in &self.global_transitions {
                if self.viewports.contains_key(&gtr.target) && !reachable.contains(&gtr.target) {
                    queue.push(gtr.target.clone());
                }
            }
        }

        let mut unreachable = Vec::new();
        let mut dead_ends = Vec::new();
        let mut dangling = Vec::new();
        let mut non_det = Vec::new();
        let mut parent_cycle = false;

        for gtr in &self.global_transitions {
            if gtr.target != "back()"
                && gtr.target != "forward()"
                && !self.viewports.contains_key(&gtr.target)
            {
                dangling.push(format!("*->{}", gtr.target));
            }
        }

        for (id, cfg) in &self.viewports {
            total_transitions += cfg.transitions.len();
            if !reachable.contains(id) {
                unreachable.push(id.clone());
            }
            if cfg.transitions.is_empty()
                && self.global_transitions.is_empty()
                && cfg.parent_viewport.is_none()
                && self.viewports.len() > 1
            {
                dead_ends.push(id.clone());
            }
            // Check duplicate unguarded triggers & dangling target viewports
            let mut seen_unguarded = BTreeSet::new();
            for tr in &cfg.transitions {
                if tr.target != "back()"
                    && tr.target != "forward()"
                    && !self.viewports.contains_key(&tr.target)
                {
                    dangling.push(format!("{}->{}", id, tr.target));
                }
                if tr.guard.is_none() && !seen_unguarded.insert(tr.trigger.clone()) {
                    non_det.push(format!("{}:{}", id, tr.trigger));
                }
            }
            // Check parent cycle
            let mut visited = BTreeSet::new();
            let mut pcur = cfg.parent_viewport.clone();
            while let Some(pid) = pcur {
                if pid == *id || !visited.insert(pid.clone()) {
                    parent_cycle = true;
                    break;
                }
                pcur = self
                    .viewports
                    .get(&pid)
                    .and_then(|c| c.parent_viewport.clone());
            }
        }

        let valid = unreachable.is_empty()
            && dangling.is_empty()
            && non_det.is_empty()
            && !parent_cycle;
        NavigationGraphAudit {
            total_viewports: self.viewports.len(),
            reachable_viewports: reachable.len(),
            unreachable_viewports: unreachable,
            dead_end_viewports: dead_ends,
            dangling_targets: dangling,
            non_deterministic_triggers: non_det,
            parent_cycle_detected: parent_cycle,
            total_transitions,
            valid,
        }
    }

    /// Serializes the full navigation history stack and cursor compactly (`cursor|vp0,vp1,...`)
    /// for cross-frame persistence in stateless WASM32 `.bss` slots.
    pub fn serialize_history_compact(&self) -> String {
        let mut out = format!("{}|", self.history_cursor);
        for (i, entry) in self.history.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&entry.viewport_id);
        }
        out
    }

    /// Restores full navigation history stack and active viewport pointer from `serialize_history_compact`.
    pub fn restore_history_compact(&mut self, compact: &str) -> bool {
        let Some((cur_s, list_s)) = compact.split_once('|') else {
            return false;
        };
        let Ok(cursor) = cur_s.parse::<usize>() else {
            return false;
        };
        let mut entries = Vec::new();
        for vp_id in list_s.split(',') {
            if vp_id.is_empty() {
                continue;
            }
            if let Some(cfg) = self.viewports.get(vp_id) {
                entries.push(HistoryEntry {
                    viewport_id: cfg.id.clone(),
                    route: cfg.route.clone(),
                    route_params: BTreeMap::new(),
                });
            }
        }
        if entries.is_empty() {
            return false;
        }
        let clamped_cur = cursor.min(entries.len() - 1);
        let active_vp = entries[clamped_cur].viewport_id.clone();
        let Some(cfg) = self.viewports.get(&active_vp).cloned() else {
            return false;
        };
        self.history = entries;
        self.history_cursor = clamped_cur;
        self.pointer.viewport_id = cfg.id;
        self.pointer.screen_id = cfg.screen_id;
        self.pointer.active_route = cfg.route;
        self.pointer.route_params.clear();
        true
    }
}

fn match_route_pattern(
    pattern: &str,
    actual: &str,
) -> Option<(BTreeMap<String, String>, usize)> {
    let p_segs: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let a_segs: Vec<&str> = actual.split('/').filter(|s| !s.is_empty()).collect();
    if p_segs.len() != a_segs.len() {
        return None;
    }
    let mut params = BTreeMap::new();
    let mut static_matches = 0usize;
    for (p, a) in p_segs.iter().zip(a_segs.iter()) {
        if let Some(key) = p.strip_prefix(':') {
            params.insert(String::from(key), String::from(*a));
        } else if p == a {
            static_matches += 1;
        } else {
            return None;
        }
    }
    Some((params, static_matches))
}

fn materialize_route(pattern: &str, params: &BTreeMap<String, String>) -> String {
    if params.is_empty() {
        return String::from(pattern);
    }
    let mut out = String::new();
    for seg in pattern.split('/') {
        if seg.is_empty() {
            continue;
        }
        out.push('/');
        if let Some(key) = seg.strip_prefix(':') {
            if let Some(v) = params.get(key) {
                out.push_str(v);
            } else {
                out.push_str(seg);
            }
        } else {
            out.push_str(seg);
        }
    }
    if out.is_empty() {
        String::from("/")
    } else {
        out
    }
}
