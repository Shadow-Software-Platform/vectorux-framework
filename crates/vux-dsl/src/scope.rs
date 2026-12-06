//! 5-Tier Hierarchical Scope System & Contextual Menu Resolution (`VUX-SPEC-08` FR-DSL-09).
//!
//! Runtime scope hierarchy (outermost -> innermost):
//!   0. `ScopeLevel::Runtime`     — VectorUX engine instance (target, wireframe, global commands)
//!   1. `ScopeLevel::Application` — Application shell (auth/session, theme, global nav FSM)
//!   2. `ScopeLevel::Viewport`    — Active viewport pointer (screen, route, route params, camera)
//!   3. `ScopeLevel::Group`       — Logical containers (`panel`, `row`, `col`, `form`, nested)
//!   4. `ScopeLevel::Element`     — Leaf interactive vector construct (`button`, `input`, `sphere`)
//!
//! All data lookups walk innermost -> outermost (`Element -> Group* -> Viewport -> Application -> Runtime`).
//! All contextual menus merge applicable guard-passing items from innermost -> outermost while
//! preserving full scope provenance and hierarchy awareness.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::ast::{
    ActionStmt, ContextMenuItemDef, DslEvalEnv, DslValue, EventHandlerDef, ScopeLevel,
    evaluate_dsl_expr,
};

/// Unique identifier for a scope instance inside the 5-tier hierarchy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeKey {
    pub level: ScopeLevel,
    pub id: String,
}

impl ScopeKey {
    #[inline]
    pub fn new(level: ScopeLevel, id: impl Into<String>) -> Self {
        Self {
            level,
            id: id.into(),
        }
    }

    #[inline]
    pub fn runtime() -> Self {
        Self::new(ScopeLevel::Runtime, "runtime")
    }

    #[inline]
    pub fn application() -> Self {
        Self::new(ScopeLevel::Application, "application")
    }

    #[inline]
    pub fn viewport(id: impl Into<String>) -> Self {
        Self::new(ScopeLevel::Viewport, id)
    }

    #[inline]
    pub fn group(id: impl Into<String>) -> Self {
        Self::new(ScopeLevel::Group, id)
    }

    #[inline]
    pub fn element(id: impl Into<String>) -> Self {
        Self::new(ScopeLevel::Element, id)
    }

    pub fn display_tag(&self) -> String {
        format!("{}:{}", self.level.as_str(), self.id)
    }
}

/// Ordered hierarchy path from `Runtime` (index 0) down to the target scope (last element).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScopePath {
    pub chain: Vec<ScopeKey>,
}

impl ScopePath {
    pub fn new(chain: Vec<ScopeKey>) -> Self {
        Self { chain }
    }

    pub fn root_runtime() -> Self {
        Self {
            chain: vec![ScopeKey::runtime()],
        }
    }

    pub fn leaf(&self) -> Option<&ScopeKey> {
        self.chain.last()
    }

    pub fn format_chain(&self) -> String {
        let mut out = String::new();
        for (i, k) in self.chain.iter().enumerate() {
            if i > 0 {
                out.push_str(" > ");
            }
            out.push_str(&k.display_tag());
        }
        out
    }
}

/// Data, listeners, and contextual menu definitions bound to one scope node.
#[derive(Debug, Clone, Default)]
pub struct ScopeBinding {
    pub values: BTreeMap<String, DslValue>,
    pub menu_items: Vec<ContextMenuItemDef>,
    pub event_handlers: Vec<EventHandlerDef>,
}

/// Provenance entry returned by `inspect_provenance` showing shadowing across scopes.
#[derive(Debug, Clone, PartialEq)]
pub struct ScopeProvenance {
    pub scope: ScopeKey,
    pub value: DslValue,
}

/// Resolved contextual menu item ready for rendering (WebGL2/Desktop/UE) or VM assertion.
#[derive(Debug, Clone)]
pub struct ResolvedContextMenuItem {
    pub id: String,
    pub label: String,
    pub icon: Option<String>,
    pub shortcut: Option<String>,
    pub origin_scope: ScopeLevel,
    pub origin_id: String,
    pub action: Option<ActionStmt>,
}

/// Authoritative 5-tier scoped context store for a `RuntimeWorld`.
#[derive(Debug, Clone, Default)]
pub struct ScopeStore {
    bindings: BTreeMap<ScopeKey, ScopeBinding>,
}

impl ScopeStore {
    pub fn new() -> Self {
        let mut s = Self::default();
        s.ensure_scope(ScopeKey::runtime());
        s.ensure_scope(ScopeKey::application());
        s
    }

    pub fn ensure_scope(&mut self, key: ScopeKey) -> &mut ScopeBinding {
        self.bindings.entry(key).or_default()
    }

    pub fn set_value(&mut self, key: ScopeKey, name: impl Into<String>, value: DslValue) {
        self.ensure_scope(key).values.insert(name.into(), value);
    }

    pub fn add_menu_item(&mut self, key: ScopeKey, item: ContextMenuItemDef) {
        self.ensure_scope(key).menu_items.push(item);
    }

    pub fn add_event_handler(&mut self, key: ScopeKey, handler: EventHandlerDef) {
        self.ensure_scope(key).event_handlers.push(handler);
    }

