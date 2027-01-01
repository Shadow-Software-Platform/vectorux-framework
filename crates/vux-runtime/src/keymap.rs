//! Platform-Aware Keyboard Shortcut (`KeyMap`) & Dynamic OS Cursor Hints (`VUX-SPEC-10`, `ADR-23`).

use serde::{Deserialize, Serialize};

/// Pure semantic cursor hint resolved from hit-tested pure-vector widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CursorHint {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    ColResize,
    RowResize,
    NotAllowed,
}

/// Platform-normalized keyboard modifier flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
        super_key: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        shift: false,
        alt: false,
        super_key: false,
    };
    pub const SHIFT: Self = Self {
        ctrl: false,
        shift: true,
        alt: false,
        super_key: false,
    };
    pub const ALT: Self = Self {
        ctrl: false,
        shift: false,
        alt: true,
        super_key: false,
    };

    /// Platform primary command modifier (`Super`/Cmd on macOS, `Ctrl` on Windows/Linux).
    pub fn primary_active(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.super_key
        } else {
            self.ctrl
        }
    }

    /// True if either `Ctrl` or `Super` is active (without AltGr ambiguity).
    pub fn any_command(&self) -> bool {
        self.super_key || (self.ctrl && !self.alt)
    }

    pub fn primary() -> Self {
        if cfg!(target_os = "macos") {
            Self {
                super_key: true,
                ..Self::NONE
            }
        } else {
            Self {
                ctrl: true,
                ..Self::NONE
            }
        }
    }

    pub fn primary_shift() -> Self {
        let mut m = Self::primary();
        m.shift = true;
        m
    }
}

/// Normalized logical key codes across native `winit`, headless harness, and DSL bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    Char(char),
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    F(u8),
}

impl KeyCode {
    pub fn char(c: char) -> Self {
        Self::Char(c.to_ascii_lowercase())
    }
}

/// A deterministic key combination (`Modifiers + KeyCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyChord {
    pub mods: Modifiers,
    pub key: KeyCode,
}

impl KeyChord {
    pub fn new(mods: Modifiers, key: KeyCode) -> Self {
        let norm_key = match key {
            KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        Self {
            mods,
            key: norm_key,
        }
    }

    pub fn primary(ch: char) -> Self {
        Self::new(Modifiers::primary(), KeyCode::char(ch))
    }

    pub fn ctrl(key: KeyCode) -> Self {
        Self::new(Modifiers::CTRL, key)
    }

    pub fn primary_shift(ch: char) -> Self {
        Self::new(Modifiers::primary_shift(), KeyCode::char(ch))
    }

    pub fn named(key: KeyCode) -> Self {
        Self::new(Modifiers::NONE, key)
    }
}

/// Scoped shortcut binding entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub chord: KeyChord,
    pub command_id: String,
    pub scope: Option<String>,
}

/// Deterministic scoped/global keyboard shortcut registry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeyMap {
    bindings: Vec<KeyBinding>,
}

impl KeyMap {
    pub fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    /// Registers a global shortcut chord.
    pub fn bind(&mut self, chord: KeyChord, command_id: impl Into<String>) -> &mut Self {
        self.bindings.push(KeyBinding {
            chord,
            command_id: command_id.into(),
            scope: None,
        });
        self
    }

    /// Registers a shortcut active only when `active_scope == Some(scope)`.
    pub fn bind_scoped(
        &mut self,
        scope: impl Into<String>,
        chord: KeyChord,
        command_id: impl Into<String>,
    ) -> &mut Self {
        self.bindings.push(KeyBinding {
            chord,
            command_id: command_id.into(),
            scope: Some(scope.into()),
        });
        self
    }

