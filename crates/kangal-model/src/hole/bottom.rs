// SPDX-License-Identifier: AGPL-3.0-or-later
//! How deep a hole is on its axis (docs/design/features.md §8, "Bottom of
//! an up-to hole"): where a flat or V bottom of its own sits, and where a
//! taper given by a second diameter has it.

use crate::body::{self, Body, Failure};
use crate::doc::{Hole, HoleType};
use crate::extrude::End;
use glam::DVec3;
use kangal_kernel::boolean::point_in_solid;
use kangal_kernel::brep::Solid;
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::intersect::curve_surface_in;
use kangal_kernel::tol;
use std::borrow::Cow;

/// The distance from `origin` along `dir` (unit) to the limit `end`, on
/// that line alone.
pub(super) fn axis_depth(end: &End, origin: DVec3, dir: DVec3) -> Result<f64, Failure> {
    let t = match end {
        End::At(t) => Some(*t),
        End::Plane { plane, .. } => {
            let n = plane.normal();
            let along = n.dot(dir);
            (along.abs() > tol::ANGULAR).then(|| (plane.origin - origin).dot(n) / along)
        }
        End::Surface { limit, .. } => limit.depth_at(origin).ok(),
        End::Faces { far, beyond } => enters(beyond, origin, dir, *far),
    };
    t.filter(|t| t.is_finite() && *t > tol::LINEAR)
        .ok_or_else(|| "err_hole_axis_misses".into())
}

/// How far along the ray the inside of `solid` begins, up to `far`.
fn enters(solid: &Solid, origin: DVec3, dir: DVec3, far: f64) -> Option<f64> {
    inside(solid, origin, dir, far)?.first().map(|w| w[0])
}

/// Where the ray leaves the material of `body` the first time, or the last
/// time if `last`.
pub(super) fn leaves(body: &Body, origin: DVec3, dir: DVec3, last: bool) -> Option<f64> {
    let (lo, hi) = body::room(&body.solid)?;
    let far = lo.distance(origin).max(hi.distance(origin)) + lo.distance(hi);
    let all = inside(&body.solid, origin, dir, far)?;
    let way = if last { all.last() } else { all.first() };
    way.map(|w| w[1])
}

/// The stretches of the ray inside `solid`, in order, up to `far`.
pub(super) fn inside(solid: &Solid, origin: DVec3, dir: DVec3, far: f64) -> Option<Vec<[f64; 2]>> {
    let ray = Curve::Line(Line { origin, dir });
    let mut at = vec![0.0, far];
    for face in &solid.faces {
        let met = curve_surface_in(&ray, 0.0, far, &face.surface).ok()?;
        at.extend(met.hits.iter().map(|h| h.t));
    }
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| (*b - *a).abs() <= tol::LINEAR);
    let mut out: Vec<[f64; 2]> = Vec::new();
    for w in at.windows(2) {
        let middle = origin + dir * ((w[0] + w[1]) / 2.0);
        if point_in_solid(solid, middle) != Some(true) {
            continue;
        }
        match out.last_mut() {
            // A face's surface crossed inside the solid ends nothing.
            Some(before) if before[1] == w[0] => before[1] = w[1],
            _ => out.push([w[0], w[1]]),
        }
    }
    Some(out)
}

/// `hole` with the taper that gives it its second diameter at `depth`; as it
/// is when its taper is an angle.
pub(super) fn tapered(hole: &Hole, depth: f64) -> Result<Cow<'_, Hole>, &'static str> {
    let Some(end) = by_diameter(hole) else {
        return Ok(Cow::Borrowed(hole));
    };
    if !(end.is_finite() && end > 2.0 * tol::LINEAR && end <= hole.diameter) {
        return Err("err_hole_end_diameter");
    }
    let mut out = hole.clone();
    out.taper = ((hole.diameter - end) / 2.0).atan2(depth);
    Ok(Cow::Owned(out))
}

/// The second diameter that sets the taper, if one does.
pub(super) fn by_diameter(hole: &Hole) -> Option<f64> {
    hole.end_diameter.filter(|_| hole.kind == HoleType::Tapered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use kangal_kernel::geom::Plane;

    #[test]
    fn a_second_diameter_gives_the_taper_of_its_depth() {
        let hole = Hole {
            kind: HoleType::Tapered,
            diameter: 12.0,
            end_diameter: Some(8.0),
            ..Hole::new(FeatureId(0))
        };
        let made = tapered(&hole, 20.0).unwrap();
        assert!((made.taper.tan() - 0.1).abs() < 1e-12);
        let wide = Hole {
            end_diameter: Some(12.5),
            ..hole.clone()
        };
        assert_eq!(tapered(&wide, 20.0), Err("err_hole_end_diameter"));
        // Another type does not look at it.
        let plain = Hole {
            kind: HoleType::Simple,
            ..wide
        };
        assert_eq!(tapered(&plain, 20.0).unwrap().taper, plain.taper);
    }

    #[test]
    fn an_inclined_limit_is_as_deep_as_the_axis_finds_it() {
        // The plane z = 10 + x: 10 deep at x = 0, 13 at x = 3.
        let n = DVec3::new(-1.0, 0.0, 1.0).normalize();
        let x = DVec3::Y;
        let end = End::Plane {
            plane: Plane {
                origin: DVec3::new(0.0, 0.0, 10.0),
                x,
                y: n.cross(x),
            },
            far: 30.0,
        };
        for at in [0.0, 3.0] {
            let depth = axis_depth(&end, DVec3::X * at, DVec3::Z).unwrap();
            assert!((depth - 10.0 - at).abs() < 1e-9);
        }
        assert!(axis_depth(&end, DVec3::X * -20.0, DVec3::Z).is_err());
    }
}