    pub fn get_binding(&self, key: &ScopeKey) -> Option<&ScopeBinding> {
        self.bindings.get(key)
    }

    pub fn remove_scope(&mut self, key: &ScopeKey) {
        self.bindings.remove(key);
    }

    /// Removes all Element and Group scopes (called cleanly when unmounting a screen).
    pub fn clear_entity_scopes(&mut self) {
        self.bindings
            .retain(|k, _| !matches!(k.level, ScopeLevel::Element | ScopeLevel::Group));
    }

    /// Clears dynamic handlers and menu items on `key` while preserving scope values.
    pub fn clear_handlers_and_menus(&mut self, key: &ScopeKey) {
        if let Some(b) = self.bindings.get_mut(key) {
            b.event_handlers.clear();
            b.menu_items.clear();
        }
    }

    /// Resolves `var_name` walking innermost -> outermost along `path` (supports shadowing).
    pub fn resolve_value(&self, path: &ScopePath, var_name: &str) -> Option<&DslValue> {
        for key in path.chain.iter().rev() {
            if let Some(b) = self.bindings.get(key)
                && let Some(v) = b.values.get(var_name) {
                    return Some(v);
                }
            // Also check wildcard level binding (e.g. `context group { ... }` without specific target)
            let wild = ScopeKey::new(key.level, "*");
            if let Some(b) = self.bindings.get(&wild)
                && let Some(v) = b.values.get(var_name) {
                    return Some(v);
                }
        }
        None
    }

    /// Returns all bindings for `var_name` across the hierarchy (innermost first) for auditing.
    pub fn inspect_provenance(&self, path: &ScopePath, var_name: &str) -> Vec<ScopeProvenance> {
        let mut out = Vec::new();
        for key in path.chain.iter().rev() {
            if let Some(b) = self.bindings.get(key)
                && let Some(v) = b.values.get(var_name) {
                    out.push(ScopeProvenance {
                        scope: key.clone(),
                        value: v.clone(),
                    });
                }
        }
        out
    }

    /// Compiles a merged `DslEvalEnv` by layering outermost -> innermost so inner scopes shadow outer ones.
    pub fn build_eval_env(
        &self,
        path: &ScopePath,
        base_tokens: &BTreeMap<String, DslValue>,
        extra_vars: &BTreeMap<String, DslValue>,
    ) -> DslEvalEnv {
        let mut env = DslEvalEnv {
            tokens: base_tokens.clone(),
            vars: BTreeMap::new(),
        };
        for key in &path.chain {
            let wild = ScopeKey::new(key.level, "*");
            if let Some(b) = self.bindings.get(&wild) {
                for (k, v) in &b.values {
                    env.vars.insert(k.clone(), v.clone());
                }
            }
            if let Some(b) = self.bindings.get(key) {
                for (k, v) in &b.values {
                    env.vars.insert(k.clone(), v.clone());
                }
            }
        }
        for (k, v) in extra_vars {
            env.vars.insert(k.clone(), v.clone());
        }
        env
    }

    /// Merges contextual menu actions across ALL 5 scopes (`Element -> Group* -> Viewport -> Application -> Runtime`),
    /// evaluating every item's `when:` guard against the merged scoped context + navigation enrichment variables!
    pub fn resolve_context_menu(
        &self,
        path: &ScopePath,
        base_tokens: &BTreeMap<String, DslValue>,
        nav_vars: &BTreeMap<String, DslValue>,
    ) -> Vec<ResolvedContextMenuItem> {
        let env = self.build_eval_env(path, base_tokens, nav_vars);
        let mut items = Vec::new();
        let mut seen_ids = Vec::new();

        // Walk innermost (`Element`) -> outermost (`Runtime`) so most-specific actions appear first
        for key in path.chain.iter().rev() {
            let candidates = [key.clone(), ScopeKey::new(key.level, "*")];
            for cand in &candidates {
                if let Some(binding) = self.bindings.get(cand) {
                    for def in &binding.menu_items {
                        if seen_ids.contains(&def.id) {
                            continue;
                        }
                        let allowed = match &def.when_guard {
                            None => true,
                            Some(guard_expr) => evaluate_dsl_expr(guard_expr, &env)
                                .map(|v| v.as_bool())
                                .unwrap_or(false),
                        };
                        if allowed {
                            seen_ids.push(def.id.clone());
                            items.push(ResolvedContextMenuItem {
                                id: def.id.clone(),
                                label: def.label.clone(),
                                icon: def.icon.clone(),
                                shortcut: def.shortcut.clone(),
                                origin_scope: key.level,
                                origin_id: key.id.clone(),
                                action: def.action.clone(),
                            });
                        }
                    }
                }
            }
        }
        items
    }

    /// Returns all event handlers registered at a given scope key plus wildcard for that level.
    pub fn handlers_for_scope(&self, key: &ScopeKey) -> Vec<EventHandlerDef> {
        let mut out = Vec::new();
        if let Some(b) = self.bindings.get(key) {
            out.extend(b.event_handlers.clone());
        }
        let wild = ScopeKey::new(key.level, "*");
        if wild != *key
            && let Some(b) = self.bindings.get(&wild) {
                out.extend(b.event_handlers.clone());
            }
        out
    }
}
