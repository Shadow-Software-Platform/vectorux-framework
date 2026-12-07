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

    pub fn has_value(&self, key: &ScopeKey, name: &str) -> bool {
        self.bindings
            .get(key)
            .is_some_and(|b| b.values.contains_key(name))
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

    /// Removes per-entity Element and Group scopes (preserving declared `*` wildcard tier contexts)
    /// when unmounting/switching a screen so revisiting a screen never duplicates entity handlers/menus.
    pub fn clear_entity_scopes(&mut self) {
        self.bindings
            .retain(|k, _| k.id == "*" || !matches!(k.level, ScopeLevel::Element | ScopeLevel::Group));
    }

    /// Clears dynamic handlers and menu items on `key` while preserving scope values.
    pub fn clear_handlers_and_menus(&mut self, key: &ScopeKey) {
        if let Some(b) = self.bindings.get_mut(key) {
            b.event_handlers.clear();
            b.menu_items.clear();
        }
    }

    /// Resolves `var_name` walking innermost -> outermost along `path` (supports shadowing).
    /// Applies wildcard `ScopeKey(level, "*")` strictly ONCE per `ScopeLevel` tier (outermost entry of
    /// that tier run) so nested `Group` containers never let `Group("*")` shadow an explicit outer `Group`!
    pub fn resolve_value(&self, path: &ScopePath, var_name: &str) -> Option<&DslValue> {
        let len = path.chain.len();
        for rev_i in (0..len).rev() {
            let key = &path.chain[rev_i];
            if key.id != "*"
                && let Some(b) = self.bindings.get(key)
                && let Some(v) = b.values.get(var_name)
            {
                return Some(v);
            }
            let is_outermost_of_tier = rev_i == 0 || path.chain[rev_i - 1].level != key.level;
            if is_outermost_of_tier {
                let wild = ScopeKey::new(key.level, "*");
                if let Some(b) = self.bindings.get(&wild)
                    && let Some(v) = b.values.get(var_name)
                {
                    return Some(v);
                }
            }
        }
        None
    }

    /// Returns all bindings for `var_name` across the hierarchy (innermost first, including tier wildcards once per tier).
    pub fn inspect_provenance(&self, path: &ScopePath, var_name: &str) -> Vec<ScopeProvenance> {
        let mut out = Vec::new();
        let len = path.chain.len();
        for rev_i in (0..len).rev() {
            let key = &path.chain[rev_i];
            if key.id != "*"
                && let Some(b) = self.bindings.get(key)
                && let Some(v) = b.values.get(var_name)
            {
                out.push(ScopeProvenance {
                    scope: key.clone(),
                    value: v.clone(),
                });
            }
            let is_outermost_of_tier = rev_i == 0 || path.chain[rev_i - 1].level != key.level;
            if is_outermost_of_tier {
                let wild = ScopeKey::new(key.level, "*");
                if let Some(b) = self.bindings.get(&wild)
                    && let Some(v) = b.values.get(var_name)
                {
                    out.push(ScopeProvenance {
                        scope: wild,
                        value: v.clone(),
                    });
                }
            }
        }
        out
    }

    /// Compiles a merged `DslEvalEnv` by layering outermost -> innermost so inner scopes shadow outer ones.
    /// Applies tier wildcard `ScopeKey(level, "*")` strictly ONCE when entering each `ScopeLevel` tier.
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
        let mut prev_level: Option<ScopeLevel> = None;
        for key in &path.chain {
            if prev_level != Some(key.level) {
                let wild = ScopeKey::new(key.level, "*");
                if let Some(b) = self.bindings.get(&wild) {
                    for (k, v) in &b.values {
                        env.vars.insert(k.clone(), v.clone());
                    }
                }
                prev_level = Some(key.level);
            }
            if key.id != "*"
                && let Some(b) = self.bindings.get(key)
            {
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

        // Walk innermost (`Element`) -> outermost (`Runtime`) with tier wildcards strictly at tier boundary
        let len = path.chain.len();
        for rev_i in (0..len).rev() {
            let key = &path.chain[rev_i];
            let is_outermost_of_tier = rev_i == 0 || path.chain[rev_i - 1].level != key.level;
            let mut candidates: Vec<ScopeKey> = Vec::with_capacity(2);
            if key.id != "*" {
                candidates.push(key.clone());
            }
            if is_outermost_of_tier {
                candidates.push(ScopeKey::new(key.level, "*"));
            }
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
                                origin_id: cand.id.clone(),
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
