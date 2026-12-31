// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal pressed only part of the way through a sheet (docs/design/
//! sheetmetal-stamps.md, "Pressed part way"): a pin or a rib that stands out on
//! one face, the same area sunk into the other, joined to the sheet all round by
//! what is left of its thickness. As much stands out as is sunk.

use super::bead::bead_rim;
use super::flat::segment_distance;
use super::pressed::{circle_rim, opening, Rim};
use super::{inside, SheetError, SheetPart};
use crate::boolean::{subtract_unmerged, unite_unmerged, BooleanResult};
use crate::brep::{FaceId, Solid};
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{contains, Region, Seg};
use crate::tol::LINEAR;
use glam::DVec2;

/// The faces: the end of the pin, the floor behind it, then two for every
/// piece of its rim, the raised side and the sunk one.
const END: usize = 0;
const FLOOR: usize = 1;
const SIDES: usize = 2;

/// Refuses a `depth` that would push the metal out of a sheet of thickness `t`.
pub(super) fn check(depth: f64, t: f64) -> Result<(), SheetError> {
    if !(depth.is_finite() && depth > LINEAR) {
        return Err(SheetError::BadValue(
            "the height of the stamp must be greater than 0",
        ));
    }
    if depth > t - LINEAR {
        return Err(SheetError::Refused(
            "pressed as far as the sheet is thick the metal falls out; press less far, or use Cutout",
        ));
    }
    Ok(())
}

/// The rim of a round punch at the one point, or of one that follows the line,
/// its ends round.
pub(super) fn rim(points: &[DVec2], segs: &[Seg], width: f64) -> Result<Rim, SheetError> {
    match points {
        [center] => Ok(circle_rim(*center, 0.5 * width)),
        _ => bead_rim(points, segs, 0.5 * width),
    }
}

/// `solid` with the area of `rim` pressed on by `depth`, less than `t`. The
/// sheet reaches from `plane` to `t` along its normal. Its walls and bends keep
/// their own faces.
pub(super) fn press(
    solid: &Solid,
    plane: &Plane,
    rim: &Rim,
    depth: f64,
    t: f64,
) -> Result<Solid, SheetError> {
    let area = [Region {
        outer: opening(rim, &[]),
        holes: Vec::new(),
    }];
    let whole = |made: BooleanResult| match made {
        BooleanResult::Solid { solid, .. } => Ok(solid),
        BooleanResult::Empty => Err(SheetError::Refused("the stamp leaves nothing of the sheet")),
    };
    let metal = prism(plane, &area, depth, t + depth).0;
    let raised = whole(unite_unmerged(solid, &metal).map_err(SheetError::Boolean)?)?;
    let behind = prism(plane, &area, -depth, depth).0;
    whole(subtract_unmerged(&raised, &behind).map_err(SheetError::Boolean)?)
}

/// The piece of the rim the point `q` lies at, unless it is off the rim.
fn piece_at(rim: &Rim, q: DVec2) -> Option<usize> {
    let count = rim.points.len();
    let off = |k: usize| {
        let (a, b) = (rim.points[k], rim.points[(k + 1) % count]);
        let mut line = rim.segs[k].samples(a, b);
        line.push(b);
        let parts = line.windows(2).map(|p| segment_distance(q, q, p[0], p[1]));
        (k, parts.fold(f64::INFINITY, f64::min))
    };
    let nearest = (0..rim.segs.len()).map(off);
    let (k, away) = nearest.min_by(|a, b| a.1.total_cmp(&b.1))?;
    // The line cuts the corners of its arcs.
    let size = opening(rim, &[]).exact_area().abs().sqrt();
    (away <= 2e-2_f64.max(2e-3 * size)).then_some(k)
}

impl SheetPart {
    /// The faces of the folded solid that belong to stamps pressed part way, as
    /// [`SheetPart::stamp_faces`] tells them.
    pub(super) fn part_way_faces(&self, solid: &Solid) -> Vec<(FaceId, usize, usize, usize)> {
        let t = self.params.thickness;
        let mut seats = Vec::new();
        for (w, wall) in self.walls.iter().enumerate() {
            for (n, stamp) in wall.stamps.iter().enumerate() {
                if stamp.is_part_way() {
                    let (plane, rim) = stamp.seat(&wall.plane, self.offset, t);
                    seats.push((w, n, plane, rim, stamp.height));
                }
            }
        }
        let mut out = Vec::new();
        if seats.is_empty() {
            return out;
        }
        for f in 0..solid.faces.len() {
            let Some(p) = inside(solid, f) else {
                continue;
            };
            for (w, n, plane, rim, depth) in &seats {
                let h = (p - plane.origin).dot(plane.normal());
                let q = plane.project(p);
                let at = |level: f64| (h - level).abs() <= LINEAR;
                let within = || contains(&opening(rim, &[]).outline(), q);
                let raised = (t + LINEAR..t + depth - LINEAR).contains(&h);
                let sunk = (LINEAR..depth - LINEAR).contains(&h);
                let own = match () {
                    _ if at(t + depth) && within() => Some(END),
                    _ if at(*depth) && within() => Some(FLOOR),
                    _ if raised || sunk => {
                        piece_at(rim, q).map(|k| SIDES + 2 * k + usize::from(sunk))
                    }
                    _ => None,
                };
                if let Some(k) = own {
                    out.push((f, *w, *n, k));
                    break;
                }
            }
        }
        out
    }
}
