// SPDX-License-Identifier: AGPL-3.0-or-later
//! The incremental update (docs/design/features.md §14): content keys,
//! the session's cache of feature results, and the cached update order.
//!
//! A feature's result is stored under a key made from its own definition
//! and the keys of everything it reads. When the key is unchanged the stored
//! result is used again; otherwise the feature runs, and everything after
//! it gets a new key by construction. `build::build_cached` walks the
//! update order with it; `build::build` is the same walk with an empty
//! cache (a from-scratch update).

use crate::body::{Body, Failure};
use crate::build::Shape;
use crate::doc::{Feature, FeatureId, FeatureKind};
use crate::kept_geometry::{KeptStep, Results};
use crate::timings::Stopwatch;
use kangal_kernel::geom::Plane;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// A content key: 128 bits, two SipHash runs (std's `DefaultHasher`, fixed
/// keys) over the same words with different domain bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(pub u128);

/// Builds a [`Key`] from words.
pub struct KeyHasher {
    a: DefaultHasher,
    b: DefaultHasher,
}

impl KeyHasher {
    /// A hasher for keys of one sort (`tag` keeps sorts apart).
    pub fn new(tag: &str) -> KeyHasher {
        let mut h = KeyHasher {
            a: DefaultHasher::new(),
            b: DefaultHasher::new(),
        };
        h.a.write_u8(0xa5);
        h.b.write_u8(0x5a);
        h.str(tag);
        h
    }

    pub fn str(&mut self, s: &str) {
        s.hash(&mut self.a);
        s.hash(&mut self.b);
    }

    pub fn u64(&mut self, x: u64) {
        self.a.write_u64(x);
        self.b.write_u64(x);
    }

    pub fn key(&mut self, k: Key) {
        self.a.write_u128(k.0);
        self.b.write_u128(k.0);
    }

    pub fn finish(&self) -> Key {
        Key(((self.a.finish() as u128) << 64) | self.b.finish() as u128)
    }
}

/// The key of a feature's own definition: its id and everything its kind
/// stores, a sketch's geometry and constraints included. The name, `hidden`,
/// `deactivated` and unknown fields are left out: they do not change what
/// the feature makes (failure messages take the names of the moment,
/// `Detail::with_names`; a deactivated feature is not run at all, and what
/// follows it reads it as missing, features.md §15).
pub fn definition_key(f: &Feature) -> Key {
    let mut h = KeyHasher::new("definition");
    h.u64(f.id.0);
    // Not where its boxes stand, nor what the last update gave.
    if let FeatureKind::Artisan(a) = &f.kind {
        h.str("Artisan");
        h.str(&format!("{:?}", a.graph.graph));
        return h.finish();
    }
    // `Debug` writes every field (no hand-written `Debug` in the document
    // types), floats exactly (shortest round trip), NaN as NaN.
    h.str(&format!("{:?}", f.kind));
    h.finish()
}

/// The key of a feature id that is not in the document.
pub fn missing_key(id: FeatureId) -> Key {
    let mut h = KeyHasher::new("missing");
    h.u64(id.0);
    h.finish()
}

/// The result of one feature, as the update made it.
#[derive(Clone, Debug)]
pub enum Step {
    /// A sketch: its plane, or why its support cannot be found; for a
    /// sketch with projected or intersected elements, what their update
    /// found (sketch-projection.md); and what its constraints blame when
    /// they cannot be met as the sketch stands (features.md §14, "An
    /// unsolved sketch").
    Sketch(
        Result<Plane, Failure>,
        Option<Arc<crate::projection::LinkUpdate>>,
        Option<crate::constrain::Unsolved>,
    ),
    /// A solid feature or a boolean: the tool it made (Pad, Pocket, Shaft,
    /// Groove, Hole, even when the body refused it), and the body after it
    /// or why it failed (the body then stays as it was).
    Solid {
        tool: Option<Arc<Body>>,
        result: Result<Arc<Body>, Failure>,
        /// Made, but with something left out: a pattern that could not
        /// re-apply a copy of a dress-up (features.md §13). The update
        /// keeps the result and reports this as the feature's failure.
        note: Option<Failure>,
        /// For a pattern, where its copies went: the update moves the
        /// threads they carry along (thread_tap.md, "Patterns").
        placed: Vec<crate::pattern::Placement>,
    },
    /// A reference element (Point, Line, Plane): what it is in space, or
    /// why it cannot be made (features.md §16).
    Reference(Result<crate::reference::Resolved, Failure>),
    /// A feature whose result is a sheet, a wire or points (Extract): that
    /// body with its names, or why it cannot be made (surfaces S0, G2);
    /// for a freeform feature, a warning its result is kept with (a stale
    /// Control Points) and what the update measured on it (freeform.rs).
    Geometry(
        Result<Arc<Body>, Failure>,
        Option<Failure>,
        Option<crate::freeform::Reading>,
        // An implicit result: its expression and mesh (implicit.rs).
        Option<Arc<crate::implicit::Made>>,
    ),
    /// A Pad, Pocket, Shaft, Groove, Hole, pattern or mirror acting on a
    /// Generative Texture result (texture_ops.rs): its tool (one feature's;
    /// none for a pattern), the result after it, and a warning it is kept with.
    Texture {
        tool: Option<Arc<Body>>,
        result: Result<Arc<crate::implicit::Made>, Failure>,
        note: Option<Failure>,
    },
    /// An Artisan feature: what its graph published, and the body, texture
    /// or points it gave the part.
    Graph {
        results: Arc<crate::artisan::Results>,
        given: Box<Step>,
    },
}

