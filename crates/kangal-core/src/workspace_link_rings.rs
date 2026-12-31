// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings of links between parts (docs/design/in-context.md, "Rings"): a link
//! whose source rests on what the link itself makes is not followed, since the
//! part would grow a little at every update and never come to rest.
//!
//! The usual ring runs through a place and is not seen on the features alone:
//! the pad of a housing goes up to its cover, and the cover lies on that pad. So
//! the places of components are nodes too. A component is placed by those that
//! are nearer to a fixed one than it is; without a fixed one, to the first.

use super::{DocumentId, Workspace};
use crate::asm_constraint::ElementRef;
use crate::asm_datum::ElementName;
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::in_context::{self, Link, SceneKey};
use crate::naming::SubName;
use crate::product::{ComponentId, Product};
use crate::variant::document_of;
use std::collections::{BTreeMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Node {
    /// A feature of an open part.
    Feature(DocumentId, FeatureId),
    /// Where a component of an open product is.
    Place(DocumentId, ComponentId),
}

/// A ring: the document and the link in it, and the way in words.
pub(super) type Ring = (DocumentId, FeatureId, String);

/// The rings found last, and in what state of the documents.
#[derive(Default)]
pub(super) struct Seen {
    key: SceneKey,
    rings: Vec<Ring>,
}

/// The features whose faces `name` is told by.
fn makers(name: &SubName) -> Vec<FeatureId> {
    Reference::Sub(name.clone()).features()
}

/// How many constraints each component is away from a fixed one.
fn depths(p: &Product) -> BTreeMap<ComponentId, usize> {
    let all = p.all();
    let fixed = all.iter().map(|c| c.id).filter(|c| p.is_fixed(*c));
    let mut out: BTreeMap<ComponentId, usize> = fixed.map(|c| (c, 0)).collect();
    if out.is_empty() {
        out.extend(all.first().map(|c| (c.id, 0)));
    }
    let mut queue: VecDeque<ComponentId> = out.keys().copied().collect();
    while let Some(c) = queue.pop_front() {
        let next = out[&c] + 1;
        for other in beside(p, c) {
            if !out.contains_key(&other.component) {
                out.insert(other.component, next);
                queue.push_back(other.component);
            }
        }
    }
    out
}

/// The elements of other components that constraints join to component `c`.
fn beside(p: &Product, c: ComponentId) -> Vec<&ElementRef> {
    let holds = p.constraints.iter().filter(|k| k.active);
    let holds = holds.filter(|k| k.elements.iter().any(|e| e.component == c));
    let of = holds.flat_map(|k| k.elements.iter());
    of.filter(|e| e.component != c).collect()
}

impl Workspace {
    /// The links of open parts that come back to themselves; looked for again
    /// when a document has changed.
    pub(super) fn link_rings(&mut self) -> Vec<Ring> {
        let key = self.scene_key("");
        if self.rings.key != key {
            let rings = self.find_rings();
            self.rings = Seen { key, rings };
        }
        self.rings.rings.clone()
    }

    fn find_rings(&self) -> Vec<Ring> {
        let mut out = Vec::new();
        for e in &self.docs {
            let features = &e.session.cx.doc.state.features;
            for f in features.iter().filter(|f| follows(&f.kind)) {
                if let Some(way) = self.way_back(Node::Feature(e.id, f.id)) {
                    let words: Vec<String> = way.iter().map(|n| self.node_words(*n)).collect();
                    out.push((e.id, f.id, words.join(" -> ")));
                }
            }
        }
        out
    }

    /// The shortest way from `start` over what it reads back to it.
    fn way_back(&self, start: Node) -> Option<Vec<Node>> {
        let mut seen: HashSet<Node> = HashSet::from([start]);
        let mut from: Vec<(Node, usize)> = vec![(start, 0)];
        let mut k = 0;
        while k < from.len() {
            for next in self.reads(from[k].0) {
                if next == start {
                    // Read from its end, which is the start too.
                    let mut way = vec![start];
                    let mut at = k;
                    while at != 0 {
                        way.push(from[at].0);
                        at = from[at].1;
                    }
                    way.push(start);
                    way.reverse();
                    return Some(way);
                }
                if seen.insert(next) {
                    from.push((next, k));
                }
            }
            k += 1;
        }
        None
    }

    /// What `node` is made from.
    fn reads(&self, node: Node) -> Vec<Node> {
        match node {
            Node::Feature(d, id) => {
                let doc = self.document(d).map(|s| &s.cx.doc);
                let Some(f) = doc.and_then(|doc| doc.feature(id)) else {
                    return Vec::new();
                };
                match in_context::link_of(&f.kind).filter(|l| !l.frozen) {
                    Some(link) => self.link_reads(link),
                    None => {
                        let of = f.kind.depends_on().into_iter();
                        of.map(|g| Node::Feature(d, g)).collect()
                    }
                }
            }
            Node::Place(d, c) => self.place_reads(d, c),
        }
    }

    /// The open document of the instance at `path`; of a row or a version that
    /// is shown there, the document it is made from.
    fn file_at(&self, product: DocumentId, path: &[ComponentId]) -> Option<DocumentId> {
        let p = self.document(product)?.cx.doc.product()?;
        let (_, id) = self.path_transform(p, path)?;
        self.find_permanent(document_of(&id))
    }

    fn link_reads(&self, link: &Link) -> Vec<Node> {
        let mut out = Vec::new();
        for path in [&link.source, &link.instance] {
            let mut at = self.find_permanent(&link.product);
            for c in path {
                let Some(d) = at else { break };
                out.push(Node::Place(d, *c));
                at = self.file_at(d, &[*c]);
            }
        }
        let product = self.find_permanent(&link.product);
        let Some(d) = product.and_then(|p| self.file_at(p, &link.source)) else {
            return out;
        };
        let offers = self.document(d).map(|s| &s.cx.doc.state.offers);
        let offer = link.offer.as_ref().zip(offers);
        let offer = offer.and_then(|(o, all)| all.find(o, true));
        let (feature, element) = match offer {
            Some(o) => (o.feature, o.element.as_ref()),
            None => (link.feature, link.element.as_ref()),
        };
        let of = element.map_or_else(|| vec![feature], makers);
        out.extend(of.into_iter().map(|f| Node::Feature(d, f)));
        out
    }

    fn place_reads(&self, d: DocumentId, c: ComponentId) -> Vec<Node> {
        let Some(p) = self.document(d).and_then(|s| s.cx.doc.product()) else {
            return Vec::new();
        };
        if p.is_fixed(c) {
            return Vec::new();
        }
        let depths = depths(p);
        let depth = |c: ComponentId| depths.get(&c).copied().unwrap_or(usize::MAX);
        let mut out = Vec::new();
        for e in beside(p, c) {
            if depth(e.component) >= depth(c) {
                continue;
            }
            out.push(Node::Place(d, e.component));
            let mut path = vec![e.component];
            path.extend(&e.path);
            let Some(part) = self.file_at(d, &path) else {
                continue;
            };
            let of = match &e.name {
                ElementName::Topology(name) => makers(name),
                ElementName::Datum { datum } => datum.feature.into_iter().collect(),
            };
            out.extend(of.into_iter().map(|f| Node::Feature(part, f)));
        }
        out
    }

    /// `Housing\Pad.1`, `Cover.1`.
    fn node_words(&self, node: Node) -> String {
        let (Node::Feature(d, _) | Node::Place(d, _)) = node;
        let Some(doc) = self.document(d).map(|s| &s.cx.doc) else {
            return String::new();
        };
        match node {
            Node::Feature(_, id) => {
                let name = doc.feature(id).map_or("", |f| f.name.as_str());
                format!("{}\\{name}", crate::part_number::of(doc))
            }
            Node::Place(_, c) => {
                let component = doc.product().and_then(|p| p.component(c));
                component.map(|c| c.instance.clone()).unwrap_or_default()
            }
        }
    }
}

/// Is it a link that follows its source?
fn follows(kind: &FeatureKind) -> bool {
    in_context::link_of(kind).is_some_and(|l| !l.frozen)
}
