// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces that become part of a result are hidden with it
//! (docs/design/gsd-offset-extrapolate-blend.md §6).

use super::feature;
use crate::command::Cx;
use crate::cutting::hidden_inputs;
use crate::doc::{FeatureId, FeatureKind};

/// [`feature::commit`], where a surface is hidden while the feature trims it:
/// what is left of it is part of the result. Trimmed no more, it is shown
/// again.
pub(super) fn commit(cx: &mut Cx, editing: Option<FeatureId>, base: &str, kind: FeatureKind) {
    let of = |cx: &Cx, kind: &FeatureKind| {
        let mut ids = hidden_inputs(kind);
        ids.retain(|&id| {
            let f = cx.doc.feature(id);
            f.is_some_and(|f| f.kind.is_geometry_feature())
        });
        ids
    };
    let before = editing
        .and_then(|id| cx.doc.feature(id))
        .map_or_else(Vec::new, |f| of(cx, &f.kind));
    let now = of(cx, &kind);
    feature::commit_with(cx, editing, base, |cx| {
        let gone = now.iter().filter(|id| !before.contains(id));
        let back = before.iter().filter(|id| !now.contains(id));
        for (&id, hide) in gone.map(|id| (id, true)).chain(back.map(|id| (id, false))) {
            if let Some(f) = cx.doc.feature_mut(id) {
                f.hidden = hide;
            }
        }
        kind
    });
}