impl Step {
    /// The Generative Texture result it holds.
    fn made_mut(&mut self) -> Option<&mut Arc<crate::implicit::Made>> {
        match self {
            Step::Geometry(_, _, _, made) => made.as_mut(),
            Step::Texture { result, .. } => result.as_mut().ok(),
            Step::Graph { given, .. } => given.made_mut(),
            Step::Sketch(..) | Step::Solid { .. } | Step::Reference(_) => None,
        }
    }

    /// How long it took, if longer than making it from what was kept of its
    /// parts (the blocks of a graph).
    fn took(&self) -> f64 {
        match self {
            Step::Graph { results, .. } => results.took,
            _ => 0.0,
        }
    }
}

#[derive(Clone)]
struct Entry<T> {
    value: T,
    /// How long it took to compute, milliseconds.
    ms: f64,
    /// The update that used it last.
    used: u64,
    /// An earlier version of the program made it.
    earlier: bool,
}

/// How many feature results the cache keeps beyond those of the current
/// document (§14, "Bound").
pub const STEP_CAPACITY: usize = 1024;
/// How many tessellated body shapes it keeps beyond the current ones.
pub const SHAPE_CAPACITY: usize = 32;

/// The results of features and the shapes of bodies, by key. Memory only,
/// owned by the session; bounded (least recently used first out, never an
/// entry of the latest update).
pub struct UpdateCache {
    steps: HashMap<Key, Entry<Step>>,
    shapes: HashMap<Key, Entry<Shape>>,
    /// The keys of the results the update in progress (or the last one)
    /// used, in its order.
    latest: (Vec<(FeatureId, Key)>, Vec<Key>),
    /// The results saved with the very document the next update is of, by
    /// feature: they stand for it also under another key.
    saved: HashMap<FeatureId, KeptStep>,
    /// The number of the update in progress (or the last one).
    update: u64,
    /// Features run (not taken from the cache) since the cache was made.
    runs: u64,
    /// How long each feature took when it ran last, milliseconds.
    times: HashMap<FeatureId, f64>,
    /// This update was stopped: only results kept from before are given.
    stopped: bool,
    /// Only those are given in any update, until this is switched off.
    held: bool,
    /// Kept texture results get their expressions back (implicit/bound.rs).
    binds: bool,
    step_capacity: usize,
    shape_capacity: usize,
}

impl Default for UpdateCache {
    fn default() -> Self {
        UpdateCache::with_capacity(STEP_CAPACITY, SHAPE_CAPACITY)
    }
}

impl UpdateCache {
    pub fn with_capacity(steps: usize, shapes: usize) -> UpdateCache {
        UpdateCache {
            steps: HashMap::new(),
            shapes: HashMap::new(),
            latest: Default::default(),
            saved: HashMap::new(),
            update: 0,
            runs: 0,
            times: HashMap::new(),
            stopped: false,
            held: false,
            binds: false,
            step_capacity: steps,
            shape_capacity: shapes,
        }
    }

    /// A cache for a copy of the document: it begins with the results of
    /// this one, which both then share.
    pub fn for_a_copy(&self) -> UpdateCache {
        UpdateCache {
            steps: self.steps.clone(),
            shapes: self.shapes.clone(),
            update: self.update,
            ..UpdateCache::default()
        }
    }

