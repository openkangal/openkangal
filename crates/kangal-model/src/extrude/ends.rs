// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ends of a pad or pocket beyond a length and a face
//! (docs/design/extrude-ends.md): a beginning away from the sketch, an end at
//! the height of a point, a distance kept to a stepped floor, and more faces
//! extruded in the same way.

use super::{itself, oblique, Kind, Profile};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, Extrusion, FeatureId, Limit, LimitType, ProfileSource, Reference};
use crate::transformation::{self, Geometry};
use glam::DVec3;
use kangal_kernel::boolean::{intersect, unite, BooleanResult, Operation};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;

/// Moves the profile's `plane` to where the extrusion begins.
#[allow(clippy::too_many_arguments)]
pub(super) fn begin(
    doc: &Document,
    built: &Build,
    plane: &mut Plane,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<(), Failure> {
    let Some(begin) = ext.ends.begin else {
        return Ok(());
    };
    if !begin.is_finite() {
        return Err("err_length".into());
    }
    let n = plane.normal();
    let along = match &ext.direction {
        Some(r) => oblique(doc, built, n, r, feature, body, motion)?,
        None => n,
    };
    plane.origin += along * (kind.sign(ext.reversed) * begin);
    Ok(())
}

/// `limit` as a length when it ends at `point`; as it is of any other type.
/// The end is parallel to the profile's plane, `offset` beyond the point.
#[allow(clippy::too_many_arguments)]
pub(super) fn to_point(
    doc: &Document,
    built: &Build,
    profile: &Profile,
    limit: Limit,
    point: &Option<Reference>,
    sign: f64,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Limit, Failure> {
    if limit.kind != LimitType::UpToPoint {
        return Ok(limit);
    }
    let point = point.as_ref().ok_or("err_limit_point_missing")?;
    let found = transformation::resolve(doc, built, body, itself(doc, feature), point)?;
    let Geometry::Point(at) = found else {
        return Err("err_limit_point_kind".into());
    };
    if !limit.offset.is_finite() {
        return Err("err_length".into());
    }
    let way = (at - profile.plane.origin).dot(profile.deep(sign));
    if way <= tol::LINEAR || way + limit.offset <= tol::LINEAR {
        return Err("err_limit_behind".into());
    }
    Ok(Limit::dimension(way + limit.offset))
}

/// The most halvings of the distance [`moved_body`] tries.
const HALVINGS: i32 = 6;

/// What `stopped` gives for `solid` moved by `by` along the extrusion. With
/// `short`, a pad that ends before the faces: one whose rays slip behind a wall thinner than the distance would run into the
/// body: then the copies moved by a half, a quarter, ... of it are added until
/// none does. `None`: it cannot be made.
pub(super) fn moved_body(
    long: &Solid,
    solid: &Solid,
    by: DVec3,
    short: bool,
    stopped: &dyn Fn(&Solid) -> Option<Solid>,
) -> Option<Solid> {
    let moved = |share: f64| solid.transformed(&Transform::translation(by * share));
    let mut wall = moved(1.0);
    for k in 1..=HALVINGS {
        let beyond = stopped(&wall)?;
        if !short || !goes_in(long, &beyond, solid)? {
            return Some(beyond);
        }
        wall = match unite(&wall, &moved(0.5f64.powi(k))).ok()? {
            BooleanResult::Solid { solid, .. } => solid,
            BooleanResult::Empty => return None,
        };
    }
    None
}

/// Does what is left of `long` without `beyond` run into `solid`?
fn goes_in(long: &Solid, beyond: &Solid, solid: &Solid) -> Option<bool> {
    let kept = match kangal_kernel::boolean::subtract(long, beyond).ok()? {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => return Some(false),
    };
    Some(match intersect(&kept, solid).ok()? {
        BooleanResult::Solid { solid, .. } => !solid.lumps.is_empty(),
        BooleanResult::Empty => false,
    })
}

/// The tool `one` makes of the feature's profile, united with those of its
/// further faces. The faces of the n-th of them carry the number n as copies
/// of the feature do, so every one keeps its own names.
pub(super) fn with_more_faces(
    doc: &Document,
    ext: &Extrusion,
    feature: FeatureId,
    one: impl Fn(&Option<ProfileSource>) -> Result<Body, Failure>,
) -> Result<Body, Failure> {
    let mut out = one(&ext.profile)?;
    for (number, face) in (1..).zip(&ext.ends.faces) {
        let mut more = one(&Some(ProfileSource::Geometry(face.clone())))?;
        for name in &mut more.faces {
            *name = name.copied(feature, number);
        }
        body::number_pieces(&more.solid, &mut more.faces);
        out = body::combine(doc, Operation::Unite, &out, &more)?.ok_or("err_bool_result")?;
    }
    Ok(out)
}
