// SPDX-License-Identifier: AGPL-3.0-or-later
//! The profile of a pad or pocket that is one open chain: closed by the
//! material it runs into (docs/design/features.md §2).

use super::{Kind, Profile};
use crate::body::{Body, Failure};
use crate::build::SKETCH_TOL;
use crate::doc::Extrusion;
use crate::open_chain::{closes_on_material, open_chain, signed_area, Frame};
use crate::profile_source::Found;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::profile;

/// The profile of a pad or pocket whose sketch is one open chain: the
/// chain closed by the material it runs into. The material side is
/// on the right of the chain seen along the extrusion direction, Reverse
/// Side the left (measured: `k3_pocket_open_line*`,
/// `k3_pad_open_profile*`).
///
/// A pocket takes the whole side: the chain is run on along its end
/// directions out of a square far around the body and closed along the
/// square, and the body's material on that side within the limits is
/// removed. A pad is closed by the segment between the chain's ends,
/// which must lie on the material (the pad fills the gap between the
/// chain and the material); the region must be on the chosen side.
/// Without material the profile is refused.
pub(super) fn open_profile(
    found: &Found,
    ext: &Extrusion,
    kind: Kind,
    body: Option<&Body>,
    open: Failure,
) -> Result<Profile, Failure> {
    let elements = found.sketch.profile_elements();
    let Some(chain) = open_chain(&elements) else {
        return Err(open);
    };
    let Some(body) = body else {
        return Err("err_open_profile_no_material".into());
    };
    let plane = found.plane;
    let first = chain.first().expect("a chain has curves");
    let last = chain.last().expect("a chain has curves");
    let (start, end) = (first.ends()[0], last.ends()[1]);
    // Along the extrusion: the material on the chain's right; seen along
    // the sketch normal that is the right for a pad, the left for a pocket.
    let s = kind.sign(ext.reversed);
    let left = (s < 0.0) != ext.reverse_side;
    let mut curves: Vec<SketchEntity> = chain.iter().map(|l| l.curve.clone()).collect();
    let mut ids: Vec<ElementId> = chain.iter().map(|l| l.element).collect();
    match kind {
        Kind::Pad => {
            let mut outline: Vec<DVec2> = chain.iter().flat_map(|l| l.points()).collect();
            outline.dedup_by(|a, b| a.distance(*b) <= SKETCH_TOL);
            if (signed_area(&outline) > 0.0) != left {
                return Err("err_open_profile_side".into());
            }
            if !closes_on_material(body, &plane, start, end, left) {
                return Err("err_open_profile_no_material".into());
            }
            curves.push(SketchEntity::Line { a: end, b: start });
            ids.push(first.element);
        }
        Kind::Pocket => {
            let Some((lo, hi)) = crate::body::room(&body.solid) else {
                return Err("err_open_profile_no_material".into());
            };
            let corners = (0..8).map(|i| {
                DVec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                )
            });
            let reach = corners
                .map(|c| plane.project(c).distance(start))
                .chain(
                    chain
                        .iter()
                        .flat_map(|l| l.points())
                        .map(|p| p.distance(start)),
                )
                .fold(0.0, f64::max);
            let half = 2.0 * reach + 10.0;
            let square = Frame([
                start + DVec2::new(-half, -half),
                start + DVec2::new(half, -half),
                start + DVec2::new(half, half),
                start + DVec2::new(-half, half),
            ]);
            let (t0, t1) = (first.tangent(false), last.tangent(true));
            if t0 == DVec2::ZERO || t1 == DVec2::ZERO {
                return Err(open);
            }
            let (e0, e1) = (square.exit(start, -t0), square.exit(end, t1));
            // From e1 round to e0: counter-clockwise keeps the region on
            // the chain's left.
            let mut path = vec![e1];
            let round = square.corners_between(e1, e0, left);
            path.extend(round.into_iter().map(|k| square.0[k]));
            path.push(e0);
            let line = |a: DVec2, b: DVec2| SketchEntity::Line { a, b };
            curves.push(line(end, e1));
            ids.push(last.element);
            for w in path.windows(2) {
                curves.push(line(w[0], w[1]));
                ids.push(first.element);
            }
            curves.push(line(e0, start));
            ids.push(first.element);
        }
    }
    let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    if regions.is_empty() {
        return Err("err_open_profile_side".into());
    }
    Ok(Profile::closed(plane, regions, ids))
}
