// SPDX-License-Identifier: AGPL-3.0-or-later
//! The document as a graph: who uses an item, the order in which studies
//! feed each other, and a circle if there is one
//! (docs/design/study-frame.md, "Links").

use crate::feeds::Quantity;
use crate::items::{Analysis, ItemId, Study};
use std::collections::{BTreeMap, BTreeSet};

/// How an item takes another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// It uses a shared item.
    Uses,
    /// It is fed by a solution.
    Fed(Quantity),
}

/// An item that takes another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Use {
    pub by: ItemId,
    pub how: How,
}

/// The studies whose solutions `study` takes.
pub(crate) fn sources(study: &Study) -> impl Iterator<Item = ItemId> + '_ {
    study.feeds.iter().filter_map(|f| f.from)
}

/// The studies, each after those that feed it, in the order of the
/// document where that leaves a choice; then those in a circle or behind
/// one.
pub(crate) fn order(doc: &Analysis) -> (Vec<ItemId>, BTreeSet<ItemId>) {
    let ids: BTreeSet<ItemId> = doc.studies.iter().map(|s| s.id).collect();
    let mut left: BTreeSet<ItemId> = ids.clone();
    let mut out = Vec::new();
    loop {
        let before = out.len();
        for s in &doc.studies {
            // A source that is no study is a problem of `check`, not a
            // reason to wait for ever.
            let ready = sources(s).all(|f| !left.contains(&f));
            if ready && left.remove(&s.id) {
                out.push(s.id);
            }
        }
        if out.len() == before {
            return (out, left);
        }
    }
}

/// The studies of a circle of feeds, each fed by the next.
pub(crate) fn cycle(doc: &Analysis) -> Option<Vec<ItemId>> {
    let (_, left) = order(doc);
    // Every study left waits for another one left: following them must
    // come back to one seen before.
    let by_id: BTreeMap<ItemId, &Study> = doc.studies.iter().map(|s| (s.id, s)).collect();
    let mut path = Vec::new();
    let mut at = *left.first()?;
    loop {
        if let Some(start) = path.iter().position(|p| *p == at) {
            return Some(path.split_off(start));
        }
        path.push(at);
        at = sources(by_id.get(&at)?).find(|f| left.contains(f))?;
    }
}

impl Analysis {
    /// Who takes `id` directly: what uses a shared item, whom a study
    /// feeds.
    pub fn users_of(&self, id: ItemId) -> Vec<Use> {
        let uses = |by| Use { by, how: How::Uses };
        let of_geometry = (self.materials.iter().map(|m| (m.id, m.geometry)))
            .chain(self.meshes.iter().map(|m| (m.id, m.geometry)))
            .filter(|(_, g)| *g == Some(id))
            .map(|(by, _)| uses(by));
        let mut out: Vec<Use> = of_geometry.collect();
        for s in &self.studies {
            if [s.geometry, s.material, s.mesh].contains(&Some(id)) {
                out.push(uses(s.id));
            }
            out.extend(
                (s.feeds.iter().filter(|f| f.from == Some(id))).map(|f| Use {
                    by: s.id,
                    how: How::Fed(f.what),
                }),
            );
        }
        out
    }

    /// The studies joined to `study` by feeds, itself included, in the
    /// order of the document. They must share one mesh, so another mesh is
    /// given to all of them at once ([`Analysis::set_uses`]).
    pub fn joined_by_feeds(&self, study: ItemId) -> Vec<ItemId> {
        let mut found = BTreeSet::from([study]);
        loop {
            let before = found.len();
            for s in &self.studies {
                if found.contains(&s.id) {
                    found.extend(sources(s));
                } else if sources(s).any(|f| found.contains(&f)) {
                    found.insert(s.id);
                }
            }
            if found.len() == before {
                break;
            }
        }
        (self.studies.iter().map(|s| s.id))
            .filter(|id| found.contains(id))
            .collect()
    }
}
