// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall takes the outline of a profile (docs/design/sheetmetal-steps.md,
//! "Outline of a wall"): slanted ends, cut corners, a tongue. The edges that
//! carry bends stay where they are.

use super::corners::feet;
use super::cutout::{map_to, target};
use super::flat::{is_simple, segment_distance};
use super::{SheetError, SheetPart};
use crate::brep::Solid;
use crate::geom::Plane;
use crate::profile::{contains, Loop, LoopKind, Region, Seg};
use crate::tol::LINEAR;
use glam::DVec2;

/// The wall that the one region of a profile on `plane` faces gets it as its
/// outline. The edges keep the `src` they have in the profile. Openings of the
/// wall that lie in the new outline stay. Returns the wall too.
pub fn wall_outline(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
) -> Result<(SheetPart, Solid, usize), SheetError> {
    part.validate()?;
    let region = match regions {
        [] => return Err(SheetError::NoProfile),
        [one] if one.holes.is_empty() => one,
        [_] => {
            return Err(SheetError::Refused(
                "the outline of a wall is one closed line; make its openings with a cutout",
            ))
        }
        more => return Err(SheetError::SeveralDomains(more.len())),
    };
    let w = target(part, plane, regions)?;
    let mut outer = map_to(&region.outer, plane, &part.walls[w].plane);
    if outer.exact_area() < 0.0 {
        outer = outer.reversed();
    }
    let ring = outer.outline();
    if !is_simple(&ring) {
        return Err(SheetError::Refused("the outline crosses itself"));
    }
    let mut out = part.clone();
    restand(part, &mut out, w, &outer)?;
    let mut holes = Vec::new();
    for hole in &part.walls[w].region.holes {
        let own = hole.outline();
        let held = own.iter().filter(|p| contains(&ring, **p)).count();
        let round = ring.iter().any(|p| contains(&own, *p));
        match held {
            0 if !round => {}
            n if n == own.len() && !round => holes.push(hole.clone()),
            _ => {
                return Err(SheetError::Refused(
                    "the outline goes through an opening of the wall",
                ))
            }
        }
    }
    out.walls[w].region = Region { outer, holes };
    let solid = out.solid()?;
    if solid.lumps.len() > 1 {
        return Err(SheetError::Refused("the outline splits the part in pieces"));
    }
    Ok((out, solid, w))
}

/// Finds the edges that the bends of wall `w` stand on again in its new
/// outline.
pub(super) fn restand(
    part: &SheetPart,
    out: &mut SheetPart,
    w: usize,
    outer: &Loop,
) -> Result<(), SheetError> {
    let feet = feet(part, &part.flat_maps(), w);
    if !feet.is_empty() && outer.kind != LoopKind::Chain {
        return Err(OFF_BEND);
    }
    let mut stands = Vec::new();
    for (old, foot) in &feet {
        let new = edge_under(outer, *foot).ok_or(OFF_BEND)?;
        if stands.iter().any(|(_, n)| *n == new) {
            return Err(SheetError::Refused(
                "two bends would stand on one edge of the outline",
            ));
        }
        stands.push((*old, new));
    }
    let to = |old: usize| stands.iter().find(|s| s.0 == old).map(|s| s.1);
    for b in &mut out.bends {
        if b.parent == w {
            b.edge = to(b.edge).ok_or(OFF_BEND)?;
        }
        if b.child == w {
            b.child_edge = to(b.child_edge).ok_or(OFF_BEND)?;
        }
    }
    Ok(())
}

const OFF_BEND: SheetError =
    SheetError::Refused("the outline has to run straight along every bend of the wall");

/// The straight edge of `l` that `foot` lies on and runs along.
pub(super) fn edge_under(l: &Loop, foot: [DVec2; 2]) -> Option<usize> {
    let n = l.points.len();
    let way = (foot[1] - foot[0]).try_normalize()?;
    (0..n).find(|&i| {
        let (a, b) = (l.points[i], l.points[(i + 1) % n]);
        let on = |p: &DVec2| segment_distance(*p, *p, a, b) <= LINEAR;
        l.segs.get(i) == Some(&Seg::Line)
            && a.distance(b) > LINEAR
            && (b - a).normalize().dot(way) > 1.0 - 1e-9
            && foot.iter().all(on)
    })
}
