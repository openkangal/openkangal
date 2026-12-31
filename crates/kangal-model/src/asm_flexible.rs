// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flexible sub-assemblies and the instance path (docs/design/assembly.md
//! "Flexible sub-assemblies", "Elements inside a sub-product").
//!
//! An instance of a product document is rigid by default: the product it
//! is in moves it as one. Made flexible, its own components move apart
//! from it: the instance keeps where each of them is (`Component::inner`),
//! the document it is an instance of does not change, and the document's
//! constraints hold between them. Such a component inside an instance has
//! an id of its own here ([`inner_id`]), which the placements, the moves
//! and the solver take as any other component id.

use crate::asm_constraint::{element_of_sub, Element};
use crate::asm_constraint::{Constraint, ConstraintId, ConstraintKind, ElementRef, Member};
use crate::asm_datum::{Data, ElementName};
use crate::build::Shape;
use crate::command::{ModelCx, SelItem};
use crate::doc::FeatureId;
use crate::product::{component_of, part_id, part_of, view_id};
use crate::product::{Component, ComponentId, Placement, Product};
use kangal_kernel::transform::Transform;
use std::collections::BTreeMap;

/// The bits of a component id proper; an inner id holds the component of
/// the document above them.
const OWN_BITS: u32 = 32;

/// The id of component `child` of the document that component `c` is an
/// instance of, as a component of the product `c` is in.
pub fn inner_id(c: ComponentId, child: ComponentId) -> ComponentId {
    c | (child << OWN_BITS)
}

/// The instance and the component inside it an [`inner_id`] stands for.
pub fn inner_of(id: ComponentId) -> Option<(ComponentId, ComponentId)> {
    let child = id >> OWN_BITS;
    (child != 0).then_some((id & ((1 << OWN_BITS) - 1), child))
}

/// Where component `c` of a document is, in the frame of what holds it,
/// when an instance of the document keeps the places `inner`.
pub fn local_of(c: &Component, inner: &[Member]) -> Transform {
    inner
        .iter()
        .find(|m| m.component == c.id)
        .map_or(c.placement, |m| m.at)
        .transform()
        .unwrap_or_default()
}

/// Where component `id` of document `p` is in the frame of an instance of
/// it that keeps the places `inner`.
pub fn world_in(p: &Product, inner: &[Member], id: ComponentId) -> Option<Transform> {
    let mut t = local_of(p.component(id)?, inner);
    let mut at = id;
    while let Some(parent) = p.parent_of(at) {
        t = t.then(&local_of(p.component(parent)?, inner));
        at = parent;
    }
    Some(t)
}

/// The parts the view shows below components that are sub-product
/// documents: each view part (`product::part_id`) with the component ids
/// that lead to it below its component.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paths(Vec<(u64, Vec<ComponentId>)>);

impl Paths {
    pub fn push(&mut self, part: u64, path: Vec<ComponentId>) {
        self.0.push((part, path));
    }

    /// The component ids below its component of view part `part`; empty
    /// for a component that is a part itself.
    pub fn path(&self, part: u64) -> &[ComponentId] {
        self.0
            .iter()
            .find(|(p, _)| *p == part)
            .map_or(&[], |(_, path)| path)
    }

    /// The view part element `r` is in: by its path, whatever the order
    /// of the parts now.
    /// `None`: no such instance any more.
    pub fn part(&self, r: &ElementRef) -> Option<u64> {
        if r.path.is_empty() {
            return Some(part_id(r.component, 0));
        }
        self.0
            .iter()
            .find(|(p, path)| component_of(FeatureId(*p)) == r.component && *path == r.path)
            .map(|(p, _)| *p)
    }
}

/// The product documents the flexible components of a product are
/// instances of, as they stand: what the solver needs of them.
pub type Inner = BTreeMap<ComponentId, Product>;

/// The view of a product as it was last made: what elements are found in
/// and how they come into the bodies' coordinates.
#[derive(Clone, Copy)]
pub struct AsBuilt<'a> {
    /// The product with the placements the shapes were made with.
    pub placed: &'a Product,
    pub shapes: &'a [Shape],
    pub paths: &'a Paths,
    pub inner: &'a Inner,
    pub data: &'a Data,
    /// Elements that are elsewhere than the view shows them: a part tried with
    /// another size (asm_chain/).
    pub changed: &'a [(ElementRef, Element)],
    /// The threads of the parts (clash/thread.rs).
    pub threads: &'a crate::clash::Threads,
}