    /// Resolves `chord` against scoped bindings first, falling back to global bindings.
    pub fn resolve(&self, chord: KeyChord, active_scope: Option<&str>) -> Option<&str> {
        let norm = KeyChord::new(chord.mods, chord.key);
        if let Some(scope) = active_scope
            && let Some(b) = self
                .bindings
                .iter()
                .rev()
                .find(|b| b.chord == norm && b.scope.as_deref() == Some(scope))
        {
            return Some(b.command_id.as_str());
        }
        self.bindings
            .iter()
            .rev()
            .find(|b| b.chord == norm && b.scope.is_none())
            .map(|b| b.command_id.as_str())
    }

    pub fn bindings(&self) -> &[KeyBinding] {
        &self.bindings
    }
}

/// Propagation control returned by hierarchical focus-bubbling action handlers (`VUX-SPEC-14` §5.1.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Propagation {
    /// Allow the action to continue bubbling up the focus ancestor chain toward root.
    Continue,
    /// Consume the action and halt ancestor propagation immediately.
    Stop,
}

/// Typed declarative UI action trait (`VUX-SPEC-14` §5.1.4, GPUI-inspired, `#![forbid(unsafe_code)]`).
pub trait UiAction: Send + Sync + 'static {
    fn action_id(&self) -> &'static str;
}

/// Context-scoped hierarchical keybinding mapping `(context, chord) -> action_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionBinding {
    pub chord: KeyChord,
    pub context: String,
    pub action_id: String,
}

impl ActionBinding {
    pub fn new(
        context: impl Into<String>,
        chord: KeyChord,
        action_id: impl Into<String>,
    ) -> Self {
        Self {
            chord: KeyChord::new(chord.mods, chord.key),
            context: context.into(),
            action_id: action_id.into(),
        }
    }
}

/// Deterministic registry of typed [`UiAction`] definitions and context-scoped [`ActionBinding`]s.
#[derive(Default)]
pub struct ActionRegistry {
    bindings: Vec<ActionBinding>,
    registered_ids: std::collections::BTreeSet<String>,
}

impl ActionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a typed [`UiAction`] identifier in the registry.
    pub fn register_action<A: UiAction + Default>(&mut self) -> &mut Self {
        self.registered_ids.insert(A::default().action_id().to_string());
        self
    }

    /// Registers a context-scoped [`ActionBinding`] (empty string or `"*"` matches root/global).
    pub fn bind(
        &mut self,
        context: impl Into<String>,
        chord: KeyChord,
        action_id: impl Into<String>,
    ) -> &mut Self {
        let aid = action_id.into();
        self.registered_ids.insert(aid.clone());
        self.bindings.push(ActionBinding::new(context, chord, aid));
        self
    }

    /// Returns `true` if `action_id` has been registered or bound.
    pub fn contains_action(&self, action_id: &str) -> bool {
        self.registered_ids.contains(action_id)
    }

    /// Resolves the most recently bound action matching `(context, chord)`.
    pub fn resolve_for_context(&self, chord: KeyChord, context: &str) -> Option<&str> {
        let norm = KeyChord::new(chord.mods, chord.key);
        self.bindings
            .iter()
            .rev()
            .find(|b| b.chord == norm && b.context == context)
            .map(|b| b.action_id.as_str())
    }

    pub fn bindings(&self) -> &[ActionBinding] {
        &self.bindings
    }
}

/// Deterministic trace emitted by [`crate::scene::UiTree::dispatch_action_bubble`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDispatchResult {
    pub action_id: String,
    pub matched_context: String,
    pub handler_node: u64,
    pub bubble_path: Vec<u64>,
    pub stopped: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_keymap_precedence_and_case_normalization() {
        let mut km = KeyMap::new();
        km.bind(KeyChord::primary('s'), "app.save")
            .bind_scoped("editor", KeyChord::primary('s'), "editor.save_buffer")
            .bind(KeyChord::primary_shift('z'), "app.redo");

        assert_eq!(km.resolve(KeyChord::primary('S'), None), Some("app.save"));
        assert_eq!(
            km.resolve(KeyChord::primary('s'), Some("editor")),
            Some("editor.save_buffer")
        );
        assert_eq!(
            km.resolve(KeyChord::primary_shift('Z'), Some("editor")),
            Some("app.redo")
        );
    }
}
