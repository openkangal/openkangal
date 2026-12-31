// SPDX-License-Identifier: AGPL-3.0-or-later
//! Isolate: an external reference keeps its geometry, forgets its source and
//! moves to the set of the isolated ones (docs/design/in-context.md).

use super::{isolate, link_of, ISOLATED_SET_NAME};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::reference::GeometricalSet;

/// Cuts the link of `id`; false when it has none. No undo step of its own.
pub fn cut(doc: &mut Document, id: FeatureId) -> bool {
    let is_linked = |k: &FeatureKind| link_of(k).is_some();
    if !doc.feature(id).is_some_and(|f| is_linked(&f.kind)) {
        return false;
    }
    if let Some(f) = doc.feature_mut(id) {
        isolate(&mut f.kind);
    }
    move_to_isolated(doc, id);
    doc.lost_links.retain(|l| l.0 != id);
    doc.link_states.retain(|l| l.0 != id);
    true
}

/// The top-level geometrical set of the isolated references, if any.
fn isolated_set(doc: &Document) -> Option<FeatureId> {
    let is_top =
        |k: &FeatureKind| matches!(k, FeatureKind::GeometricalSet(g) if g.father.is_none());
    let mut all = doc.state.features.iter();
    all.find(|f| f.name == ISOLATED_SET_NAME && is_top(&f.kind))
        .map(|f| f.id)
}

/// Moves isolated `id` into Isolated External References, made just after the
/// section of the set it is in when missing. Nothing in that stretch of the
/// tree uses it (the copies depend on nothing), so the update order stays
/// right.
fn move_to_isolated(doc: &mut Document, id: FeatureId) {
    let Some(from) = doc.container_of(id) else {
        return;
    };
    let in_work = doc.state.in_work;
    let set = match isolated_set(doc) {
        Some(set) => set,
        None => {
            let Some(at) = doc.section_end(from) else {
                return;
            };
            let kind = FeatureKind::GeometricalSet(GeometricalSet::default());
            let set = doc.add_to(None, "Geometrical Set", kind);
            let Some(i) = doc.index(set) else {
                return;
            };
            let mut f = doc.state.features.remove(i);
            f.name = ISOLATED_SET_NAME.to_owned();
            let at = at.min(doc.state.features.len());
            doc.state.features.insert(at, f);
            set
        }
    };
    // The set must come after where the element is now.
    if doc.index(set) > doc.index(id) {
        let _ = doc.move_into_set(&[id], set);
    }
    doc.state.in_work = in_work;
}