impl<'a> AsBuilt<'a> {
    /// The view of the product of session `cx`; `None` for no product.
    pub fn of(cx: &'a dyn ModelCx) -> Option<AsBuilt<'a>> {
        let live = cx.constraints();
        Some(AsBuilt {
            placed: live.placed.as_ref().or(cx.doc().product())?,
            shapes: &cx.build().shapes,
            paths: &live.paths,
            inner: &live.inner,
            data: &live.data,
            changed: &[],
            threads: &live.threads,
        })
    }

    /// Where element `r` is in the view: in the first solid of its part
    /// whose names have it.
    pub fn element(&self, r: &ElementRef) -> Option<Element> {
        if let Some((_, e)) = self.changed.iter().find(|(own, _)| own == r) {
            return Some(*e);
        }
        let part = self.paths.part(r)?;
        let name = match &r.name {
            ElementName::Topology(name) => name,
            ElementName::Datum { datum } => {
                return self
                    .data
                    .iter()
                    .find(|(p, d, _)| *p == part && d == datum)
                    .map(|(_, _, e)| *e)
            }
        };
        self.shapes
            .iter()
            .filter(|s| part_of(s.feature) == part)
            .find_map(|s| s.resolve(name).ok().and_then(|sub| element_of_sub(s, sub)))
    }

    /// Is element `r` in a component its sub-product has switched off?
    pub fn switched_off(&self, r: &ElementRef) -> bool {
        let Some(document) = self.inner.get(&r.component) else {
            return false;
        };
        let mut inside = r.path.iter().map_while(|c| document.component(*c));
        inside.any(|c| c.off)
    }

    /// What the box of a dialog shows for stored element `r`: the face,
    /// edge or vertex, or for a datum its part. When the part is no longer
    /// there it is the component it was in: another part that took its
    /// number may well have a face of that name.
    pub fn item_of(&self, r: &ElementRef) -> SelItem {
        let Some(part) = self.paths.part(r) else {
            return SelItem::Feature(view_id(r.component, 0));
        };
        let feature = self
            .shape_of(r)
            .map_or_else(|| view_id(part, 0), |s| s.feature);
        match &r.name {
            ElementName::Topology(name) => SelItem::Sub {
                feature,
                name: name.clone(),
            },
            ElementName::Datum { .. } => SelItem::Feature(feature),
        }
    }

    /// The solid of the view that has element `r`, for a selection of it.
    pub fn shape_of(&self, r: &ElementRef) -> Option<&'a Shape> {
        let part = self.paths.part(r)?;
        let ElementName::Topology(name) = &r.name else {
            return None;
        };
        self.shapes
            .iter()
            .find(|s| part_of(s.feature) == part && s.resolve(name).is_ok())
    }

    /// The view parts that move with component `id`: those below it, or
    /// inside a flexible instance those of one of its components.
    pub fn parts(&self, p: &Product, id: ComponentId) -> Vec<u64> {
        let Some((holder, child)) = inner_of(id) else {
            return crate::clash::parts_below(p, self.shapes, id);
        };
        let mut out = crate::clash::parts_below(p, self.shapes, holder);
        out.retain(|part| self.paths.path(*part).first() == Some(&child));
        out
    }

    /// Element `r` as constraint `r` of the document of flexible instance
    /// `c` names it, as an element of the product.
    fn inside(&self, c: ComponentId, r: &ElementRef) -> ElementRef {
        let mut path = vec![r.component];
        path.extend(&r.path);
        ElementRef {
            component: c,
            path,
            name: r.name.clone(),
        }
    }

