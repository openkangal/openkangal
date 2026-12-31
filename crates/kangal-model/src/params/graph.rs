// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values, features and measures as one graph (docs/design/values.md). A
//! value reads what its formula names, a feature its driven values and what
//! it is built on, and a measure that a formula reads the bodies it measures
//! as they are just after the last feature above it. From it follow the order
//! of the update and the circles, told with the names in them.

use super::expr::FormulaError;
use super::order::{knots, reach, way, way_round, work_order};
use super::{ParamRef, Relation};
use crate::doc::{Document, FeatureId, FeatureKind};
use std::collections::BTreeMap;

/// One thing of the graph.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Node {
    Value(ParamRef),
    /// A feature or a kept measure.
    Feature(FeatureId),
}

/// Who reads whom, in the order of the tree.
pub struct ValueGraph {
    nodes: Vec<Node>,
    reads: Vec<Vec<usize>>,
}

impl ValueGraph {
    fn place(&self, node: &Node) -> Option<usize> {
        self.nodes.iter().position(|n| n == node)
    }

    /// `ids` in the order they can be worked out; those in a circle or behind
    /// one are left out.
    pub(crate) fn in_order(&self, ids: &[FeatureId]) -> Vec<FeatureId> {
        let (order, _) = work_order(&self.reads);
        let features = order.into_iter().filter_map(|i| match self.nodes[i] {
            Node::Feature(id) => Some(id),
            Node::Value(_) => None,
        });
        features.filter(|id| ids.contains(id)).collect()
    }

    /// The features `id` reads, at once or through others.
    pub(crate) fn features_before(&self, id: FeatureId) -> Vec<FeatureId> {
        let Some(at) = self.place(&Node::Feature(id)) else {
            return Vec::new();
        };
        let seen = reach(&self.reads, at);
        let read = self.nodes.iter().zip(seen).filter(|(_, seen)| *seen);
        read.filter_map(|(n, _)| match n {
            Node::Feature(f) if *f != id => Some(*f),
            _ => None,
        })
        .collect()
    }

    /// The names round the circle `node` is in; for one that only hangs
    /// behind a circle, round that one.
    fn round(&self, doc: &Document, node: &Node) -> Option<Vec<String>> {
        let at = self.place(node)?;
        let round = way_round(&self.reads, at).or_else(|| {
            let (_, left) = work_order(&self.reads);
            let all: Vec<usize> = knots(&self.reads, &left).concat();
            let first = *way(&self.reads, at, &all)?.last()?;
            way_round(&self.reads, first)
        })?;
        Some(round.into_iter().map(|i| self.name(doc, i)).collect())
    }

    fn name(&self, doc: &Document, i: usize) -> String {
        match &self.nodes[i] {
            Node::Value(r) => doc.param_label(r),
            Node::Feature(id) => doc
                .feature(*id)
                .map_or_else(|| format!("#{}", id.0), |f| f.name.clone()),
        }
    }

    /// Why measure `id` has no place in the order.
    pub(crate) fn circle_at(&self, doc: &Document, id: FeatureId) -> Option<FormulaError> {
        self.round(doc, &Node::Feature(id)).map(FormulaError::Cycle)
    }
}

impl Document {
    /// The feature after which kept measure `id` measures when a formula
    /// reads it: the one stored in it, else the last one made before it.
    pub fn measured_after(&self, id: FeatureId) -> Option<FeatureId> {
        let FeatureKind::Measure(def) = &self.feature(id)?.kind else {
            return None;
        };
        if let Some(own) = def.after.filter(|f| self.feature(*f).is_some()) {
            return Some(own);
        }
        let made = self.state.features.iter();
        made.filter(|f| f.id < id && f.kind.is_solid_feature())
            .map(|f| f.id)
            .max()
    }

    /// The features measure `id` measures.
    fn measured_features(&self, id: FeatureId) -> Vec<FeatureId> {
        let Some(f) = self.feature(id) else {
            return Vec::new();
        };
        let after = self.measured_after(id);
        let mut out: Vec<FeatureId> = Vec::new();
        let mut add = |f: FeatureId| {
            if f != id && !out.contains(&f) {
                out.push(f);
            }
        };
        for d in f.kind.depends_on() {
            add(d);
            let body = match self.is_body(d) {
                true => Some(d),
                false => self
                    .body_of(d)
                    .filter(|_| self.feature(d).is_some_and(|f| f.kind.is_solid_feature())),
            };
            let Some(body) = body else { continue };
            add(body);
            let members = self.members(body);
            // The whole body when the measure stands behind none of it.
            let last = after.and_then(|a| members.iter().position(|&m| m == a));
            let above = &members[..last.map_or(members.len(), |i| i + 1)];
            let is_solid = |m: &&FeatureId| {
                let own = self.feature(**m);
                own.is_some_and(|f| !matches!(f.kind, FeatureKind::Measure(_)))
            };
            above.iter().filter(is_solid).for_each(|&m| add(m));
        }
        out
    }

