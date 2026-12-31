// SPDX-License-Identifier: AGPL-3.0-or-later
//! *Up to Last* of a Hole or Pocket on a Generative Texture result
//! (docs/design/implicit-core.md §13.1): a texture has no faces to end on,
//! so the cut runs past the whole of it, which is what the option means.
//!
//! *Up to Next* stays refused there: every strut or wall of a fill would be
//! the next one, another for each place of the profile.

use crate::build::{profile_plane, Build};
use crate::doc::{Document, Extrusion, FeatureId, FeatureKind, Hole, Limit, LimitType};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use std::borrow::Cow;

/// The box of the texture that a feature acts on: the one at `editing`, or one
/// being made at the end of the set in work.
fn target_box(doc: &Document, built: &Build, editing: Option<FeatureId>) -> Option<(DVec3, DVec3)> {
    let on = match editing {
        Some(e) if doc.feature(e).is_some() => doc.texture_target(e)?,
        _ => doc.texture_in(doc.in_work_container()?)?,
    };
    match doc.feature(on).map(|f| &f.kind) {
        Some(FeatureKind::Mesh(m)) => m.display().bounds(),
        _ => crate::implicit::made_of(built, on).map(|m| m.bounds),
    }
}

/// How long a cut from a plane at `from` must be to leave the box behind;
/// `slanted`: it runs along a direction of its own, less far across.
fn reach((lo, hi): (DVec3, DVec3), from: DVec3, slanted: bool) -> f64 {
    let furthest = (lo - from).abs().max((hi - from).abs()).length();
    1.0 + if slanted { 2.0 * furthest } else { furthest }
}

fn past(limit: &Limit, reach: f64) -> Limit {
    if limit.kind == LimitType::UpToLast {
        Limit::dimension(reach)
    } else {
        *limit
    }
}

/// `hole` on `plane` with *Up to Last* turned into a depth past the texture it
/// acts on; as it is in a body and with any other limit.
pub fn hole<'a>(
    doc: &Document,
    built: &Build,
    hole: &'a Hole,
    plane: &Plane,
    editing: Option<FeatureId>,
) -> Cow<'a, Hole> {
    if hole.limit.kind != LimitType::UpToLast {
        return Cow::Borrowed(hole);
    }
    match target_box(doc, built, editing) {
        Some(around) => {
            let reach = reach(around, plane.origin, hole.direction.is_some());
            Cow::Owned(Hole {
                limit: past(&hole.limit, reach),
                ..hole.clone()
            })
        }
        None => Cow::Borrowed(hole),
    }
}

/// `pocket` with *Up to Last* turned into a depth past the texture it acts on;
/// as it is in a body and with any other limits.
pub fn pocket<'a>(
    doc: &Document,
    built: &Build,
    pocket: &'a Extrusion,
    editing: Option<FeatureId>,
) -> Cow<'a, Extrusion> {
    let ends = [pocket.first.kind, pocket.second.kind];
    if !ends.contains(&LimitType::UpToLast) {
        return Cow::Borrowed(pocket);
    }
    let around = target_box(doc, built, editing);
    match (around, profile_plane(doc, built, pocket.sketch)) {
        (Some(around), Ok(plane)) => {
            let reach = reach(around, plane.origin, pocket.direction.is_some())
                + pocket.ends.begin.unwrap_or(0.0).abs();
            Cow::Owned(Extrusion {
                first: past(&pocket.first, reach),
                second: past(&pocket.second, reach),
                ..pocket.clone()
            })
        }
        _ => Cow::Borrowed(pocket),
    }
}
