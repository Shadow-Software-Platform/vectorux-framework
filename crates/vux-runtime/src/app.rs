//! Declarative Reactive Application Architecture (`VuxApp`, `Signal<T>`, `CommandQueue<M>`,
//! `Subscription<M>`, & Bidirectional `DslApp`) for `vux-runtime` (`VUX-SPEC-10`, `ADR-23`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::builder::Element;
use crate::http_sse::{HttpRequest, HttpResponse, SseEvent};
use crate::io::{CloseDecision, WindowCommand};
use crate::keymap::KeyMap;
use crate::reconcile::reconcile_trees;
use crate::scene::{UiEvent, UiTree};
use crate::theme::{Theme, ThemeKind};

/// Lightweight reactive state cell tracking monotonic mutation versions (`Signal<T>`).
#[derive(Debug)]
pub struct Signal<T> {
    id: u64,
    inner: Arc<Mutex<(T, u64)>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: Clone> Signal<T> {
    pub fn new(initial: T) -> Self {
        Self {
            id: crate::reactive::next_signal_id(),
            inner: Arc::new(Mutex::new((initial, 1))),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn get(&self) -> T {
        self.inner.lock().expect("signal lock").0.clone()
    }

    pub fn version(&self) -> u64 {
        self.inner.lock().map_or(0, |g| g.1)
    }

    pub fn set(&self, next: T) {
        if let Ok(mut g) = self.inner.lock() {
            g.0 = next;
            g.1 = g.1.wrapping_add(1);
        }
    }

    pub fn update<F: FnOnce(&mut T)>(&self, f: F) {
        if let Ok(mut g) = self.inner.lock() {
            f(&mut g.0);
            g.1 = g.1.wrapping_add(1);
        }
    }
}

/// Read-only context passed to [`VuxApp::view`].
#[derive(Debug, Clone)]
pub struct ViewContext<'a> {
    pub theme: &'a Theme,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub wireframe: bool,
    pub now_ms: u64,
}

/// Typed asynchronous/I/O side-effect command queued from [`VuxApp::update`].
pub enum Command<M: Send + 'static> {
    None,
    Message(M),
    Window(WindowCommand),
    /// Moves keyboard focus to the interactive node with the given stable developer key.
    SetFocusKey(String),
    ClipboardSet(String),
    ClipboardGet(Box<dyn FnOnce(Result<String, String>) -> M + Send>),
    TimerOnce {
        delay: Duration,
        tag: String,
        on_fire: Box<dyn FnOnce() -> M + Send>,
    },
    SpawnBlocking {
        work: Box<dyn FnOnce() -> M + Send>,
    },
    Http {
        request: HttpRequest,
        on_response: Box<dyn FnOnce(Result<HttpResponse, String>) -> M + Send>,
    },
    SseStream {
        request: HttpRequest,
        on_event: Box<dyn Fn(SseEvent) -> Option<M> + Send + Sync>,
    },
}

/// Queue collecting side-effect commands emitted during an `update()` or `on_ui_event()` turn.
pub struct CommandQueue<M: Send + 'static> {
    items: Vec<Command<M>>,
}

impl<M: Send + 'static> Default for CommandQueue<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Send + 'static> CommandQueue<M> {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn push(&mut self, cmd: Command<M>) {
        if !matches!(cmd, Command::None) {
            self.items.push(cmd);
        }
    }

    pub fn emit(&mut self, msg: M) {
        self.items.push(Command::Message(msg));
    }

    pub fn window(&mut self, cmd: WindowCommand) {
        self.items.push(Command::Window(cmd));
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.window(WindowCommand::SetTitle(title.into()));
    }

    pub fn set_wireframe(&mut self, enabled: bool) {
        self.window(WindowCommand::SetWireframe(enabled));
    }

    /// Requests keyboard focus restoration to the node identified by `key` after view refresh.
    pub fn set_focus_key(&mut self, key: impl Into<String>) {
        self.items.push(Command::SetFocusKey(key.into()));
    }

    pub fn set_clipboard(&mut self, text: impl Into<String>) {
        self.items.push(Command::ClipboardSet(text.into()));
    }

    pub fn get_clipboard<F>(&mut self, map: F)
    where
        F: FnOnce(Result<String, String>) -> M + Send + 'static,
    {
        self.items.push(Command::ClipboardGet(Box::new(map)));
    }

    pub fn after<F>(&mut self, delay: Duration, tag: impl Into<String>, on_fire: F)
    where
        F: FnOnce() -> M + Send + 'static,
    {
        self.items.push(Command::TimerOnce {
            delay,
            tag: tag.into(),
            on_fire: Box::new(on_fire),
        });
    }

