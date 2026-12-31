// SPDX-License-Identifier: AGPL-3.0-or-later
//! The layup a command reads, and a point on it.

use crate::body::Failure;
use crate::command::{Cx, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::layup::{resolve, Laid, Layup};
use glam::DVec3;

pub fn layup(cx: &Cx, id: FeatureId) -> Option<&Layup> {
    match &cx.doc.feature(id)?.kind {
        FeatureKind::Layup(x) => Some(x),
        _ => None,
    }
}

/// The layup among what is selected, else the only one of the part.
pub fn first(cx: &Cx) -> Option<FeatureId> {
    let selected = cx.selection.iter().find_map(|i| picked(cx, i));
    selected.or_else(|| {
        let all = cx.doc.state.features.iter();
        let mut all = all.filter(|f| matches!(f.kind, FeatureKind::Layup(_)));
        match (all.next(), all.next()) {
            (Some(only), None) => Some(only.id),
            _ => None,
        }
    })
}

/// The layup an item is.
pub fn picked(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    let SelItem::Feature(id) = item else {
        return None;
    };
    layup(cx, *id).map(|_| *id)
}

pub fn laid(cx: &Cx, id: FeatureId) -> Result<Laid, Failure> {
    let def = layup(cx, id).ok_or("err_cmp_no_layup")?;
    let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
    resolve(&cx.doc, &cx.build, def, id, &body_of)
}

/// The point of `r` on the surface; without one that of [`Laid::start`].
pub fn point(cx: &Cx, laid: &Laid, r: Option<&Reference>) -> Result<DVec3, Failure> {
    let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
    let at = match r {
        Some(r) => crate::wireframe::point(&cx.doc, &cx.build, &body_of, r)?,
        None => laid.start(),
    };
    Ok(laid.skin.at(at, None).point)
}

/// Where the direction of 0 degrees is shown: from the middle of the surface
/// a fifth of its reach along it.
pub fn zero(laid: &Laid) -> Option<(DVec3, DVec3)> {
    let first = laid.plies.first()?;
    let points: Vec<DVec3> = first.area.loops.first()?.points().collect();
    let at = laid.skin.at(laid.start(), None);
    let far = points.iter().map(|p| p.distance(at.point));
    let size = far.fold(0.0, f64::max);
    let along = laid.rosette.direction(&at, 0.0).ok()?;
    Some((at.point, at.point + 0.2 * size * along))
}
