// SPDX-License-Identifier: AGPL-3.0-or-later
//! The update order of a document and what depends on what
//! (docs/design/features.md §14).

use super::{Document, FeatureId, FeatureKind};

impl Document {
    /// The features the update does not apply because they come after the
    /// In Work Object in its body (features.md §15), and every feature that
    /// depends on one of them, in list order. Empty when the In Work Object
    /// is a body.
    pub fn after_in_work_features(&self) -> Vec<FeatureId> {
        let Some(iw) = self.in_work_feature() else {
            return Vec::new();
        };
        let Some(body) = self.body_of(iw) else {
            return Vec::new();
        };
        let members = self.members(body);
        let at = members.iter().position(|&m| m == iw).unwrap_or(0);
        let mut out: Vec<FeatureId> = members[at + 1..].to_vec();
        loop {
            let more: Vec<FeatureId> = self
                .state
                .features
                .iter()
                .filter(|f| !out.contains(&f.id))
                .filter(|f| f.kind.depends_on().iter().any(|d| out.contains(d)))
                .map(|f| f.id)
                .collect();
            if more.is_empty() {
                break;
            }
            out.extend(more);
        }
        out.sort_by_key(|&id| self.index(id));
        out
    }

    /// The boolean feature that operates `body`, if one does.
    pub fn operated_by(&self, body: FeatureId) -> Option<FeatureId> {
        self.state
            .features
            .iter()
            .find(|f| f.kind.boolean().is_some_and(|b| b.1 == body))
            .map(|f| f.id)
    }

    /// The update order (docs/design/features.md §12): a topological order,
    /// smallest list index first, of: each feature of a body after the one
    /// before it, every reference ([`FeatureKind::depends_on`]), and the
    /// last feature of an operated body before its boolean. Features caught
    /// in a cycle are left out of the order and returned second. A part
    /// with one body updates in list order.
    pub fn update_order(&self) -> (Vec<FeatureId>, Vec<FeatureId>) {
        let order = self.order();
        (order.order.clone(), order.cyclic.clone())
    }

    /// The update order with each feature's place, computed once per change
    /// of the document's structure (features.md §14).
    pub fn order(&self) -> std::sync::Arc<crate::update::Order> {
        self.order
            .get(&self.state.features, || self.compute_update_order())
    }

    fn compute_update_order(&self) -> (Vec<FeatureId>, Vec<FeatureId>) {
        let features = &self.state.features;
        let n = features.len();
        let after = self.followers();
        let mut needs = vec![0usize; n];
        for &j in after.iter().flatten() {
            needs[j] += 1;
        }
        // Kahn, smallest index first.
        let mut ready: std::collections::BTreeSet<usize> =
            (0..n).filter(|&i| needs[i] == 0).collect();
        let mut order = Vec::with_capacity(n);
        while let Some(i) = ready.pop_first() {
            order.push(features[i].id);
            for &j in &after[i] {
                needs[j] -= 1;
                if needs[j] == 0 {
                    ready.insert(j);
                }
            }
        }
        let cyclic = features
            .iter()
            .map(|f| f.id)
            .filter(|id| !order.contains(id))
            .collect();
        (order, cyclic)
    }

    /// For every feature, by its place in the list, those that must update
    /// after it: the next one of its body and what reads it.
    fn followers(&self) -> Vec<Vec<usize>> {
        self.followers_among(&|_| true)
    }

