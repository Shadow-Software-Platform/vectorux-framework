//! Fine-Grained Reactive `Memo<T>`, Keyed `Store<K, V>`, & `SubtreeMemoCache`
//! (`VUX-SPEC-14` §5.1.3).
//!
//! Builds directly atop [`Signal<T>`] (`crate::app`) with explicit dependency tracking so:
//! - [`Memo<T>`] caches derived values and recomputes ONLY when a declared dependency's
//!   monotonic version changes (zero redundant recomputation on unrelated signal writes).
//! - [`Store<K, V>`] isolates per-field [`FieldSignal<K, V>`] cells so mutating key `A` never
//!   invalidates subscribers of key `B`.
//! - [`SubtreeMemoCache`] tracks `(UiNodeId, dep_version_hash)` enabling `TaffyLayoutEngine`
//!   incremental subtree invalidation without rebuilding untouched branches.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::app::Signal;
use crate::scene::UiNodeId;

/// Monotonic unique identifier for reactive cells (`Signal`, `Memo`, `FieldSignal`).
pub type SignalId = u64;

static NEXT_SIGNAL_ID: AtomicU64 = AtomicU64::new(1);

/// Allocates a globally unique monotonic [`SignalId`].
#[inline]
pub fn next_signal_id() -> SignalId {
    NEXT_SIGNAL_ID.fetch_add(1, Ordering::Relaxed)
}

/// Read-only dependency handle exposing identity and monotonic version counter.
pub trait VersionedDep: Send + Sync {
    fn dep_id(&self) -> SignalId;
    fn dep_version(&self) -> u64;
}

impl<T: Clone + Send + Sync + 'static> VersionedDep for Signal<T> {
    fn dep_id(&self) -> SignalId {
        self.id()
    }

    fn dep_version(&self) -> u64 {
        self.version()
    }
}

/// Coordinates deterministic reactive IDs and combines dependency version fingerprints.
#[derive(Debug, Default)]
pub struct ReactiveGraph {
    registered: Mutex<BTreeSet<SignalId>>,
}

impl ReactiveGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn signal<T: Clone + Send + Sync + 'static>(&self, initial: T) -> Signal<T> {
        let s = Signal::new(initial);
        if let Ok(mut g) = self.registered.lock() {
            g.insert(s.id());
        }
        s
    }

    pub fn tracked_signal_count(&self) -> usize {
        self.registered.lock().map_or(0, |g| g.len())
    }

    /// Computes a deterministic 64-bit FNV-1a version digest across a slice of dependencies.
    pub fn version_hash(deps: &[Arc<dyn VersionedDep>]) -> u64 {
        let mut h = 0xCBF2_9CE4_8422_2325u64;
        for d in deps {
            for b in d.dep_id().to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01B3);
            }
            for b in d.dep_version().to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01B3);
            }
        }
        h
    }
}

struct MemoState<T> {
    value: Option<T>,
    last_dep_versions: Vec<u64>,
    recompute_count: u64,
    version: u64,
}

/// Dependency-tracked derived value cell (`VUX-SPEC-14` §5.1.3).
///
/// Caches its computed output and re-evaluates `compute_fn` **only** when one of its declared
/// [`VersionedDep`] dependencies increments its version.
pub struct Memo<T: Clone + Send + Sync + 'static> {
    id: SignalId,
    deps: Vec<Arc<dyn VersionedDep>>,
    compute: Arc<dyn Fn() -> T + Send + Sync>,
    state: Arc<Mutex<MemoState<T>>>,
}

impl<T: Clone + Send + Sync + 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            deps: self.deps.clone(),
            compute: Arc::clone(&self.compute),
            state: Arc::clone(&self.state),
        }
    }
}

impl<T: Clone + Send + Sync + 'static> Memo<T> {
    /// Creates a new `Memo<T>` subscribed to `deps`.
    pub fn new<F>(deps: Vec<Arc<dyn VersionedDep>>, compute: F) -> Self
    where
        F: Fn() -> T + Send + Sync + 'static,
    {
        Self {
            id: next_signal_id(),
            deps,
            compute: Arc::new(compute),
            state: Arc::new(Mutex::new(MemoState {
                value: None,
                last_dep_versions: Vec::new(),
                recompute_count: 0,
                version: 0,
            })),
        }
    }

    /// Convenience constructor deriving a `Memo<T>` from a single [`Signal<S>`].
    pub fn from_signal<S, F>(sig: &Signal<S>, compute: F) -> Self
    where
        S: Clone + Send + Sync + 'static,
        F: Fn(&S) -> T + Send + Sync + 'static,
    {
        let dep: Arc<dyn VersionedDep> = Arc::new(sig.clone());
        let sig_cl = sig.clone();
        Self::new(vec![dep], move || {
            let v = sig_cl.get();
            compute(&v)
        })
    }

    /// Returns the unique [`SignalId`] of this memo cell.
    pub fn id(&self) -> SignalId {
        self.id
    }

    /// Returns the cached value, recomputing ONLY if any declared dependency version changed.
    pub fn get(&self) -> T {
        let current_versions: Vec<u64> = self.deps.iter().map(|d| d.dep_version()).collect();
        let mut st = self.state.lock().expect("memo lock");
        if let Some(ref cached) = st.value
            && st.last_dep_versions == current_versions
        {
            return cached.clone();
        }
        let next = (self.compute)();
        st.value = Some(next.clone());
        st.last_dep_versions = current_versions;
        st.recompute_count = st.recompute_count.saturating_add(1);
        st.version = st.version.saturating_add(1);
        next
    }

    /// Number of times `compute` has actually executed (proves zero redundant recomputation).
    pub fn recompute_count(&self) -> u64 {
        self.state.lock().map_or(0, |s| s.recompute_count)
    }

    /// Monotonic version incremented only when recomputation occurs.
    pub fn version(&self) -> u64 {
        let _ = self.get();
        self.state.lock().map_or(0, |s| s.version)
    }
}