    /// How many features ran (were not taken from the cache) so far.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// Keeps the times of the features that ran and gives every one the time
    /// of its last run.
    pub(crate) fn remember_times(&mut self, times: &mut [crate::timings::FeatureTime]) {
        for t in times {
            if t.ran {
                self.times.insert(t.feature, t.ms);
            }
            t.last_ms = self.times.get(&t.feature).copied();
        }
    }

    /// How many updates ran so far (cumulative, like [`UpdateCache::runs`]).
    pub fn updates(&self) -> u64 {
        self.update
    }

    /// How many feature results and body shapes are kept.
    pub fn len(&self) -> (usize, usize) {
        (self.steps.len(), self.shapes.len())
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty() && self.shapes.is_empty()
    }

    /// Starts an update.
    pub fn begin(&mut self) {
        self.update += 1;
        self.stopped = false;
        self.latest = Default::default();
    }

    /// The results the last update used, in its order.
    pub fn latest(&self) -> Results {
        let (steps, shapes) = &self.latest;
        Results {
            steps: steps
                .iter()
                .filter_map(|&(feature, key)| {
                    let e = self.steps.get(&key)?;
                    Some(KeptStep {
                        key,
                        step: e.value.clone(),
                        ms: e.ms,
                        feature: Some(feature),
                        earlier: e.earlier,
                    })
                })
                .collect(),
            shapes: shapes
                .iter()
                .filter_map(|&key| Some((key, self.shapes.get(&key)?.value.clone())))
                .collect(),
            state: None,
            odd: None,
        }
    }

    /// Takes results of an earlier run of the program, as if the last
    /// update had made them.
    pub fn put_back(&mut self, results: Results) {
        let used = self.update;
        for kept in results.steps {
            self.steps.entry(kept.key).or_insert(Entry {
                value: kept.step,
                ms: kept.ms,
                used,
                earlier: kept.earlier,
            });
        }
        for (key, value) in results.shapes {
            self.shapes.entry(key).or_insert(Entry {
                value,
                ms: 0.0,
                used,
                earlier: false,
            });
        }
    }

    /// [`UpdateCache::put_back`] of the results saved with the very document
    /// the next update is of: they stand for its features whatever their
    /// keys are now (an earlier version made the keys of what it held).
    pub fn put_back_saved(&mut self, results: Results) {
        let of = |s: &KeptStep| Some((s.feature?, s.clone()));
        self.saved = results.steps.iter().filter_map(of).collect();
        self.put_back(results);
    }

    /// How many of the results the last update used an earlier version of
    /// the program made.
    pub fn earlier(&self) -> usize {
        let steps = self.latest.0.iter().filter_map(|l| self.steps.get(&l.1));
        steps.filter(|e| e.earlier).count()
    }

    /// The result saved for `feature` becomes the one of `key`, with the
    /// shape of the body after it.
    fn take_saved(&mut self, feature: FeatureId, key: Key) {
        // While held, the update that computes the rest needs it too.
        let kept = match self.held {
            true => self.saved.get(&feature).cloned(),
            false => self.saved.remove(&feature),
        };
        let Some(kept) = kept else {
            return;
        };
        if self.steps.contains_key(&key) {
            return;
        }
        if let Some(shape) = self.shapes.get(&kept.key).map(|e| e.value.clone()) {
            self.shapes.entry(key).or_insert(Entry {
                value: shape,
                ms: 0.0,
                used: self.update,
                earlier: false,
            });
        }
        self.steps.insert(
            key,
            Entry {
                value: kept.step,
                ms: kept.ms,
                used: self.update,
                earlier: kept.earlier,
            },
        );
    }

    /// Whether updates run no feature: what has no result is left out, as
    /// after Cancel, for a [`UpdateCache::fork`] to compute.
    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    /// A cache with the same results, for an update of the same document on
    /// another thread. It takes the saved results along: the document here
    /// may change.
    pub fn fork(&mut self) -> UpdateCache {
        UpdateCache {
            steps: self.steps.clone(),
            shapes: self.shapes.clone(),
            saved: std::mem::take(&mut self.saved),
            update: self.update,
            ..UpdateCache::with_capacity(self.step_capacity, self.shape_capacity)
        }
    }

