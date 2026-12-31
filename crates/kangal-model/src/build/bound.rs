// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texture results that come from a file (docs/design/kept-geometry.md,
//! "Textures"): the file holds the mesh and what is said of it, not the
//! expression it was made of. What reads the expression, a feature or a
//! dialog, has it made again where the texture stands in the part; meshing,
//! which takes the time, is spared.

use super::{BodyState, Build};
use crate::body::Body;
use crate::doc::{Document, Feature, FeatureId};
use crate::implicit::{self, Made};
use crate::update::UpdateCache;
use std::sync::Arc;

/// Whether the feature that ran last (`last`: it, and the count of runs
/// before it) read a texture without its expression. Its result is dropped.
pub(super) fn lacked(
    doc: &Document,
    out: &Build,
    cache: &mut UpdateCache,
    last: Option<(FeatureId, u64)>,
) -> bool {
    let Some((id, before)) = last else {
        return false;
    };
    if cache.binds() || cache.runs() == before || out.implicit.iter().all(|m| !m.1.unbound) {
        return false;
    }
    let mut read = doc.feature(id).map_or(Vec::new(), |f| f.kind.depends_on());
    read.extend(doc.texture_target(id));
    let unbound = |f: &FeatureId| implicit::made_of(out, *f).is_some_and(|m| m.unbound);
    let lacks = read.iter().any(unbound);
    if lacks {
        cache.forget_last();
    }
    lacks
}

/// `made`, the texture `f` was given: with its expression, when this update
/// makes those and it lacks. Without one still when that fails.
pub(super) fn again(
    doc: &Document,
    out: &Build,
    bodies: &[BodyState],
    cache: &mut UpdateCache,
    f: &Feature,
    made: Arc<Made>,
) -> Arc<Made> {
    if !made.unbound || !cache.binds() {
        return made;
    }
    let body = |feature: FeatureId| -> Option<Arc<Body>> {
        let home = out.home(feature);
        bodies.iter().find(|b| b.0 == home)?.1.clone()
    };
    let expression = crate::progress::stoppable(|| implicit::again(doc, out, f, &body));
    let Ok(Some((graph, root, sources))) = expression else {
        return made;
    };
    let whole = Arc::new(Made {
        graph,
        root,
        sources,
        unbound: false,
        ..(*made).clone()
    });
    cache.put_bound(whole.clone());
    whole
}