    pub fn spawn<F>(&mut self, work: F)
    where
        F: FnOnce() -> M + Send + 'static,
    {
        self.items.push(Command::SpawnBlocking {
            work: Box::new(work),
        });
    }

    pub fn http<F>(&mut self, request: HttpRequest, on_response: F)
    where
        F: FnOnce(Result<HttpResponse, String>) -> M + Send + 'static,
    {
        self.items.push(Command::Http {
            request,
            on_response: Box::new(on_response),
        });
    }

    pub fn sse<F>(&mut self, request: HttpRequest, on_event: F)
    where
        F: Fn(SseEvent) -> Option<M> + Send + Sync + 'static,
    {
        self.items.push(Command::SseStream {
            request,
            on_event: Box::new(on_event),
        });
    }

    pub fn drain(&mut self) -> Vec<Command<M>> {
        core::mem::take(&mut self.items)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Declarative recurring subscription (timers, OS theme changes, etc.).
pub enum Subscription<M: Send + 'static> {
    Every {
        id: String,
        interval: Duration,
        on_tick: Box<dyn Fn(u64) -> M + Send + Sync>,
    },
}

/// Ergonomic Elm/MVU pure-vector application trait (`VUX-SPEC-10`, `ADR-23`).
pub trait VuxApp: 'static {
    type Message: Send + 'static;

    fn theme(&self) -> Theme {
        Theme::obsidian()
    }

    fn keymap(&self) -> KeyMap {
        KeyMap::new()
    }

    fn active_shortcut_scope(&self) -> Option<&str> {
        None
    }