    /// `f` with this cache; the results saved with the document stand for the
    /// next update as if `f` had not used them.
    pub(crate) fn keeping_saved<T>(&mut self, f: impl FnOnce(&mut UpdateCache) -> T) -> T {
        let saved = self.saved.clone();
        let out = f(self);
        self.saved = saved;
        out
    }

    /// The document is no more the one the saved results are of.
    pub fn forget_saved(&mut self) {
        self.saved = HashMap::new();
    }

    /// `runs` features ran elsewhere for the document of this cache.
    pub fn count_runs(&mut self, runs: u64) {
        self.runs += runs;
    }

    /// Runs no more features in this update (Cancel, long-operations.md).
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// The result of `feature` stored under `key`, or `run`'s (counted and stored).
    /// `None` when the update was stopped before or while it ran.
    pub fn step(
        &mut self,
        feature: FeatureId,
        key: Key,
        run: impl FnOnce() -> Step,
    ) -> Option<Step> {
        self.try_step(feature, key, || Some(run()))
    }

    /// [`UpdateCache::step`] of what may have no result: nothing is stored
    /// then, and `None` given.
    pub fn try_step(
        &mut self,
        feature: FeatureId,
        key: Key,
        run: impl FnOnce() -> Option<Step>,
    ) -> Option<Step> {
        self.take_saved(feature, key);
        if let Some(e) = self.steps.get_mut(&key) {
            e.used = self.update;
            self.latest.0.push((feature, key));
            return Some(e.value.clone());
        }
        if self.stopped || self.held {
            return None;
        }
        self.runs += 1;
        let watch = Stopwatch::start();
        let Ok(value) = crate::progress::stoppable(run) else {
            self.stop();
            return None;
        };
        let value = value?;
        self.latest.0.push((feature, key));
        self.steps.insert(
            key,
            Entry {
                ms: watch.ms().max(value.took()),
                value: value.clone(),
                used: self.update,
                earlier: false,
            },
        );
        Some(value)
    }

    /// The result kept for `feature`, or under `key`, is that of an Artisan
    /// feature with what its graph published, or none: a file of an earlier
    /// version holds the body alone.
    pub(crate) fn keep_only_graph(&mut self, feature: FeatureId, key: Key) {
        let graph = |s: &Step| matches!(s, Step::Graph { .. });
        if self.saved.get(&feature).is_some_and(|k| !graph(&k.step)) {
            self.saved.remove(&feature);
        }
        if self.steps.get(&key).is_some_and(|e| !graph(&e.value)) {
            self.steps.remove(&key);
        }
    }

    /// Whether this update gives kept texture results their expressions
    /// back; see [`UpdateCache::bind`].
    pub fn binds(&self) -> bool {
        self.binds
    }

    /// The next updates give texture results that come without their
    /// expression one, where they stand in the part.
    pub fn bind(&mut self, on: bool) {
        self.binds = on;
    }

    /// The texture result just given is `made` from now on.
    pub(crate) fn put_bound(&mut self, made: Arc<crate::implicit::Made>) {
        let last = self.latest.0.last();
        let entry = last.and_then(|(_, key)| self.steps.get_mut(key));
        if let Some(slot) = entry.and_then(|e| e.value.made_mut()) {
            *slot = made;
        }
    }

    /// The last feature, a sketch, went along with its sources and is
    /// written into the document as it stands now, under `key`: this is its
    /// result there, where nothing is left to move.
    pub(crate) fn settle(&mut self, feature: FeatureId, key: Key, step: Step) {
        let Some(last) = self.latest.0.last_mut().filter(|l| l.0 == feature) else {
            return;
        };
        let before = self.steps.get(&last.1);
        let entry = Entry {
            value: step,
            ms: before.map_or(0.0, |e| e.ms),
            used: self.update,
            earlier: before.is_some_and(|e| e.earlier),
        };
        last.1 = key;
        self.steps.insert(key, entry);
    }

    /// The result of the last feature is not to be used again: it was made
    /// without something it reads.
    pub(crate) fn forget_last(&mut self) {
        if let Some((_, key)) = self.latest.0.pop() {
            self.steps.remove(&key);
        }
    }

