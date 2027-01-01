//! Native Android & iOS Mobile Runtime Core (`VUX-SPEC-14` §4.1.1, `R-14-04`).
//!
//! 100% pure-Rust (`#![forbid(unsafe_code)]`, zero desktop `arboard` / X11 / Wayland / CoreText
//! dependencies) so `vux-runtime --no-default-features` cross-compiles cleanly to both
//! `aarch64-linux-android` and `aarch64-apple-ios` while also remaining headlessly testable on
//! host workstations:
//! - [`SafeAreaInsets`] (alias [`MobileSafeAreaInsets`]): notch / Dynamic Island / gesture-bar
//!   padding applied deterministically to the root container.
//! - [`SoftKeyboardState`] (alias [`MobileImeState`]): soft-keyboard visibility & height with
//!   deterministic scroll-into-view keeping the focused `Input`/`Textarea` clear of the keyboard.
//! - [`TouchGestureRecognizer`]: finite-state machine over multi-touch [`TouchPoint`]s emitting
//!   `Tap`, `DoubleTap`, `LongPress`, `Pan` (with `K-P-4` reduced-motion aware kinetic momentum),
//!   and `Pinch`.
//! - [`MobileLifecycleEvent`] & [`MobileSurfaceRunner`]: platform-neutral Android/iOS lifecycle
//!   and viewport coordinator.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vux_math::MotionProfile;
use vux_math::det_f64::sqrt_f64;

use crate::io::MobileClipboardBridge;
use crate::layout::{ComputedLayout, LayoutRect};
use crate::scene::{UiNode, UiNodeId, UiNodeKind, UiTree};

/// Target native mobile OS family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MobilePlatform {
    Android,
    Ios,
}

impl MobilePlatform {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }

    pub const fn target_triple(self) -> &'static str {
        match self {
            Self::Android => "aarch64-linux-android",
            Self::Ios => "aarch64-apple-ios",
        }
    }
}

/// Safe-area insets (logical CSS/dp pixels) for notches, Dynamic Island, status bars, and
/// Android/iOS gesture navigation bars.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// Alias for [`SafeAreaInsets`] matching `#89` prompt terminology.
pub type MobileSafeAreaInsets = SafeAreaInsets;

impl SafeAreaInsets {
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// Canonical iPhone 15/16 Pro Dynamic Island + Home Indicator portrait insets (`390x844` / `393x852`).
    pub const IPHONE_DYNAMIC_ISLAND: Self = Self {
        top: 59.0,
        right: 0.0,
        bottom: 34.0,
        left: 0.0,
    };

    /// Canonical Android edge-to-edge status bar + gesture navigation bar insets.
    pub const ANDROID_EDGE_TO_EDGE: Self = Self {
        top: 40.0,
        right: 0.0,
        bottom: 24.0,
        left: 0.0,
    };

    /// Sanitizes all four inset values to finite non-negative bounds (`<= 256 px`).
    #[inline]
    pub fn sanitized(self) -> Self {
        let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 256.0) } else { 0.0 };
        Self {
            top: clean(self.top),
            right: clean(self.right),
            bottom: clean(self.bottom),
            left: clean(self.left),
        }
    }

    /// Computes the unobstructed logical content rectangle inside `(viewport_w, viewport_h)`.
    #[inline]
    pub fn content_rect(self, viewport_w: f32, viewport_h: f32) -> LayoutRect {
        let s = self.sanitized();
        let vw = if viewport_w.is_finite() {
            viewport_w.max(0.0)
        } else {
            0.0
        };
        let vh = if viewport_h.is_finite() {
            viewport_h.max(0.0)
        } else {
            0.0
        };
        LayoutRect {
            x: s.left.min(vw),
            y: s.top.min(vh),
            w: (vw - s.left - s.right).max(0.0),
            h: (vh - s.top - s.bottom).max(0.0),
        }
    }

    /// Applies safe-area padding deterministically onto `root_node` (`[top, right, bottom, left]`)
    /// without mutating unrelated style fields.
    pub fn apply_to_root(self, root_node: &mut UiNode) {
        let s = self.sanitized();
        root_node.layout.padding = [
            root_node.layout.padding[0].max(s.top),
            root_node.layout.padding[1].max(s.right),
            root_node.layout.padding[2].max(s.bottom),
            root_node.layout.padding[3].max(s.left),
        ];
    }
}

/// Soft-keyboard / mobile IME occlusion state.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SoftKeyboardState {
    pub visible: bool,
    pub height_px: f32,
    pub focused_input_id: Option<UiNodeId>,
}