    /// What the document of flexible instance `c` asks of its components,
    /// as constraints of the product: its own active ones (their ids
    /// [`inner_id`]) and, when the instance is not held, its
    /// fixed components kept together.
    pub(crate) fn inner_constraints(&self, p: &Product, c: ComponentId) -> Vec<Constraint> {
        let Some(document) = self.inner.get(&c) else {
            return Vec::new();
        };
        let mut out: Vec<Constraint> = holding(document)
            .map(|k| Constraint {
                id: inner_id(c, k.id),
                elements: k.elements.iter().map(|e| self.inside(c, e)).collect(),
                members: k
                    .members
                    .iter()
                    .filter_map(|m| {
                        let top = document.child_in(None, m.component)?;
                        // The member's place carried to the component at the
                        // top that holds it.
                        let up = document
                            .world(m.component)?
                            .inverse()
                            .then(&document.world(top)?);
                        Some(Member {
                            component: inner_id(c, top),
                            at: Placement::from_transform(&up.then(&m.at.transform()?)),
                        })
                    })
                    .collect(),
                ..k.clone()
            })
            .collect();
        let base = grounded(document);
        if base.len() > 1 {
            out.push(Constraint {
                id: inner_id(c, 0),
                name: String::new(),
                kind: ConstraintKind::FixTogether,
                elements: Vec::new(),
                active: true,
                owner: None,
                members: base
                    .iter()
                    .filter_map(|&g| {
                        let id = inner_id(c, g);
                        Some(Member {
                            component: id,
                            at: Placement::from_transform(&p.world(id)?),
                        })
                    })
                    .collect(),
                limits: None,
                tangent: None,
                extra: Default::default(),
            });
        }
        out
    }
}

/// The components at the top of `document` its own active Fix constraints
/// hold; the first one when it has none: those that stay where they are in
/// the instance.
pub fn grounded(document: &Product) -> Vec<ComponentId> {
    let mut out: Vec<ComponentId> = document
        .components
        .iter()
        .map(|c| c.id)
        .filter(|&c| document.fixed_in(None, c))
        .collect();
    if out.is_empty() {
        out.extend(document.components.first().map(|c| c.id));
    }
    out
}

/// The constraints of `document` that hold between its components at the
/// top, in an instance made flexible.
pub fn holding(document: &Product) -> impl Iterator<Item = &Constraint> {
    document
        .constraints
        .iter()
        .filter(|k| k.active && k.owner.is_none() && !matches!(k.kind, ConstraintKind::Fix { .. }))
}

/// The name of constraint `id` of product `p` or of the document of one of
/// its flexible instances (`Vice.1\\Offset.2`).
pub(crate) fn constraint_name(p: &Product, inner: &Inner, id: ConstraintId) -> Option<String> {
    let Some((c, k)) = inner_of(id) else {
        return p.constraint(id).map(|k| k.name.clone());
    };
    let name = &inner.get(&c)?.constraint(k)?.name;
    Some(format!("{}\\{name}", p.component(c)?.instance))
}

impl Product {
    /// Whether component `c` is an instance of a product document made
    /// flexible.
    pub fn is_flexible(&self, c: ComponentId) -> bool {
        self.component(c).is_some_and(|k| k.flexible)
    }

    /// The placement [`inner_id`] `id` has in its instance.
    fn inner_placement(&self, id: ComponentId) -> Option<(ComponentId, &Placement)> {
        let (c, child) = inner_of(id)?;
        let k = self.component(c).filter(|k| k.flexible)?;
        let m = k.inner.iter().find(|m| m.component == child)?;
        Some((c, &m.at))
    }

    /// `Product::world` of an inner id.
    pub(crate) fn inner_world(&self, id: ComponentId) -> Option<Transform> {
        let (c, at) = self.inner_placement(id)?;
        Some(at.transform()?.then(&self.world(c)?))
    }

    /// `Product::set_world` of an inner id: the instance stays, the
    /// component inside it moves.
    pub(crate) fn set_inner_world(&mut self, id: ComponentId, world: &Transform) -> bool {
        let Some((c, child)) = inner_of(id) else {
            return false;
        };
        let Some(holder) = self.world(c) else {
            return false;
        };
        let at = Placement::from_transform(&world.then(&holder.inverse()));
        match self
            .component_mut(c)
            .filter(|k| k.flexible)
            .and_then(|k| k.inner.iter_mut().find(|m| m.component == child))
        {
            Some(m) => {
                m.at = at;
                true
            }
            None => false,
        }
    }

    /// Makes component `c`, an instance of `document`, flexible (its
    /// components where the document has them) or rigid again (they go
    /// back there).
    pub fn set_flexible(&mut self, c: ComponentId, document: &Product, on: bool) {
        if let Some(k) = self.component_mut(c) {
            k.flexible = on;
            k.inner.clear();
        }
        if on {
            self.complete_inner(c, document);
        }
    }