    /// [`Self::followers`] of the features at the places `counts` holds for;
    /// the others follow nothing and are passed over.
    pub(crate) fn followers_among(&self, counts: &dyn Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let features = &self.state.features;
        let at = |id: FeatureId| features.iter().position(|f| f.id == id);
        let mut after: Vec<Vec<usize>> = vec![Vec::new(); features.len()];
        let mut edge = |from: usize, to: usize| {
            if from != to && !after[from].contains(&to) {
                after[from].push(to);
            }
        };
        let mut previous: Option<usize> = None;
        for (i, f) in features.iter().enumerate() {
            if !counts(i) {
                continue;
            }
            match f.kind {
                FeatureKind::Body => previous = Some(i),
                // A geometrical set is not ordered by history: its members
                // follow only what they depend on (features.md §16).
                FeatureKind::GeometricalSet(_) => previous = None,
                _ => {
                    if let Some(p) = previous {
                        edge(p, i);
                    }
                    if previous.is_some() {
                        previous = Some(i);
                    }
                }
            }
            for d in f.kind.depends_on() {
                if let Some(j) = at(d) {
                    edge(j, i);
                }
            }
            if let Some((_, body)) = f.kind.boolean() {
                let last = self.members(body).last().copied().unwrap_or(body);
                if let Some(j) = at(last) {
                    edge(j, i);
                }
            }
            for body in f.kind.whole_bodies() {
                if let Some(j) = self.members(body).last().copied().and_then(at) {
                    edge(j, i);
                }
            }
            // A feature acting on a texture follows the result it takes.
            if let Some(j) = self.texture_target(f.id).and_then(at) {
                edge(j, i);
            }
        }
        after
    }

    /// May feature `me` not use `f`: is `f` the feature itself or one that
    /// must update after it (the upstream rule while redefining)? What
    /// merely stands later, a face of a body drawn afterwards, may be used:
    /// it updates first from then on. A missing `f` is not downstream (it
    /// fails as missing), and nothing is downstream of a `me` that is not in the document yet
    /// (a new feature's dialog, which uses a placeholder id): every existing
    /// feature comes before it.
    pub fn is_downstream(&self, f: FeatureId, me: FeatureId) -> bool {
        if self.feature(me).is_none() {
            return false;
        }
        f == me || (self.feature(f).is_some() && !self.precedes(f, me) && self.follows(f, me))
    }

    /// Must `f` update after `me`, directly or through others?
    fn follows(&self, f: FeatureId, me: FeatureId) -> bool {
        let (Some(f), Some(me)) = (self.index(f), self.index(me)) else {
            return false;
        };
        let after = self.followers();
        let mut seen = vec![false; after.len()];
        let mut open = vec![me];
        while let Some(i) = open.pop() {
            for &j in &after[i] {
                if j == f {
                    return true;
                }
                if !std::mem::replace(&mut seen[j], true) {
                    open.push(j);
                }
            }
        }
        false
    }

    /// A feature that waits for itself, and those it waits through: each reads
    /// the one before it, the first the last. Empty when `f` is in no cycle.
    pub fn ring_through(&self, f: FeatureId) -> Vec<FeatureId> {
        let Some(own) = self.index(f) else {
            return Vec::new();
        };
        let after = self.followers();
        let mut from: Vec<Option<usize>> = vec![None; after.len()];
        let mut open = std::collections::VecDeque::from([own]);
        while let Some(i) = open.pop_front() {
            if after[i].contains(&own) {
                let back = std::iter::successors(Some(i), |i| match *i == own {
                    true => None,
                    false => from[*i],
                });
                let mut ring: Vec<_> = back.map(|i| self.state.features[i].id).collect();
                ring.reverse();
                return ring;
            }
            for &j in &after[i] {
                if j != own && from[j].is_none() {
                    from[j] = Some(i);
                    open.push_back(j);
                }
            }
        }
        Vec::new()
    }

    /// Does `a` come before `b` in the update order? A feature caught in a
    /// cycle comes before nothing and after nothing.
    pub fn precedes(&self, a: FeatureId, b: FeatureId) -> bool {
        let order = self.order();
        matches!((order.position(a), order.position(b)), (Some(i), Some(j)) if i < j)
    }

    /// Features that reference `id` directly.
    pub fn users_of(&self, id: FeatureId) -> Vec<FeatureId> {
        self.state
            .features
            .iter()
            .filter(|f| f.kind.depends_on().contains(&id))
            .map(|f| f.id)
            .collect()
    }
}