/// Alias for [`SoftKeyboardState`] matching `#89` prompt terminology.
pub type MobileImeState = SoftKeyboardState;

impl SoftKeyboardState {
    /// Returns sanitized keyboard height (`0.0` when hidden or non-finite).
    #[inline]
    pub fn effective_height_px(&self) -> f32 {
        if !self.visible || !self.height_px.is_finite() {
            0.0
        } else {
            self.height_px.clamp(0.0, 2048.0)
        }
    }

    /// Computes the deterministic vertical scroll offset required so `focused_rect` sits strictly
    /// above the soft keyboard with `margin_px` breathing room.
    pub fn compute_scroll_into_view(
        &self,
        viewport_h: f32,
        safe_bottom: f32,
        focused_rect: LayoutRect,
        current_scroll_y: f32,
        margin_px: f32,
    ) -> f32 {
        let kb_h = self.effective_height_px();
        if kb_h <= 0.0 || !viewport_h.is_finite() {
            return current_scroll_y.max(0.0);
        }
        let margin = if margin_px.is_finite() {
            margin_px.max(0.0)
        } else {
            16.0
        };
        let sb = if safe_bottom.is_finite() {
            safe_bottom.max(0.0)
        } else {
            0.0
        };
        let visible_bottom = (viewport_h - kb_h.max(sb) - margin).max(0.0);
        let input_bottom_screen = focused_rect.y + focused_rect.h;
        if input_bottom_screen > visible_bottom {
            (current_scroll_y + (input_bottom_screen - visible_bottom)).max(0.0)
        } else {
            current_scroll_y.max(0.0)
        }
    }
}

/// Single raw touch contact phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TouchPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// Single raw multi-touch contact event with monotonic timestamp (`time_ms`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TouchPoint {
    pub pointer_id: u32,
    pub phase: TouchPhase,
    pub x: f32,
    pub y: f32,
    pub time_ms: u64,
}

/// High-level semantic touch gesture emitted by [`TouchGestureRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TouchGesture {
    Tap {
        x: f32,
        y: f32,
    },
    DoubleTap {
        x: f32,
        y: f32,
    },
    LongPress {
        x: f32,
        y: f32,
    },
    Pan {
        dx: f32,
        dy: f32,
        /// Kinetic scroll momentum velocity (`px/s`, forced to `0.0` under `MotionProfile::Still`).
        vx: f32,
        vy: f32,
    },
    Pinch {
        scale: f32,
        center_x: f32,
        center_y: f32,
    },
}

#[derive(Debug, Clone, Copy)]
struct ActiveTouch {
    start_x: f32,
    start_y: f32,
    last_x: f32,
    last_y: f32,
    start_ms: u64,
    last_ms: u64,
    moved_far: bool,
    long_press_fired: bool,
}

/// Deterministic finite-state multi-touch gesture recognizer (`Tap`, `DoubleTap`, `LongPress`,
/// `Pan` with `K-P-4` kinetic momentum, and 2-finger `Pinch`).
#[derive(Debug, Clone)]
pub struct TouchGestureRecognizer {
    pub tap_slop_px: f32,
    pub double_tap_window_ms: u64,
    pub double_tap_slop_px: f32,
    pub long_press_ms: u64,
    pub motion_profile: MotionProfile,
    active: BTreeMap<u32, ActiveTouch>,
    last_tap: Option<(f32, f32, u64)>,
    last_pinch_dist: Option<f32>,
    kinetic_vx: f32,
    kinetic_vy: f32,
}

impl Default for TouchGestureRecognizer {
    fn default() -> Self {
        Self::new(MotionProfile::Full)
    }
}

impl TouchGestureRecognizer {
    pub fn new(motion_profile: MotionProfile) -> Self {
        Self {
            tap_slop_px: 10.0,
            double_tap_window_ms: 320,
            double_tap_slop_px: 28.0,
            long_press_ms: 500,
            motion_profile,
            active: BTreeMap::new(),
            last_tap: None,
            last_pinch_dist: None,
            kinetic_vx: 0.0,
            kinetic_vy: 0.0,
        }
    }

    /// Current kinetic momentum velocity `(vx, vy)` in `px/s` (`(0, 0)` under `MotionProfile::Still`).
    #[inline]
    pub fn kinetic_velocity(&self) -> (f32, f32) {
        if self.motion_profile == MotionProfile::Still {
            (0.0, 0.0)
        } else {
            (self.kinetic_vx, self.kinetic_vy)
        }
    }