    /// Gives every component at the top of `document` its place in
    /// flexible component `c` (new ones where the document has them) and
    /// drops the places of those gone. True when something changed.
    pub fn complete_inner(&mut self, c: ComponentId, document: &Product) -> bool {
        let Some(k) = self.component_mut(c).filter(|k| k.flexible) else {
            return false;
        };
        let before = k.inner.len();
        k.inner
            .retain(|m| document.components.iter().any(|d| d.id == m.component));
        let mut changed = k.inner.len() != before;
        for d in &document.components {
            if !k.inner.iter().any(|m| m.component == d.id) {
                k.inner.push(Member {
                    component: d.id,
                    at: d.placement,
                });
                changed = true;
            }
        }
        changed
    }

    /// The id whose placement carries element `r`: the component inside a
    /// flexible instance, else the component itself.
    pub fn seat(&self, r: &ElementRef) -> ComponentId {
        match r.path.first() {
            Some(&child) if self.is_flexible(r.component) => inner_id(r.component, child),
            _ => r.component,
        }
    }

    /// What moves when the part `path` below component `c` is dragged in
    /// product `owner`: the component just below `owner` that holds it, or
    /// inside a flexible instance there, the instance's own component.
    pub fn mover(
        &self,
        owner: Option<ComponentId>,
        c: ComponentId,
        path: &[ComponentId],
    ) -> Option<ComponentId> {
        let top = self.child_in(owner, c)?;
        Some(match path.first() {
            Some(&child) if top == c && self.is_flexible(c) => inner_id(c, child),
            _ => top,
        })
    }

    /// The bodies the constraints of `owner` move: the components just
    /// below it, a flexible instance through its own components.
    pub fn bodies(&self, owner: Option<ComponentId>) -> Vec<ComponentId> {
        self.children(owner)
            .unwrap_or_default()
            .iter()
            .filter(|c| !c.off)
            .flat_map(|c| {
                if c.flexible && !c.inner.is_empty() {
                    c.inner
                        .iter()
                        .map(|m| inner_id(c.id, m.component))
                        .collect()
                } else {
                    vec![c.id]
                }
            })
            .collect()
    }

    /// Puts the bodies an Update moved where it wants them. A flexible
    /// instance not held in `owner` goes along with its grounded
    /// component, which so keeps its place inside.
    pub fn place_solved(
        &mut self,
        owner: Option<ComponentId>,
        inner: &Inner,
        list: &[(ComponentId, Transform)],
    ) {
        for (&c, document) in inner {
            if self.fixed_in(owner, c) {
                continue;
            }
            let Some(base) = grounded(document).first().map(|&g| inner_id(c, g)) else {
                continue;
            };
            let Some((_, to)) = list.iter().find(|(b, _)| *b == base) else {
                continue;
            };
            let Some(local) = self
                .inner_placement(base)
                .and_then(|(_, at)| at.transform())
            else {
                continue;
            };
            // The others keep their worlds: what the list does not name
            // did not move.
            let others: Vec<(ComponentId, Transform)> = self
                .component(c)
                .map(|k| {
                    k.inner
                        .iter()
                        .map(|m| inner_id(c, m.component))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
                .into_iter()
                .filter_map(|b| Some((b, self.world(b)?)))
                .collect();
            self.set_world(c, &local.inverse().then(to));
            for (b, at) in &others {
                self.set_world(*b, at);
            }
        }
        for (c, t) in list {
            self.set_world(*c, t);
        }
    }

    /// Before an Update: the components the documents of flexible
    /// instances fix in space go back where the document has them (a drag
    /// may have taken them away).
    pub fn restore_grounded(&mut self, inner: &Inner) {
        for (&c, document) in inner {
            for k in &document.constraints {
                let ConstraintKind::Fix {
                    component,
                    at: Some(at),
                } = k.kind
                else {
                    continue;
                };
                if !k.active || k.owner.is_some() {
                    continue;
                }
                if let Some(m) = self
                    .component_mut(c)
                    .and_then(|k| k.inner.iter_mut().find(|m| m.component == component))
                {
                    m.at = at;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "asm_flexible_tests.rs"]
mod tests;