    fn view(&self, ctx: &ViewContext<'_>) -> Element;

    fn update(&mut self, msg: Self::Message, cmds: &mut CommandQueue<Self::Message>);

    /// Maps low-level [`UiEvent`]s directly into application messages or commands.
    fn on_ui_event(&mut self, _event: UiEvent, _cmds: &mut CommandQueue<Self::Message>) {}

    /// Maps low-level [`UiEvent`]s with read-only access to the live [`UiTree`] (e.g. `tree.key_of(node_id)`).
    fn on_ui_event_with_tree(
        &mut self,
        event: UiEvent,
        _tree: &UiTree,
        cmds: &mut CommandQueue<Self::Message>,
    ) {
        self.on_ui_event(event, cmds);
    }

    fn subscriptions(&self) -> Vec<Subscription<Self::Message>> {
        Vec::new()
    }

    fn on_close_requested(&mut self) -> CloseDecision {
        CloseDecision::Allow
    }
}

/// Stateful host container binding any [`VuxApp`] to a keyed-reconciled [`UiTree`].
pub struct MountedApp<A: VuxApp> {
    pub app: A,
    pub tree: UiTree,
    pub theme: Theme,
    pub wireframe: bool,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub now_ms: u64,
    dirty: bool,
}

impl<A: VuxApp> MountedApp<A> {
    pub fn new(app: A, viewport_w: f32, viewport_h: f32) -> Self {
        let theme = app.theme();
        let ctx = ViewContext {
            theme: &theme,
            viewport_w,
            viewport_h,
            wireframe: false,
            now_ms: 0,
        };
        let tree = app.view(&ctx).build_tree(&theme);
        Self {
            app,
            tree,
            theme,
            wireframe: false,
            viewport_w,
            viewport_h,
            now_ms: 0,
            dirty: false,
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Re-evaluates `app.view()` and reconciles into `self.tree`, preserving focus/scroll/buffers!
    pub fn refresh_view(&mut self) {
        self.theme = self.app.theme();
        let ctx = ViewContext {
            theme: &self.theme,
            viewport_w: self.viewport_w,
            viewport_h: self.viewport_h,
            wireframe: self.wireframe,
            now_ms: self.now_ms,
        };
        let mut next = self.app.view(&ctx).build_tree(&self.theme);
        reconcile_trees(&self.tree, &mut next);
        self.tree = next;
        self.dirty = false;
    }

    pub fn refresh_if_dirty(&mut self) {
        if self.dirty {
            self.refresh_view();
        }
    }

    pub fn dispatch_message(&mut self, msg: A::Message, cmds: &mut CommandQueue<A::Message>) {
        self.app.update(msg, cmds);
        self.refresh_view();
    }

    pub fn dispatch_ui_event(&mut self, ev: UiEvent, cmds: &mut CommandQueue<A::Message>) {
        if let UiEvent::WindowResized { width, height } = ev {
            self.viewport_w = width.max(1) as f32;
            self.viewport_h = height.max(1) as f32;
        }
        self.app.on_ui_event_with_tree(ev, &self.tree, cmds);
        self.refresh_view();
    }
}

/// Bidirectional bridge running any compiled `.vuxdsl` [`vux_dsl::RuntimeWorld`] live inside
/// `vux-runtime` (`VUX-STRESS-04` closure: preserves events, state, navigation, and modal dismiss!).
pub struct DslApp {
    pub world: vux_dsl::RuntimeWorld,
    pub theme_kind: ThemeKind,
    pub last_events_pumped: usize,
}

impl DslApp {
    pub fn from_source(src: &str) -> Self {
        let bundle = vux_dsl::compile_dsl(src);
        let world = vux_dsl::RuntimeWorld::from_bundle(bundle);
        Self {
            world,
            theme_kind: ThemeKind::Obsidian,
            last_events_pumped: 0,
        }
    }

    pub fn from_world(world: vux_dsl::RuntimeWorld) -> Self {
        Self {
            world,
            theme_kind: ThemeKind::Obsidian,
            last_events_pumped: 0,
        }
    }

    pub fn build_tree(&self) -> UiTree {
        UiTree::from_dsl_world(&self.world)
    }

    /// Routes native `vux-runtime` interactive events back into `vux_dsl::RuntimeWorld`!
    pub fn handle_ui_event(&mut self, event: &UiEvent, tree: Option<&UiTree>) -> bool {
        let key_of = |nid| {
            tree.and_then(|t| t.get(nid))
                .map(|n| n.key.as_str())
        };
        match event {
            UiEvent::Click { action_id, .. } => {
                if action_id.starts_with("modal.close.") {
                    let _ = self.world.pop_modal();
                    self.last_events_pumped = self.world.pump_all();
                    return true;
                }
                let target_eid = self.world.entity_by_dom_id(action_id).map(|e| e.id);
                let _ = self.world.dispatch_event(
                    vux_dsl::EventKind::Click,
                    target_eid,
                    std::collections::BTreeMap::new(),
                );
                self.last_events_pumped = self.world.pump_all();
                true
            }
            UiEvent::Toggle { node_id, .. } => {
                if let Some(dom_id) = key_of(*node_id)
                    && let Some(eid) = self.world.entity_by_dom_id(dom_id).map(|e| e.id)
                {
                    let _ = self.world.toggle_entity(eid);
                    self.last_events_pumped = self.world.pump_all();
                    return true;
                }
                false
            }
            UiEvent::SliderChanged { node_id, value } => {
                if let Some(dom_id) = key_of(*node_id)
                    && let Some(eid) = self.world.entity_by_dom_id(dom_id).map(|e| e.id)
                {
                    let _ = self.world.set_slider_value(eid, *value);
                    self.last_events_pumped = self.world.pump_all();
                    return true;
                }
                false
            }
            UiEvent::TextChanged { node_id, value } => {
                if let Some(dom_id) = key_of(*node_id)
                    && let Some(eid) = self.world.entity_by_dom_id(dom_id).map(|e| e.id)
                {
                    let _ = self.world.type_into_input(eid, value);
                }
                self.last_events_pumped = self.world.pump_all();
                true
            }
            UiEvent::ModalClosed { .. } => {
                let _ = self.world.pop_modal();
                self.last_events_pumped = self.world.pump_all();
                true
            }
            _ => false,
        }
    }
}

/// Adapter letting any [`DslApp`] run directly via [`crate::window::run_native_window`].
pub struct DslNativeHandler {
    pub dsl: DslApp,
    pub tree: UiTree,
}

impl DslNativeHandler {
    pub fn new(dsl: DslApp) -> Self {
        let tree = dsl.build_tree();
        Self { dsl, tree }
    }

    pub fn from_source(src: &str) -> Self {
        Self::new(DslApp::from_source(src))
    }

    pub fn sync_from_world(&mut self) {
        let mut next = self.dsl.build_tree();
        reconcile_trees(&self.tree, &mut next);
        self.tree = next;
    }
}

#[cfg(feature = "native-window")]
impl crate::window::NativeAppHandler for DslNativeHandler {
    fn tree(&self) -> &UiTree {
        &self.tree
    }

    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }

    fn on_event(&mut self, event: UiEvent) {
        if self.dsl.handle_ui_event(&event, Some(&self.tree)) {
            self.sync_from_world();
        }
    }
}