    /// Steps kinetic deceleration deterministically by `dt_s`, returning `(scroll_dx, scroll_dy)`.
    pub fn step_kinetic_momentum(&mut self, dt_s: f32) -> (f32, f32) {
        if self.motion_profile == MotionProfile::Still
            || !dt_s.is_finite()
            || dt_s <= 0.0
            || !self.active.is_empty()
        {
            if self.motion_profile == MotionProfile::Still {
                self.kinetic_vx = 0.0;
                self.kinetic_vy = 0.0;
            }
            return (0.0, 0.0);
        }
        let dt = dt_s.clamp(0.0, 0.1);
        let dx = self.kinetic_vx * dt;
        let dy = self.kinetic_vy * dt;
        // Exponential friction damping factor per frame (deterministic polynomial approximation)
        let decay = (1.0 - 6.0 * dt).clamp(0.0, 1.0);
        self.kinetic_vx *= decay;
        self.kinetic_vy *= decay;
        if self.kinetic_vx.abs() < 4.0 {
            self.kinetic_vx = 0.0;
        }
        if self.kinetic_vy.abs() < 4.0 {
            self.kinetic_vy = 0.0;
        }
        (dx, dy)
    }

    /// Advances stationary hold timers (`now_ms`) to emit [`TouchGesture::LongPress`] when a single
    /// finger remains inside `tap_slop_px` for `>= long_press_ms`.
    pub fn poll_long_press(&mut self, now_ms: u64) -> Option<TouchGesture> {
        if self.active.len() != 1 {
            return None;
        }
        let (_, t) = self.active.iter_mut().next()?;
        if !t.moved_far
            && !t.long_press_fired
            && now_ms.saturating_sub(t.start_ms) >= self.long_press_ms
        {
            t.long_press_fired = true;
            return Some(TouchGesture::LongPress {
                x: t.last_x,
                y: t.last_y,
            });
        }
        None
    }