    /// The kept measures a formula, a rule or a check reads.
    pub fn read_measures(&self) -> Vec<FeatureId> {
        self.measures_read_by(&self.state.parameters.relations)
    }

    fn measures_read_by(&self, relations: &[Relation]) -> Vec<FeatureId> {
        let is_measure = |id: &FeatureId| {
            let own = self.feature(*id);
            own.is_some_and(|f| matches!(f.kind, FeatureKind::Measure(_)))
        };
        let has_any = self.state.features.iter().any(|f| is_measure(&f.id));
        if !has_any {
            return Vec::new();
        }
        let mut refs = self.reads_of_drivers(relations);
        for c in self.state.parameters.checks.iter() {
            let cond = super::condition::parse(&c.condition, &|_| None);
            refs.extend(cond.map(|c| c.refs()).unwrap_or_default());
        }
        let mut out: Vec<FeatureId> = refs.iter().filter_map(ParamRef::feature_id).collect();
        out.retain(is_measure);
        out.sort_by_key(|&f| self.index(f));
        out.dedup();
        out
    }

    /// The graph of this document with these formulas.
    pub(crate) fn value_graph(&self, relations: &[Relation]) -> ValueGraph {
        let drivers = self.dependences_with(relations);
        // In the order of the tree: the user parameters, then each feature
        // after the values that drive it.
        let place = |n: &Node| match n {
            Node::Value(ParamRef::User(id)) => {
                let user = &self.state.parameters.user;
                (0, user.iter().position(|p| p.id == *id).unwrap_or(0))
            }
            Node::Value(ParamRef::Feature { feature, .. }) => {
                (1 + self.index(*feature).unwrap_or(usize::MAX - 1), 0)
            }
            Node::Feature(id) => (1 + self.index(*id).unwrap_or(usize::MAX - 1), 1),
        };
        let mut nodes: Vec<Node> = Vec::new();
        for (target, reads) in &drivers {
            nodes.push(Node::Value(target.clone()));
            nodes.extend(reads.iter().cloned().map(Node::Value));
        }
        nodes.extend(self.state.features.iter().map(|f| Node::Feature(f.id)));
        nodes.sort();
        nodes.dedup();
        nodes.sort_by_cached_key(place);
        let at: BTreeMap<Node, usize> = nodes.iter().cloned().zip(0..).collect();
        let mut reads: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        let mut edge = |from: Node, to: Node| {
            if let (Some(&from), Some(&to)) = (at.get(&from), at.get(&to)) {
                if !reads[from].contains(&to) {
                    reads[from].push(to);
                }
            }
        };
        let is_measure = |id: FeatureId| {
            let own = self.feature(id);
            own.is_some_and(|f| matches!(f.kind, FeatureKind::Measure(_)))
        };
        for (target, read) in &drivers {
            if let Some(f) = target.feature_id() {
                edge(Node::Feature(f), Node::Value(target.clone()));
            }
            for r in read {
                edge(Node::Value(target.clone()), Node::Value(r.clone()));
            }
        }
        for n in &nodes {
            if let Node::Value(ParamRef::Feature { feature, .. }) = n {
                if is_measure(*feature) {
                    edge(n.clone(), Node::Feature(*feature));
                }
            }
        }
        let features = &self.state.features;
        let is_built = |i: usize| !is_measure(features[i].id);
        for (from, after) in self.followers_among(&is_built).iter().enumerate() {
            for &to in after {
                edge(
                    Node::Feature(features[to].id),
                    Node::Feature(features[from].id),
                );
            }
        }
        for f in features.iter().filter(|f| is_measure(f.id)) {
            for d in self.measured_features(f.id) {
                edge(Node::Feature(f.id), Node::Feature(d));
            }
        }
        ValueGraph { nodes, reads }
    }

    /// The circle that goes through `target` and a measure with these
    /// formulas. Circles of values alone are found where they are worked out.
    pub(super) fn circle_of(
        &self,
        relations: &[Relation],
        target: &ParamRef,
    ) -> Option<FormulaError> {
        if self.measures_read_by(relations).is_empty() {
            return None;
        }
        let graph = self.value_graph(relations);
        let at = graph.place(&Node::Value(target.clone()))?;
        way_round(&graph.reads, at)?;
        graph
            .round(self, &Node::Value(target.clone()))
            .map(FormulaError::Cycle)
    }

    /// Any circle through a measure, as the document is.
    pub(super) fn any_circle(&self) -> Option<FormulaError> {
        if self.read_measures().is_empty() {
            return None;
        }
        let graph = self.value_graph(&self.state.parameters.relations);
        let (_, left) = work_order(&graph.reads);
        let knots = knots(&graph.reads, &left);
        let start = *knots.first()?.first()?;
        let node = graph.nodes[start].clone();
        graph.round(self, &node).map(FormulaError::Cycle)
    }
}