    /// The shape of a body state, tessellated once.
    pub fn shape(&mut self, key: Key, make: impl FnOnce() -> Shape) -> Shape {
        self.latest.1.push(key);
        if let Some(e) = self.shapes.get_mut(&key) {
            e.used = self.update;
            return e.value.clone();
        }
        let watch = Stopwatch::start();
        let value = make();
        self.shapes.insert(
            key,
            Entry {
                value: value.clone(),
                ms: watch.ms(),
                used: self.update,
                earlier: false,
            },
        );
        value
    }

    /// Ends an update: drops the least recently used entries beyond the
    /// capacity, never one the update just used.
    pub fn end(&mut self) {
        if !self.held {
            self.saved = HashMap::new();
        }
        let update = self.update;
        trim(&mut self.steps, self.step_capacity, update);
        trim(&mut self.shapes, self.shape_capacity, update);
    }
}

fn trim<T>(map: &mut HashMap<Key, Entry<T>>, capacity: usize, update: u64) {
    if map.len() <= capacity {
        return;
    }
    let mut old: Vec<(u64, Key)> = map
        .iter()
        .filter(|(_, e)| e.used != update)
        .map(|(k, e)| (e.used, *k))
        .collect();
    old.sort_unstable_by_key(|o| o.0);
    let excess = map.len() - capacity;
    for (_, k) in old.into_iter().take(excess) {
        map.remove(&k);
    }
}

// ---- the update order, computed once per change of the structure ----------

/// What the update order is computed from, per feature: its id, whether it
/// is a body (1) or a geometrical set (2), its references and the body a
/// boolean operates.
type Signature = Vec<(FeatureId, u8, Vec<FeatureId>, Option<FeatureId>)>;

fn signature(
    features: &[Feature],
) -> impl Iterator<Item = (FeatureId, u8, Vec<FeatureId>, Option<FeatureId>)> + '_ {
    features.iter().map(|f| {
        (
            f.id,
            match f.kind {
                FeatureKind::Body => 1,
                FeatureKind::GeometricalSet(_) => 2,
                _ => 0,
            },
            f.kind.depends_on(),
            f.kind.boolean().map(|b| b.1),
        )
    })
}

/// The update order and the cyclic features, with each feature's position.
#[derive(Debug)]
pub struct Order {
    pub order: Vec<FeatureId>,
    pub cyclic: Vec<FeatureId>,
    position: HashMap<FeatureId, usize>,
}

impl Order {
    pub fn new(order: Vec<FeatureId>, cyclic: Vec<FeatureId>) -> Order {
        let position = order.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        Order {
            order,
            cyclic,
            position,
        }
    }

    /// The place of `id` in the order (`None`: cyclic or not there).
    pub fn position(&self, id: FeatureId) -> Option<usize> {
        self.position.get(&id).copied()
    }
}

/// The document's update order as last computed, with the structure it
/// was computed from (`Document::update_order`). A document whose structure
/// differs (any feature added, removed, moved or re-referenced) computes it
/// again; a changed value (a length, a sketch's geometry) does not.
#[derive(Default)]
pub struct OrderCache {
    cached: Mutex<Option<(Signature, Arc<Order>)>>,
}

impl Clone for OrderCache {
    fn clone(&self) -> Self {
        let cached = self.cached.lock().map(|c| c.clone()).unwrap_or(None);
        OrderCache {
            cached: Mutex::new(cached),
        }
    }
}

impl std::fmt::Debug for OrderCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OrderCache")
    }
}

impl OrderCache {
    /// The order for `features`, from the cache when their structure is the
    /// one it was computed from, else from `compute` (then kept).
    pub fn get(
        &self,
        features: &[Feature],
        compute: impl FnOnce() -> (Vec<FeatureId>, Vec<FeatureId>),
    ) -> Arc<Order> {
        let Ok(mut cached) = self.cached.lock() else {
            let (order, cyclic) = compute();
            return Arc::new(Order::new(order, cyclic));
        };
        if let Some((sig, order)) = cached.as_ref() {
            if sig.len() == features.len() && signature(features).zip(sig).all(|(a, b)| a == *b) {
                return order.clone();
            }
        }
        let (order, cyclic) = compute();
        let order = Arc::new(Order::new(order, cyclic));
        *cached = Some((signature(features).collect(), order.clone()));
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Document, Extrusion};