impl<T: Clone + Send + Sync + 'static> VersionedDep for Memo<T> {
    fn dep_id(&self) -> SignalId {
        self.id
    }

    fn dep_version(&self) -> u64 {
        self.version()
    }
}

/// Keyed subscription handle pointing to a single isolated field inside [`Store<K, V>`].
#[derive(Debug, Clone)]
pub struct FieldSignal<K, V> {
    key: K,
    signal: Signal<V>,
}

impl<K: Clone, V: Clone> FieldSignal<K, V> {
    pub fn key(&self) -> &K {
        &self.key
    }

    pub fn get(&self) -> V {
        self.signal.get()
    }

    pub fn set(&self, next: V) {
        self.signal.set(next);
    }

    pub fn version(&self) -> u64 {
        self.signal.version()
    }

    pub fn id(&self) -> SignalId {
        self.signal.id()
    }

    pub fn as_signal(&self) -> &Signal<V> {
        &self.signal
    }
}

impl<K: Clone + Send + Sync + 'static, V: Clone + Send + Sync + 'static> VersionedDep
    for FieldSignal<K, V>
{
    fn dep_id(&self) -> SignalId {
        self.signal.id()
    }

    fn dep_version(&self) -> u64 {
        self.signal.version()
    }
}

/// Keyed reactive [`Store<K, V>`] with fine-grained per-field [`FieldSignal`] subscriptions
/// (`VUX-SPEC-14` §5.1.3).
#[derive(Debug, Clone)]
pub struct Store<K: Ord + Clone + Send + Sync + 'static, V: Clone + PartialEq + Send + Sync + 'static>
{
    fields: Arc<Mutex<BTreeMap<K, Signal<V>>>>,
}

impl<K: Ord + Clone + Send + Sync + 'static, V: Clone + PartialEq + Send + Sync + 'static> Default
    for Store<K, V>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Ord + Clone + Send + Sync + 'static, V: Clone + PartialEq + Send + Sync + 'static>
    Store<K, V>
{
    pub fn new() -> Self {
        Self {
            fields: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// Inserts or returns the isolated [`FieldSignal`] for `key`.
    pub fn field_or_insert(&self, key: K, initial: V) -> FieldSignal<K, V> {
        let mut map = self.fields.lock().expect("store lock");
        let sig = map
            .entry(key.clone())
            .or_insert_with(|| Signal::new(initial))
            .clone();
        FieldSignal { key, signal: sig }
    }

    /// Returns the [`FieldSignal`] for `key`, if registered.
    pub fn field(&self, key: &K) -> Option<FieldSignal<K, V>> {
        let map = self.fields.lock().ok()?;
        map.get(key).map(|sig| FieldSignal {
            key: key.clone(),
            signal: sig.clone(),
        })
    }

    /// Updates `key` only if `next != current`, bumping ONLY that field's version.
    /// Returns `true` if the field actually changed.
    pub fn set(&self, key: K, next: V) -> bool {
        let mut map = self.fields.lock().expect("store lock");
        if let Some(sig) = map.get(&key) {
            if sig.get() == next {
                return false;
            }
            sig.set(next);
            true
        } else {
            map.insert(key, Signal::new(next));
            true
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        self.fields.lock().ok()?.get(key).map(Signal::get)
    }

    pub fn len(&self) -> usize {
        self.fields.lock().map_or(0, |m| m.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Per-subtree memoization cache keyed by `(UiNodeId, dep_version_hash)` (`VUX-SPEC-14` §5.1.3).
#[derive(Debug, Default, Clone)]
pub struct SubtreeMemoCache {
    hashes: BTreeMap<UiNodeId, u64>,
    pub hits: u64,
    pub misses: u64,
}

impl SubtreeMemoCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if `node_id`'s subtree dependency hash is unchanged (can skip rebuild/relayout).
    pub fn check_or_update(&mut self, node_id: UiNodeId, dep_version_hash: u64) -> bool {
        if self.hashes.get(&node_id).copied() == Some(dep_version_hash) {
            self.hits = self.hits.saturating_add(1);
            true
        } else {
            self.hashes.insert(node_id, dep_version_hash);
            self.misses = self.misses.saturating_add(1);
            false
        }
    }

    /// Invalidates a single cached subtree entry.
    pub fn invalidate(&mut self, node_id: UiNodeId) {
        self.hashes.remove(&node_id);
    }

    pub fn clear(&mut self) {
        self.hashes.clear();
    }
}