    /// Processes a single [`TouchPoint`] event and returns zero or more recognized [`TouchGesture`]s.
    pub fn push_touch(&mut self, pt: TouchPoint) -> Vec<TouchGesture> {
        let mut emitted = Vec::new();
        if !pt.x.is_finite() || !pt.y.is_finite() {
            return emitted;
        }

        match pt.phase {
            TouchPhase::Started => {
                self.kinetic_vx = 0.0;
                self.kinetic_vy = 0.0;
                self.active.insert(
                    pt.pointer_id,
                    ActiveTouch {
                        start_x: pt.x,
                        start_y: pt.y,
                        last_x: pt.x,
                        last_y: pt.y,
                        start_ms: pt.time_ms,
                        last_ms: pt.time_ms,
                        moved_far: false,
                        long_press_fired: false,
                    },
                );
                if self.active.len() == 2 {
                    self.last_pinch_dist = Some(self.two_finger_distance());
                } else {
                    self.last_pinch_dist = None;
                }
            }
            TouchPhase::Moved => {
                let active_count = self.active.len();
                let mut single_pan: Option<(f32, f32, u64)> = None;
                let mut single_long_press: Option<(f32, f32)> = None;
                if let Some(t) = self.active.get_mut(&pt.pointer_id) {
                    let dx = pt.x - t.last_x;
                    let dy = pt.y - t.last_y;
                    let dt_ms = pt.time_ms.saturating_sub(t.last_ms).max(1);
                    let dist_start = dist_f32(pt.x - t.start_x, pt.y - t.start_y);
                    if dist_start > self.tap_slop_px {
                        t.moved_far = true;
                    }
                    t.last_x = pt.x;
                    t.last_y = pt.y;
                    t.last_ms = pt.time_ms;

                    if active_count == 1 {
                        if t.moved_far && (dx.abs() > 1e-4 || dy.abs() > 1e-4) {
                            single_pan = Some((dx, dy, dt_ms));
                        } else if !t.moved_far
                            && !t.long_press_fired
                            && pt.time_ms.saturating_sub(t.start_ms) >= self.long_press_ms
                        {
                            t.long_press_fired = true;
                            single_long_press = Some((pt.x, pt.y));
                        }
                    }
                }
                if let Some((dx, dy, dt_ms)) = single_pan {
                    let (vx, vy) = if self.motion_profile == MotionProfile::Still {
                        (0.0, 0.0)
                    } else {
                        let scale = 1000.0 / (dt_ms as f32);
                        (
                            (dx * scale).clamp(-6000.0, 6000.0),
                            (dy * scale).clamp(-6000.0, 6000.0),
                        )
                    };
                    self.kinetic_vx = vx;
                    self.kinetic_vy = vy;
                    emitted.push(TouchGesture::Pan { dx, dy, vx, vy });
                } else if let Some((lx, ly)) = single_long_press {
                    emitted.push(TouchGesture::LongPress { x: lx, y: ly });
                } else if active_count == 2 {
                    let new_dist = self.two_finger_distance();
                    let (cx, cy) = self.two_finger_center();
                    if let Some(prev) = self.last_pinch_dist
                        && prev > 1.0
                        && new_dist > 1.0
                    {
                        let scale = (new_dist / prev).clamp(0.1, 10.0);
                        if (scale - 1.0).abs() > 1e-4 {
                            emitted.push(TouchGesture::Pinch {
                                scale,
                                center_x: cx,
                                center_y: cy,
                            });
                        }
                    }
                    self.last_pinch_dist = Some(new_dist);
                }
            }
            TouchPhase::Ended => {
                if let Some(t) = self.active.remove(&pt.pointer_id) {
                    let dist_start = dist_f32(pt.x - t.start_x, pt.y - t.start_y);
                    let elapsed = pt.time_ms.saturating_sub(t.start_ms);
                    if self.active.is_empty() && !t.moved_far && dist_start <= self.tap_slop_px {
                        if !t.long_press_fired && elapsed >= self.long_press_ms {
                            emitted.push(TouchGesture::LongPress { x: pt.x, y: pt.y });
                            self.last_tap = None;
                        } else if !t.long_press_fired {
                            let is_double = self.last_tap.is_some_and(|(lx, ly, lt)| {
                                pt.time_ms.saturating_sub(lt) <= self.double_tap_window_ms
                                    && dist_f32(pt.x - lx, pt.y - ly) <= self.double_tap_slop_px
                            });
                            if is_double {
                                emitted.push(TouchGesture::DoubleTap { x: pt.x, y: pt.y });
                                self.last_tap = None;
                            } else {
                                emitted.push(TouchGesture::Tap { x: pt.x, y: pt.y });
                                self.last_tap = Some((pt.x, pt.y, pt.time_ms));
                            }
                        }
                    }
                }
                if self.active.len() != 2 {
                    self.last_pinch_dist = None;
                }
            }
            TouchPhase::Cancelled => {
                self.active.remove(&pt.pointer_id);
                self.last_pinch_dist = None;
                self.kinetic_vx = 0.0;
                self.kinetic_vy = 0.0;
            }
        }
        emitted
    }

    fn two_finger_distance(&self) -> f32 {
        let mut it = self.active.values();
        if let (Some(a), Some(b)) = (it.next(), it.next()) {
            dist_f32(b.last_x - a.last_x, b.last_y - a.last_y)
        } else {
            0.0
        }
    }

    fn two_finger_center(&self) -> (f32, f32) {
        let mut it = self.active.values();
        if let (Some(a), Some(b)) = (it.next(), it.next()) {
            (0.5 * (a.last_x + b.last_x), 0.5 * (a.last_y + b.last_y))
        } else {
            (0.0, 0.0)
        }
    }
}

#[inline]
fn dist_f32(dx: f32, dy: f32) -> f32 {
    sqrt_f64((dx as f64) * (dx as f64) + (dy as f64) * (dy as f64)) as f32
}

/// Platform-neutral Android/iOS application lifecycle & system UI events.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MobileLifecycleEvent {
    Resumed,
    Suspended,
    LowMemory,
    InsetsChanged(SafeAreaInsets),
    KeyboardChanged(SoftKeyboardState),
    BackPressed,
}

/// Headless-verifiable native mobile runtime coordinator managing safe-area insets,
/// soft-keyboard auto-scroll, multi-touch gesture recognition, lifecycle transitions,
/// and the zero-`arboard` [`MobileClipboardBridge`].
#[derive(Debug)]
pub struct MobileSurfaceRunner {
    pub platform: MobilePlatform,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub insets: SafeAreaInsets,
    pub keyboard: SoftKeyboardState,
    pub gestures: TouchGestureRecognizer,
    pub clipboard: MobileClipboardBridge,
    pub active: bool,
    pub low_memory_events: u32,
    pub back_press_count: u32,
}

