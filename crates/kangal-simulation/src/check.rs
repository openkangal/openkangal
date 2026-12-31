// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does a document hold together (docs/design/study-frame.md, "Checks")?
//! One function, asked when a file opens and by every edit
//! ([`Analysis::edit`]), so a link that a file may not have cannot be made
//! either.

use crate::feeds::{Feed, Quantity};
use crate::graph;
use crate::items::{Analysis, ItemId, ItemKind, Study};
use crate::kind::Kinds;
use std::collections::BTreeSet;
use std::fmt;

/// What does not hold together.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    DuplicateId(ItemId),
    /// `next_id` would give this id again.
    IdNotBelowNext(ItemId),
    /// `by` points to an item that is not there, or is of another kind.
    NoSuchItem {
        by: ItemId,
        missing: ItemId,
    },
    /// The mesh or material set of a study is of another geometry.
    OtherGeometry {
        study: ItemId,
        item: ItemId,
    },
    UnknownKind {
        study: ItemId,
        kind: String,
    },
    /// The kind of study does not accept this condition.
    NotAccepted {
        study: ItemId,
        condition: String,
    },
    /// Studies feed each other in a circle; each is fed by the next.
    Circle(Vec<ItemId>),
    /// Between two studies of one kind nothing travels: Duplicate is meant.
    SameKind {
        from: ItemId,
        to: ItemId,
    },
    /// This does not travel from the one kind to the other.
    CannotFeed {
        from: String,
        to: String,
        what: Quantity,
    },
    /// The two studies stand on different meshes, and fields are not
    /// carried from one mesh to another yet.
    OtherMesh {
        from: ItemId,
        to: ItemId,
    },
    /// The quantity comes twice where only one source makes sense, or twice
    /// from the same study.
    FedTwice {
        study: ItemId,
        what: Quantity,
    },
    /// The step chosen is not one this feed offers.
    BadStep {
        study: ItemId,
        what: Quantity,
    },
    /// The factor is no usable number, or the quantity has none.
    BadScale {
        study: ItemId,
        what: Quantity,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::DuplicateId(id) => write!(f, "two items have the id {id}"),
            Problem::IdNotBelowNext(id) => write!(f, "the id {id} would be given again"),
            Problem::NoSuchItem { by, missing } => {
                write!(f, "item {by} takes item {missing}, which is not there")
            }
            Problem::OtherGeometry { study, item } => {
                write!(f, "item {item} is of another geometry than study {study}")
            }
            Problem::UnknownKind { study, kind } => {
                write!(f, "study {study} is of an unknown kind: {kind}")
            }
            Problem::NotAccepted { study, condition } => {
                write!(f, "study {study} does not accept: {condition}")
            }
            Problem::Circle(ids) => write!(f, "studies feed each other in a circle: {ids:?}"),
            Problem::SameKind { from, to } => write!(
                f,
                "studies {from} and {to} are of one kind: nothing travels between them"
            ),
            Problem::CannotFeed { from, to, what } => {
                write!(f, "a {from} study does not feed a {to} study with {what}")
            }
            Problem::OtherMesh { from, to } => {
                write!(f, "studies {from} and {to} stand on different meshes")
            }
            Problem::FedTwice { study, what } => {
                write!(f, "study {study} takes {what} more than once")
            }
            Problem::BadStep { study, what } => {
                write!(f, "study {study} takes {what} at a step it cannot have")
            }
            Problem::BadScale { study, what } => {
                write!(f, "study {study} takes {what} with an unusable factor")
            }
        }
    }
}

impl std::error::Error for Problem {}

/// The first thing in `doc` that does not hold together.
pub fn check(doc: &Analysis, kinds: &Kinds) -> Result<(), Problem> {
    ids(doc)?;
    let geometry = |by, id: Option<ItemId>| match id {
        Some(g) if doc.geometry(g).is_none() => Err(Problem::NoSuchItem { by, missing: g }),
        _ => Ok(()),
    };
    for m in &doc.materials {
        geometry(m.id, m.geometry)?;
    }
    for m in &doc.meshes {
        geometry(m.id, m.geometry)?;
    }
    for s in &doc.studies {
        geometry(s.id, s.geometry)?;
        shared(doc, s)?;
        conditions(s, kinds)?;
        for (i, f) in s.feeds.iter().enumerate() {
            feed(doc, kinds, s, f, &s.feeds[..i])?;
        }
    }
    match graph::cycle(doc) {
        Some(circle) => Err(Problem::Circle(circle)),
        None => Ok(()),
    }
}