    #[test]
    fn the_update_order_is_computed_once_per_change_of_the_structure() {
        let mut doc = Document::new();
        let xy = doc.state.features[0].id;
        let pad = doc.add("Pad", FeatureKind::Pad(Extrusion::new(xy, 10.0)));
        let first = doc.order();
        assert!(Arc::ptr_eq(&first, &doc.order()), "asked again: the same");
        // A value is not structure.
        if let Some(FeatureKind::Pad(p)) = doc.feature_mut(pad).map(|f| &mut f.kind) {
            p.first.length = 25.0;
        }
        assert!(Arc::ptr_eq(&first, &doc.order()));
        // A new reference is.
        let yz = doc.state.features[1].id;
        if let Some(FeatureKind::Pad(p)) = doc.feature_mut(pad).map(|f| &mut f.kind) {
            p.sketch = yz;
        }
        let second = doc.order();
        assert!(!Arc::ptr_eq(&first, &second));
        // So is a new feature; the order is the computed one.
        doc.add("Pad", FeatureKind::Pad(Extrusion::new(xy, 5.0)));
        let third = doc.order();
        assert!(!Arc::ptr_eq(&second, &third));
        assert_eq!(third.order.len(), doc.state.features.len());
        assert_eq!(third.position(pad), Some(4));
        // A clone of the document starts with the same order.
        let copy = doc.clone();
        assert!(Arc::ptr_eq(&third, &copy.order()));
    }

    #[test]
    fn the_cache_drops_the_least_recently_used_results_beyond_its_bound() {
        let mut cache = UpdateCache::with_capacity(3, 0);
        let id = FeatureId(1);
        let step = || Step::Sketch(Err("err_ref_missing".into()), None, None);
        for round in 0..5u64 {
            cache.begin();
            // Two results used in every update, one new per update.
            for k in [1, 2, 100 + round] {
                cache.step(id, Key(k as u128), step);
            }
            cache.end();
            assert!(cache.len().0 <= 3, "{:?}", cache.len());
        }
        // 1 and 2 were used last: they are kept; they ran once.
        assert_eq!(cache.runs(), 2 + 5);
        cache.begin();
        cache.step(id, Key(1), step);
        cache.step(id, Key(2), step);
        cache.end();
        assert_eq!(cache.runs(), 7);
        // The results of one update are kept even beyond the bound.
        cache.begin();
        for k in 200..210u128 {
            cache.step(id, Key(k), step);
        }
        cache.end();
        assert_eq!(cache.len().0, 10);
    }

    #[test]
    fn a_held_cache_leaves_out_what_a_fork_then_computes() {
        let mut cache = UpdateCache::default();
        let (a, b) = (FeatureId(1), FeatureId(2));
        let step = || Step::Sketch(Err("err_ref_missing".into()), None, None);
        cache.begin();
        cache.step(a, Key(1), step);
        cache.end();
        cache.hold(true);
        cache.begin();
        assert!(cache.step(a, Key(1), step).is_some());
        assert!(cache.step(b, Key(2), step).is_none());
        cache.end();
        assert_eq!(cache.runs(), 1);
        let mut fork = cache.fork();
        fork.begin();
        assert!(fork.step(a, Key(1), step).is_some());
        assert!(fork.step(b, Key(2), step).is_some());
        fork.end();
        assert_eq!(fork.runs(), 1, "only what was left out");
        cache.put_back(fork.latest());
        cache.begin();
        assert!(cache.step(b, Key(2), step).is_some());
    }

    #[test]
    fn keys_tell_definitions_apart() {
        let mut doc = Document::new();
        let xy = doc.state.features[0].id;
        let pad = doc.add("Pad", FeatureKind::Pad(Extrusion::new(xy, 10.0)));
        let f = doc.feature(pad).unwrap().clone();
        let mut g = f.clone();
        assert_eq!(definition_key(&f), definition_key(&g));
        g.hidden = true;
        assert_eq!(
            definition_key(&f),
            definition_key(&g),
            "hiding is no change"
        );
        // The name is not in the key (features.md §15): a rename runs
        // nothing.
        g.name = "Pad.9".into();
        assert_eq!(
            definition_key(&f),
            definition_key(&g),
            "renaming is no change"
        );
        g.deactivated = true;
        assert_eq!(definition_key(&f), definition_key(&g));
        let mut h = f.clone();
        if let FeatureKind::Pad(p) = &mut h.kind {
            p.first.length = 10.000000000000002;
        }
        assert_ne!(
            definition_key(&f),
            definition_key(&h),
            "the last bit counts"
        );
    }
}