impl MobileSurfaceRunner {
    pub fn new(
        platform: MobilePlatform,
        viewport_w: f32,
        viewport_h: f32,
        motion_profile: MotionProfile,
    ) -> Self {
        let insets = match platform {
            MobilePlatform::Android => SafeAreaInsets::ANDROID_EDGE_TO_EDGE,
            MobilePlatform::Ios => SafeAreaInsets::IPHONE_DYNAMIC_ISLAND,
        };
        Self {
            platform,
            viewport_w: viewport_w.max(1.0),
            viewport_h: viewport_h.max(1.0),
            insets,
            keyboard: SoftKeyboardState::default(),
            gestures: TouchGestureRecognizer::new(motion_profile),
            clipboard: MobileClipboardBridge::default(),
            active: true,
            low_memory_events: 0,
            back_press_count: 0,
        }
    }

    /// Processes a [`MobileLifecycleEvent`] and updates internal runner state deterministically.
    pub fn handle_lifecycle(&mut self, ev: MobileLifecycleEvent) {
        match ev {
            MobileLifecycleEvent::Resumed => self.active = true,
            MobileLifecycleEvent::Suspended => self.active = false,
            MobileLifecycleEvent::LowMemory => {
                self.low_memory_events = self.low_memory_events.saturating_add(1);
            }
            MobileLifecycleEvent::InsetsChanged(insets) => {
                self.insets = insets.sanitized();
            }
            MobileLifecycleEvent::KeyboardChanged(kb) => {
                self.keyboard = kb;
            }
            MobileLifecycleEvent::BackPressed => {
                self.back_press_count = self.back_press_count.saturating_add(1);
            }
        }
    }

    /// Applies current [`SafeAreaInsets`] to `tree`'s root container padding.
    pub fn apply_safe_area(&self, tree: &mut UiTree) {
        if let Some(root) = tree.get_mut(tree.root) {
            self.insets.apply_to_root(root);
        }
    }

    /// Computes and applies soft-keyboard scroll-into-view to the nearest ancestor `ScrollView`
    /// (or root `ScrollView`) so the focused `Input`/`Textarea` stays strictly above the keyboard.
    ///
    /// Returns `Some((scroll_container_id, new_scroll_y))` when a scroll adjustment occurred.
    pub fn ensure_focused_input_visible(
        &self,
        tree: &mut UiTree,
        layout: &ComputedLayout,
        margin_px: f32,
    ) -> Option<(UiNodeId, f32)> {
        if !self.keyboard.visible || self.keyboard.effective_height_px() <= 0.0 {
            return None;
        }
        let target_id = self.keyboard.focused_input_id.or(tree.focused_node)?;
        let node = tree.get(target_id)?;
        if !matches!(
            node.kind,
            UiNodeKind::Input { .. }
                | UiNodeKind::Textarea { .. }
                | UiNodeKind::NumberInput { .. }
                | UiNodeKind::Combobox { .. }
        ) {
            return None;
        }
        let focused_rect = *layout.rects.get(&target_id)?;

        // Locate nearest ScrollView ancestor (or any ScrollView containing target_id)
        let scroll_id = find_scroll_ancestor(tree, target_id)?;
        let cur_scroll_y = match &tree.get(scroll_id)?.kind {
            UiNodeKind::ScrollView { scroll_y, .. } => *scroll_y,
            _ => return None,
        };
        let new_y = self.keyboard.compute_scroll_into_view(
            self.viewport_h,
            self.insets.bottom,
            focused_rect,
            cur_scroll_y,
            margin_px,
        );
        if (new_y - cur_scroll_y).abs() > 0.25
            && let Some(sv) = tree.get_mut(scroll_id)
            && let UiNodeKind::ScrollView { scroll_y, .. } = &mut sv.kind
        {
            *scroll_y = new_y;
            return Some((scroll_id, new_y));
        }
        None
    }
}

fn find_scroll_ancestor(tree: &UiTree, target_id: UiNodeId) -> Option<UiNodeId> {
    let mut parent_map: BTreeMap<UiNodeId, UiNodeId> = BTreeMap::new();
    for (&pid, node) in &tree.nodes {
        for &cid in &node.children {
            parent_map.insert(cid, pid);
        }
    }
    let mut cur = target_id;
    let mut guard = 0usize;
    while let Some(&pid) = parent_map.get(&cur) {
        guard += 1;
        if guard > 256 {
            break;
        }
        if let Some(pnode) = tree.get(pid)
            && matches!(pnode.kind, UiNodeKind::ScrollView { .. })
        {
            return Some(pid);
        }
        cur = pid;
    }
    None
}
