// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the workspace does for the dialogs of a product that look at the
//! documents of its components (docs/design/product-drawing-options.md):
//! the structure the Bill of Material lists, and where the components the
//! user chose files for go (Insert at a Position).

use super::Workspace;
use crate::asm_requests::Insertion;
use crate::bill::{cost, Line, Node};
use crate::component_state::State;
use crate::doc::Document;
use crate::numbering::reference_key;
use crate::params::costing::PartCost;
use crate::price::Sum;
use crate::product::{Component, ComponentId, Link, LinkKind, Placement, Product, Source};
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// How deep sub-products are followed: one that holds itself ends here.
const DEEPEST: usize = 16;

/// The items of catalogues the graphs of a part use.
fn items_of(doc: &Document) -> Vec<Node> {
    doc.bought().iter().map(Node::of_item).collect()
}

impl Workspace {
    /// The bill of material dialog that is open follows its product.
    pub(super) fn sync_bills(&mut self) {
        for i in 0..self.docs.len() {
            if !matches!(
                self.docs[i].session.active_id(),
                Some("asm_bill" | "part_bill")
            ) {
                continue;
            }
            let doc = &self.docs[i].session.cx.doc;
            // Of a part: what is bought for it.
            let (nodes, weighed) = match doc.product() {
                Some(p) => (
                    self.nodes(p, &p.components, State::TOP, true, 0),
                    self.weigh(i, 0),
                ),
                None => (items_of(doc), Sum::default()),
            };
            let s = &mut self.docs[i].session;
            let live = &mut s.cx.constraints;
            if live.structure != nodes || live.weighed != weighed {
                (live.structure, live.weighed) = (nodes, weighed);
                if let Some(cmd) = s.active.as_mut() {
                    cmd.sync(&mut s.cx);
                }
            }
        }
    }

    /// What product `doc` is made of, as its lists count it; `None`: it is no
    /// product.
    pub(super) fn structure_of(&self, doc: &Document) -> Option<Vec<Node>> {
        let p = doc.product()?;
        Some(self.nodes(p, &p.components, State::TOP, true, 0))
    }

    fn nodes(
        &self,
        p: &Product,
        list: &[Component],
        above: State,
        own: bool,
        depth: usize,
    ) -> Vec<Node> {
        if depth > DEEPEST {
            return Vec::new();
        }
        list.iter()
            .map(|c| (c, above.below(c)))
            .filter(|(_, state)| state.listed)
            .map(|(c, state)| {
                let part_number = self.reference_of(p, c);
                let mut node = Node {
                    component: own.then_some(c.id),
                    line: Line {
                        part_number,
                        number: c.number.clone(),
                        ..Line::default()
                    },
                    // Of one that weighs nothing: 0 kg, which is known.
                    mass: match state.weighs {
                        true => self.weigh_component(c, depth).whole(),
                        false => Some(0.0),
                    },
                    hidden: !state.drawn,
                    lifted: c.lifted,
                    ..Node::default()
                };
                match &c.source {
                    Source::Component {
                        name, components, ..
                    } => {
                        node.key = format!("#{name}");
                        node.product = true;
                        node.below = self.nodes(p, components, state, own, depth + 1);
                        node.cost = cost(&node.below);
                    }
                    Source::Document(id) => {
                        node.key = reference_key(c);
                        node.product = p.link(id).is_some_and(|l| l.kind == LinkKind::Product);
                        node.cost = PartCost::unknown();
                        if let Some(k) = self.index_shown(c) {
                            let doc = &self.docs[k].session.cx.doc;
                            let of = &doc.state.properties;
                            node.line.description = of.description.clone().unwrap_or_default();
                            node.line.nomenclature = of.nomenclature.clone().unwrap_or_default();
                            node.line.revision = of.revision.clone().unwrap_or_default();
                            let material = self.material_of(k).or_else(|| of.material.clone());
                            node.line.material = material.unwrap_or_default();
                            if let Some(sub) = doc.product() {
                                let below = &sub.components;
                                node.below = self.nodes(sub, below, state, false, depth + 1);
                                if c.lifted {
                                    // Its numbers are not of the list they go into.
                                    node.below.iter_mut().for_each(|n| n.line.number = None);
                                }
                                node.cost = cost(&node.below);
                            } else {
                                if let Some(own) = doc.part_cost() {
                                    node.cost = own;
                                }
                                node.with = items_of(doc);
                            }
                        } else if let Some(card) = p.card(c).filter(|_| c.unloaded) {
                            node.line.description = card.description.clone();
                            node.line.nomenclature = card.nomenclature.clone();
                            node.line.revision = card.revision.clone();
                            node.line.material = card.material.clone();
                        }
                    }
                }
                node
            })
            .collect()
    }

    /// The product Insert at a Position asked files for, and where in it
    /// they go; none when it waits for no files.
    pub(super) fn placed_target(
        &mut self,
    ) -> Option<(super::DocumentId, Option<ComponentId>, Insertion)> {
        let waiting = self
            .docs
            .iter_mut()
            .find(|d| d.session.cx.constraints.insertion.is_some())?;
        let id = waiting.id;
        let live = &mut waiting.session.cx.constraints;
        Some((id, live.active, live.insertion.take()?))
    }

    /// The instances `r` makes of `links` in product document `j` below
    /// `parent`, each with its place there.
    pub(super) fn placed_links(
        &self,
        j: usize,
        parent: Option<ComponentId>,
        links: Vec<Link>,
        r: &Insertion,
    ) -> Vec<(Link, Placement)> {
        let p = self.docs[j].session.cx.doc.product();
        let back = parent
            .and_then(|c| p?.world(c))
            .map_or_else(Transform::identity, |t| t.inverse());
        let mut out = Vec::new();
        // The end of the row so far: the next one starts `gap` behind it.
        let mut end: Option<f64> = None;
        for link in links {
            let (low, high) = self.extent(&link.id).unwrap_or((0.0, 0.0));
            for _ in 0..r.each.max(1) {
                let along = match end {
                    Some(e) if r.beside => e + r.gap - low,
                    _ => 0.0,
                };
                end = Some(along + high);
                let at = Transform::translation(r.at + DVec3::X * along).then(&back);
                out.push((link.clone(), Placement::from_transform(&at)));
            }
        }
        out
    }

    /// How far the open document `id` reaches along its X axis.
    fn extent(&self, id: &str) -> Option<(f64, f64)> {
        let k = self.index_permanent(id)?;
        let shapes = &self.docs[k].session.cx.build.shapes;
        shapes
            .iter()
            .filter_map(|s| s.extents())
            .map(|(lo, hi)| (lo.x, hi.x))
            .reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
    }
}