fn ids(doc: &Analysis) -> Result<(), Problem> {
    let mut seen = BTreeSet::new();
    for (id, _, _) in doc.ids() {
        if !seen.insert(id) {
            return Err(Problem::DuplicateId(id));
        }
        if id >= doc.next_id {
            return Err(Problem::IdNotBelowNext(id));
        }
    }
    Ok(())
}

/// The material set and the mesh of a study: there, and of its geometry.
/// An item whose geometry was deleted is of none, not of another one.
fn shared(doc: &Analysis, s: &Study) -> Result<(), Problem> {
    let of = |id: Option<ItemId>, kind: ItemKind| -> Result<(), Problem> {
        let Some(id) = id else { return Ok(()) };
        let geometry = match kind {
            ItemKind::Mesh => doc.mesh(id).map(|m| m.geometry),
            _ => doc.material(id).map(|m| m.geometry),
        };
        match (geometry, s.geometry) {
            (None, _) => Err(Problem::NoSuchItem {
                by: s.id,
                missing: id,
            }),
            (Some(Some(a)), Some(b)) if a != b => Err(Problem::OtherGeometry {
                study: s.id,
                item: id,
            }),
            _ => Ok(()),
        }
    };
    of(s.material, ItemKind::Material)?;
    of(s.mesh, ItemKind::Mesh)
}

fn conditions(s: &Study, kinds: &Kinds) -> Result<(), Problem> {
    let kind = kinds.get(&s.kind).ok_or_else(|| Problem::UnknownKind {
        study: s.id,
        kind: s.kind.clone(),
    })?;
    match (s.conditions.iter()).find(|c| kind.condition(&c.kind).is_none()) {
        Some(c) => Err(Problem::NotAccepted {
            study: s.id,
            condition: c.kind.clone(),
        }),
        None => Ok(()),
    }
}

/// Feed `f` of study `to`, which has the feeds `before` already.
fn feed(
    doc: &Analysis,
    kinds: &Kinds,
    to: &Study,
    f: &Feed,
    before: &[Feed],
) -> Result<(), Problem> {
    // The source was deleted: the study is incomplete until it is chosen
    // again (state.rs).
    let Some(id) = f.from else { return Ok(()) };
    let from = doc.study(id).ok_or(Problem::NoSuchItem {
        by: to.id,
        missing: id,
    })?;
    let (study, what) = (to.id, f.what);
    if from.id == to.id {
        return Err(Problem::Circle(vec![study]));
    }
    if from.kind == to.kind {
        return Err(Problem::SameKind {
            from: id,
            to: study,
        });
    }
    let rules = kinds.get(&to.kind).map(|k| k.feeds()).unwrap_or_default();
    let rule = (rules.into_iter())
        .find(|r| r.from == from.kind && r.what == what)
        .ok_or_else(|| Problem::CannotFeed {
            from: from.kind.clone(),
            to: to.kind.clone(),
            what,
        })?;
    if let (Some(a), Some(b)) = (from.mesh, to.mesh) {
        if a != b {
            return Err(Problem::OtherMesh {
                from: id,
                to: study,
            });
        }
    }
    let mut same = before.iter().filter(|b| b.what == what);
    if same.any(|b| !rule.adds || b.from == f.from) {
        return Err(Problem::FedTwice { study, what });
    }
    if !rule.steps.allow(f.step) {
        return Err(Problem::BadStep { study, what });
    }
    let usable = f.scale.is_finite() && f.scale != 0.0;
    if !usable || (!rule.scales && f.scale != 1.0) {
        return Err(Problem::BadScale { study, what });
    }
    Ok(())
}
